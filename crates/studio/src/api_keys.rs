//! Provider API keys (spec #1, US 3–7; ADR-0005): the Operator enters them
//! in the UI; each is tested against its provider before it is saved,
//! stored encrypted under the master key, and afterwards shown only masked.
//! A saved key can be replaced, never revealed.

use providers::keys::{Credentials, KeyCheck, Provider, valid_region};

use crate::{Error, Studio};

/// Quota use (percent) from which a saved key shows a quota warning.
pub const QUOTA_WARNING_PERCENT: u8 = 80;

/// The bullets in front of a masked key's last four characters.
const MASK: &str = "••••••••";

/// What the Operator sees of one provider's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiKeyStatus {
    pub provider: Provider,
    pub state: ApiKeyState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiKeyState {
    /// No key yet, or one the current master key cannot read (it must be
    /// entered again).
    Empty,
    /// A key the provider accepted when it was saved.
    Saved {
        /// `••••••••` and the key's last four characters.
        masked: String,
        /// Share of the provider's quota in use when the key was checked.
        quota_used_percent: Option<u8>,
        /// The region the key works in, for a provider that
        /// [needs one](Provider::needs_region).
        region: Option<String>,
    },
}

impl ApiKeyStatus {
    /// The saved key has used [`QUOTA_WARNING_PERCENT`] or more of its quota.
    pub fn quota_warning(&self) -> bool {
        matches!(
            self.state,
            ApiKeyState::Saved { quota_used_percent: Some(used), .. } if used >= QUOTA_WARNING_PERCENT
        )
    }
}

/// Why a key was not saved.
#[derive(Debug, thiserror::Error)]
pub enum SaveApiKeyError {
    #[error("the key is empty")]
    Empty,
    /// The provider needs a region (Azure Speech) and none, or not a
    /// region name, was given.
    #[error("a valid region is needed with this key")]
    Region,
    #[error("the provider rejected the key: {reason}")]
    Rejected { reason: String },
    #[error("the provider could not check the key: {reason}")]
    ProviderUnavailable { reason: String },
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for SaveApiKeyError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// A decrypted provider API key, for the provider adapters. Never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(String);

impl ApiKey {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApiKey(..)")
    }
}

type StoredKey = (Vec<u8>, Vec<u8>, Option<i16>, Option<String>);

/// A decrypted key with what was saved next to it.
struct Stored {
    key: ApiKey,
    quota_used_percent: Option<u8>,
    region: Option<String>,
}

impl Studio {
    /// Every provider's key status, in [`Provider::ALL`] order.
    pub async fn api_keys(&self) -> Result<Vec<ApiKeyStatus>, Error> {
        let mut statuses = Vec::with_capacity(Provider::ALL.len());
        for provider in Provider::ALL {
            let state = self.api_key_state(provider).await?;
            statuses.push(ApiKeyStatus { provider, state });
        }
        Ok(statuses)
    }

    /// What the Operator sees of `provider`'s key.
    pub(crate) async fn api_key_state(&self, provider: Provider) -> Result<ApiKeyState, Error> {
        Ok(match self.stored_key(provider).await? {
            Some(stored) => ApiKeyState::Saved {
                masked: mask(stored.key.expose()),
                quota_used_percent: stored.quota_used_percent,
                region: stored.region,
            },
            None => ApiKeyState::Empty,
        })
    }

    /// Tests `key` against `provider` and, if accepted, saves it encrypted,
    /// replacing any previous key. A refused key leaves the old one in place.
    /// For a provider that [needs a region](Provider::needs_region), use
    /// [`Studio::save_api_key_in_region`].
    pub async fn save_api_key(
        &self,
        provider: Provider,
        key: &str,
    ) -> Result<ApiKeyStatus, SaveApiKeyError> {
        self.save_api_key_in_region(provider, key, None).await
    }

    /// Like [`Studio::save_api_key`], with the region the key works in
    /// (spec #41, US 11: the Azure Speech key and region, e.g.
    /// `southeastasia`). The key is tested in that region; the region is
    /// saved in plain text next to the encrypted key. Providers that need
    /// no region ignore it.
    pub async fn save_api_key_in_region(
        &self,
        provider: Provider,
        key: &str,
        region: Option<&str>,
    ) -> Result<ApiKeyStatus, SaveApiKeyError> {
        let key = key.trim();
        if key.is_empty() {
            return Err(SaveApiKeyError::Empty);
        }
        let region = if provider.needs_region() {
            let region = region.map(|region| region.trim().to_lowercase());
            match region {
                Some(region) if valid_region(&region) => Some(region),
                _ => return Err(SaveApiKeyError::Region),
            }
        } else {
            None
        };
        self.master_key()?;

        let credentials = Credentials {
            key: key.to_owned(),
            region: region.clone(),
        };
        let check = self
            .key_validator
            .check_credentials(provider, &credentials)
            .await;
        let quota_used_percent = match check {
            KeyCheck::Valid { quota_used_percent } => quota_used_percent,
            KeyCheck::Rejected { reason } => {
                tracing::info!(provider = provider.slug(), %reason, "API key rejected");
                return Err(SaveApiKeyError::Rejected { reason });
            }
            KeyCheck::Unavailable { reason } => {
                tracing::warn!(provider = provider.slug(), %reason, "API key not checked");
                return Err(SaveApiKeyError::ProviderUnavailable { reason });
            }
        };

        self.store_key(provider, key, quota_used_percent, region.as_deref())
            .await?;
        if provider == Provider::Telegram {
            self.telegram_bot_changed().await?;
        }

        Ok(ApiKeyStatus {
            provider,
            state: ApiKeyState::Saved {
                masked: mask(key),
                quota_used_percent,
                region,
            },
        })
    }

    /// Seals `key` under the master key and saves it as `provider`'s,
    /// replacing any previous one (ADR-0005). The region, if any, is kept
    /// in plain text beside it.
    pub(crate) async fn store_key(
        &self,
        provider: Provider,
        key: &str,
        quota_used_percent: Option<u8>,
        region: Option<&str>,
    ) -> Result<(), Error> {
        let (nonce, ciphertext) = self.master_key()?.seal(provider.slug(), key);
        sqlx::query(
            "INSERT INTO provider_keys (provider, nonce, ciphertext, quota_used_percent, checked_at, \
             region) VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (provider) DO UPDATE SET nonce = EXCLUDED.nonce, \
             ciphertext = EXCLUDED.ciphertext, quota_used_percent = EXCLUDED.quota_used_percent, \
             checked_at = EXCLUDED.checked_at, region = EXCLUDED.region",
        )
        .bind(provider.slug())
        .bind(nonce)
        .bind(ciphertext)
        .bind(quota_used_percent.map(i16::from))
        .bind(self.clock.now())
        .bind(region)
        .execute(&self.pool)
        .await?;
        tracing::info!(provider = provider.slug(), "API key saved");
        Ok(())
    }

    /// The decrypted key for `provider`, for its adapter. `None` when no key
    /// is saved or the current master key cannot read it.
    pub async fn api_key(&self, provider: Provider) -> Result<Option<ApiKey>, Error> {
        Ok(self.stored_key(provider).await?.map(|stored| stored.key))
    }

    /// The saved key of `provider` with the region it works in, for a
    /// provider adapter or voice list. `None` when no key is saved.
    pub(crate) async fn credentials(
        &self,
        provider: Provider,
    ) -> Result<Option<Credentials>, Error> {
        Ok(self.stored_key(provider).await?.map(|stored| Credentials {
            key: stored.key.0,
            region: stored.region,
        }))
    }

    async fn stored_key(&self, provider: Provider) -> Result<Option<Stored>, Error> {
        let row: Option<StoredKey> = sqlx::query_as(
            "SELECT nonce, ciphertext, quota_used_percent, region FROM provider_keys \
             WHERE provider = $1",
        )
        .bind(provider.slug())
        .fetch_optional(&self.pool)
        .await?;
        let Some((nonce, ciphertext, quota_used_percent, region)) = row else {
            return Ok(None);
        };
        let Some(key) = self
            .master_key()?
            .open(provider.slug(), &nonce, &ciphertext)
        else {
            tracing::warn!(
                provider = provider.slug(),
                "saved API key cannot be decrypted with this master key; it must be entered again"
            );
            return Ok(None);
        };
        let quota_used_percent = quota_used_percent.and_then(|used| u8::try_from(used).ok());
        Ok(Some(Stored {
            key: ApiKey(key),
            quota_used_percent,
            region,
        }))
    }

    fn master_key(&self) -> Result<&crate::MasterKey, Error> {
        self.master_key
            .as_deref()
            .ok_or_else(|| Error::Internal("no master key configured".into()))
    }
}

/// `••••••••` plus the last four characters; short keys show no suffix, so
/// a mask never reveals a third of the key or more.
pub(crate) fn mask(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() < 12 {
        return MASK.to_owned();
    }
    let last_four: String = chars[chars.len() - 4..].iter().collect();
    format!("{MASK}{last_four}")
}

/// Hands the stored API keys to real provider adapters.
struct StoredKeys(Studio);

impl providers::KeyStore for StoredKeys {
    fn api_key(
        &self,
        provider: Provider,
    ) -> providers::BoxFuture<'_, Result<Option<String>, providers::ProviderError>> {
        Box::pin(async move {
            self.0
                .api_key(provider)
                .await
                .map(|key| key.map(|key| key.0))
                .map_err(|error| {
                    providers::ProviderError::retryable(format!("API key unavailable: {error}"))
                })
        })
    }

    fn region(
        &self,
        provider: Provider,
    ) -> providers::BoxFuture<'_, Result<Option<String>, providers::ProviderError>> {
        Box::pin(async move {
            self.0
                .credentials(provider)
                .await
                .map(|credentials| credentials.and_then(|credentials| credentials.region))
                .map_err(|error| {
                    providers::ProviderError::retryable(format!("API key unavailable: {error}"))
                })
        })
    }

    fn claude_backend(
        &self,
    ) -> providers::BoxFuture<'_, Result<providers::claude::ClaudeBackend, providers::ProviderError>>
    {
        Box::pin(async move {
            self.0.claude_backend().await.map_err(|error| {
                providers::ProviderError::retryable(format!("Claude backend unavailable: {error}"))
            })
        })
    }
}

impl Studio {
    /// The Operator's stored API keys, for real provider adapters: build
    /// the adapters with this, then give them to [`Studio::with_providers`].
    pub fn key_store(&self) -> std::sync::Arc<dyn providers::KeyStore> {
        std::sync::Arc::new(StoredKeys(self.clone()))
    }
}
