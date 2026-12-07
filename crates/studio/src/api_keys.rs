//! Provider API keys (spec #1, US 3–7; ADR-0005): the Operator enters them
//! in the UI; each is tested against its provider before it is saved,
//! stored encrypted under the master key, and afterwards shown only masked.
//! A saved key can be replaced, never revealed.
//!
//! Keys live in Provider Accounts (spec #54, US 1–6): several named
//! accounts per provider, exactly one active. Everything that reads "the
//! provider's key" reads its active account's; only the Operator switches
//! accounts.

use providers::claude::TokenCheck;
pub use providers::keys::ProviderAccountId;
use providers::keys::{AccountKey, ActiveAccount, Credentials, KeyCheck, Provider, valid_region};
use providers::language_models::{LanguageModel, LanguageTask};
use providers::openai_compat::CustomLlmAccount;
use time::OffsetDateTime;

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

/// A decrypted key with what was saved next to it.
struct Stored {
    account: ProviderAccountId,
    key: ApiKey,
    quota_used_percent: Option<u8>,
    region: Option<String>,
}

/// One provider's key, tested and normalised, ready to be sealed, with
/// what the provider keeps next to it.
#[derive(Default)]
pub(crate) struct CheckedKey {
    /// Empty for an LLM Custom account without an API key.
    pub key: String,
    pub region: Option<String>,
    pub quota_used_percent: Option<u8>,
    /// A Claude subscription token that works, but whose subscription is
    /// at its usage limit until then.
    pub usage_limit_until: Option<OffsetDateTime>,
    /// An LLM Custom account's server and model.
    pub base_url: Option<String>,
    pub model: Option<String>,
}

impl Studio {
    /// Every provider's key status, in [`Provider::ALL`] order: the key of
    /// its active Provider Account.
    pub async fn api_keys(&self) -> Result<Vec<ApiKeyStatus>, Error> {
        let mut statuses = Vec::with_capacity(Provider::ALL.len());
        for provider in Provider::ALL {
            let state = self.api_key_state(provider).await?;
            statuses.push(ApiKeyStatus { provider, state });
        }
        Ok(statuses)
    }

    /// What the Operator sees of `provider`'s key (its active account's).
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

    /// Tests `key` against `provider` and, if accepted, saves it encrypted
    /// as the key of the provider's active account; a provider without
    /// accounts gets its first, active account
    /// [`"Utama"`](MAIN_ACCOUNT_LABEL) (the setup wizard and the Telegram
    /// bot). A refused key leaves the old one in place. For a provider that
    /// [needs a region](Provider::needs_region), use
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
        let checked = self.check_key(provider, key, region).await?;
        self.store_key(
            provider,
            &checked.key,
            checked.quota_used_percent,
            checked.region.as_deref(),
        )
        .await?;
        if provider == Provider::Telegram {
            self.telegram_bot_changed().await?;
        }

        Ok(ApiKeyStatus {
            provider,
            state: ApiKeyState::Saved {
                masked: mask(&checked.key),
                quota_used_percent: checked.quota_used_percent,
                region: checked.region,
            },
        })
    }

    /// Validates `key` (and its region) and asks the provider about it.
    async fn check_key(
        &self,
        provider: Provider,
        key: &str,
        region: Option<&str>,
    ) -> Result<CheckedKey, SaveApiKeyError> {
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
        if provider == Provider::ClaudeSubscription {
            return self.check_claude_token(key).await;
        }
        if provider == Provider::CustomLlm {
            // Tested with its base URL and model (`custom_llm`).
            return Err(SaveApiKeyError::ProviderUnavailable {
                reason: "an LLM Custom account is saved with its base URL and model".into(),
            });
        }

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
        Ok(CheckedKey {
            key: key.to_owned(),
            region,
            quota_used_percent,
            ..CheckedKey::default()
        })
    }

    /// Tests a Claude subscription token (from `claude setup-token`) with
    /// a minimal CLI call (ADR-0007). A token whose subscription is at its
    /// usage limit works, so it is kept with the limit's reset time.
    async fn check_claude_token(&self, token: &str) -> Result<CheckedKey, SaveApiKeyError> {
        let usage_limit_until = match self.claude_token_checker.check_token(token).await {
            TokenCheck::Valid => None,
            TokenCheck::LimitReached { resets_at } => Some(resets_at),
            TokenCheck::Rejected { reason } => {
                tracing::info!(%reason, "Claude subscription token rejected");
                return Err(SaveApiKeyError::Rejected { reason });
            }
            TokenCheck::Unavailable { reason } => {
                tracing::warn!(%reason, "Claude subscription token not checked");
                return Err(SaveApiKeyError::ProviderUnavailable { reason });
            }
        };
        Ok(CheckedKey {
            key: token.to_owned(),
            usage_limit_until,
            ..CheckedKey::default()
        })
    }

    /// Seals `key` under the master key as the key of `provider`'s active
    /// account, replacing its previous key, or as a new active account
    /// [`"Utama"`](MAIN_ACCOUNT_LABEL) when the provider has none
    /// (ADR-0005). The region, if any, is kept in plain text beside it.
    pub(crate) async fn store_key(
        &self,
        provider: Provider,
        key: &str,
        quota_used_percent: Option<u8>,
        region: Option<&str>,
    ) -> Result<(), Error> {
        let master_key = self.master_key()?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        lock_provider(&mut tx, provider).await?;
        let active: Option<i64> =
            sqlx::query_scalar("SELECT id FROM provider_accounts WHERE provider = $1 AND active")
                .bind(provider.slug())
                .fetch_optional(&mut *tx)
                .await?;
        match active {
            Some(id) => {
                let (nonce, ciphertext) = master_key.seal(&sealed_for(provider, id), key);
                sqlx::query(
                    "UPDATE provider_accounts SET nonce = $2, ciphertext = $3, \
                     legacy_seal = false, quota_used_percent = $4, region = $5, \
                     check_result = 'valid', checked_at = $6 WHERE id = $1",
                )
                .bind(id)
                .bind(nonce)
                .bind(ciphertext)
                .bind(quota_used_percent.map(i16::from))
                .bind(region)
                .bind(now)
                .execute(&mut *tx)
                .await?;
            }
            None => {
                let id = next_account_id(&mut tx).await?;
                let (nonce, ciphertext) = master_key.seal(&sealed_for(provider, id), key);
                insert_account(
                    &mut tx,
                    NewAccount {
                        id,
                        provider,
                        label: MAIN_ACCOUNT_LABEL,
                        nonce,
                        ciphertext,
                        region,
                        quota_used_percent,
                        usage_limit_until: None,
                        now,
                        active: true,
                        base_url: None,
                        model: None,
                    },
                )
                .await?;
            }
        }
        tx.commit().await?;
        tracing::info!(provider = provider.slug(), "API key saved");
        Ok(())
    }

    /// The decrypted key for `provider`, for its adapter: its active
    /// account's. `None` when no account is saved or the current master
    /// key cannot read the active one.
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
        Ok(self
            .active_account_with_key(provider)
            .await?
            .map(|(account, key)| Stored {
                account: account.id,
                key,
                quota_used_percent: account.quota_used_percent,
                region: account.region,
            }))
    }

    /// `provider`'s active account and its key: `None` when it has no
    /// account, or this master key cannot read the key.
    pub(crate) async fn active_account_with_key(
        &self,
        provider: Provider,
    ) -> Result<Option<(ProviderAccount, ApiKey)>, Error> {
        let row: Option<AccountRow> = sqlx::query_as(&format!(
            "SELECT {ACCOUNT_COLUMNS} FROM provider_accounts WHERE provider = $1 AND active"
        ))
        .bind(provider.slug())
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let (account, key) = self.open_account(row).await?;
        Ok(key.map(|key| (account, key)))
    }

    fn master_key(&self) -> Result<&crate::MasterKey, Error> {
        self.master_key
            .as_deref()
            .ok_or_else(|| Error::Internal("no master key configured".into()))
    }
}

/// The name of the account a provider's first key gets when it is saved
/// without one: by the setup wizard, and for every key saved before
/// Provider Accounts existed.
pub const MAIN_ACCOUNT_LABEL: &str = "Utama";

/// The longest account label, in characters.
pub const ACCOUNT_LABEL_MAX_CHARS: usize = 40;

/// One named, saved set of credentials for a provider, as the Operator
/// sees it (spec #54, US 1). The key itself is never shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderAccount {
    pub id: ProviderAccountId,
    pub provider: Provider,
    /// The Operator's name for it, e.g. `Utama`, `Pribadi`, `Kantor`.
    pub label: String,
    /// Every call to the provider uses this account.
    pub active: bool,
    /// `••••••••` and the key's last four characters; `None` when the
    /// current master key cannot read the key (it must be replaced).
    pub masked: Option<String>,
    /// Share of the provider's quota in use when the key was checked.
    pub quota_used_percent: Option<u8>,
    /// The region the key works in, for a provider that
    /// [needs one](Provider::needs_region).
    pub region: Option<String>,
    /// When the provider last accepted the key.
    pub checked_at: OffsetDateTime,
    pub created_at: OffsetDateTime,
    /// A Claude subscription account at its usage limit: when the limit
    /// resets (it may have passed). `None` for every other provider.
    pub usage_limit_until: Option<OffsetDateTime>,
    /// An LLM Custom account's server, ending in `/v1`; `None` for every
    /// other provider.
    pub base_url: Option<String>,
    /// An LLM Custom account's model, as its server lists it.
    pub model: Option<String>,
    /// An LLM Custom account saved without an API key: its calls send no
    /// `Authorization` header.
    pub keyless: bool,
}

impl ProviderAccount {
    /// The key has used [`QUOTA_WARNING_PERCENT`] or more of its quota.
    pub fn quota_warning(&self) -> bool {
        matches!(self.quota_used_percent, Some(used) if used >= QUOTA_WARNING_PERCENT)
    }
}

/// A provider's saved accounts, oldest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderAccountList {
    pub provider: Provider,
    pub accounts: Vec<ProviderAccount>,
}

/// Why a Provider Account command did nothing.
#[derive(Debug, thiserror::Error)]
pub enum ProviderAccountError {
    #[error("the key is empty")]
    Empty,
    /// The provider needs a region (Azure Speech) and none, or not a
    /// region name, was given.
    #[error("a valid region is needed with this key")]
    Region,
    #[error("the account needs a name")]
    LabelMissing,
    #[error("the account name is longer than {ACCOUNT_LABEL_MAX_CHARS} characters")]
    LabelTooLong,
    /// Another account of the same provider has this name (ignoring case).
    #[error("another account of this provider has that name")]
    LabelTaken,
    #[error("the provider rejected the key: {reason}")]
    Rejected { reason: String },
    #[error("the provider could not check the key: {reason}")]
    ProviderUnavailable { reason: String },
    #[error("no such account")]
    NotFound,
    /// The active account cannot be deleted while the provider has other
    /// accounts: another one must be activated first.
    #[error("activate another account before deleting the active one")]
    ActiveAccountInUse,
    /// The provider keeps one account only (the Telegram bot).
    #[error("this provider keeps a single account")]
    SingleAccount,
    /// An LLM Custom base URL that is not an `http` or `https` URL (or an
    /// LLM Custom account added without one).
    #[error("the base URL is not an http or https URL")]
    BaseUrl,
    /// An LLM Custom account needs a model name.
    #[error("the model name is empty")]
    ModelEmpty,
    /// The LLM Custom server does not list `model`; it has `available`.
    #[error("the server has no model {model:?}")]
    ModelMissing {
        model: String,
        available: Vec<String>,
    },
    /// The LLM Custom server did not answer a chat through a JSON schema.
    #[error("the server does not support JSON schema output: {reason}")]
    NoJsonSchema { reason: String },
    /// The last LLM Custom account can't go while Penulisan or Quality
    /// Check uses LLM Custom (spec #64, US 21): move them to Claude first.
    #[error(
        "move Penulisan and Quality Check to Claude before deleting the last LLM Custom account"
    )]
    LanguageModelInUse,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for ProviderAccountError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

impl From<SaveApiKeyError> for ProviderAccountError {
    fn from(error: SaveApiKeyError) -> Self {
        match error {
            SaveApiKeyError::Empty => Self::Empty,
            SaveApiKeyError::Region => Self::Region,
            SaveApiKeyError::Rejected { reason } => Self::Rejected { reason },
            SaveApiKeyError::ProviderUnavailable { reason } => Self::ProviderUnavailable { reason },
            SaveApiKeyError::Studio(error) => Self::Studio(error),
        }
    }
}

/// A row of `provider_accounts`, as [`ACCOUNT_COLUMNS`] selects it.
#[derive(sqlx::FromRow)]
struct AccountRow {
    id: i64,
    /// The provider's slug.
    provider: String,
    label: String,
    nonce: Vec<u8>,
    ciphertext: Vec<u8>,
    /// Sealed before Provider Accounts existed, to the slug alone.
    legacy_seal: bool,
    region: Option<String>,
    quota_used_percent: Option<i16>,
    checked_at: OffsetDateTime,
    created_at: OffsetDateTime,
    active: bool,
    usage_limit_until: Option<OffsetDateTime>,
    base_url: Option<String>,
    model: Option<String>,
}

const ACCOUNT_COLUMNS: &str = "id, provider, label, nonce, ciphertext, legacy_seal, \
     region, quota_used_percent, checked_at, created_at, active, usage_limit_until, base_url, model";

/// A new row of `provider_accounts`.
struct NewAccount<'a> {
    id: i64,
    provider: Provider,
    label: &'a str,
    nonce: Vec<u8>,
    ciphertext: Vec<u8>,
    region: Option<&'a str>,
    quota_used_percent: Option<u8>,
    usage_limit_until: Option<OffsetDateTime>,
    now: OffsetDateTime,
    active: bool,
    /// LLM Custom only.
    base_url: Option<&'a str>,
    /// LLM Custom only.
    model: Option<&'a str>,
}

impl Studio {
    /// `provider`'s saved accounts, oldest first.
    pub async fn provider_accounts(
        &self,
        provider: Provider,
    ) -> Result<Vec<ProviderAccount>, Error> {
        let rows: Vec<AccountRow> = sqlx::query_as(&format!(
            "SELECT {ACCOUNT_COLUMNS} FROM provider_accounts WHERE provider = $1 \
             ORDER BY created_at, id"
        ))
        .bind(provider.slug())
        .fetch_all(&self.pool)
        .await?;
        let mut accounts = Vec::with_capacity(rows.len());
        for row in rows {
            accounts.push(self.open_account(row).await?.0);
        }
        Ok(accounts)
    }

    /// The accounts of every provider on the API Keys tab, in
    /// [`Provider::ALL`] order with LLM Custom before ElevenLabs.
    pub async fn all_provider_accounts(&self) -> Result<Vec<ProviderAccountList>, Error> {
        let tab = Provider::ALL.into_iter().flat_map(|provider| {
            (provider == Provider::ElevenLabs)
                .then_some(Provider::CustomLlm)
                .into_iter()
                .chain([provider])
        });
        let mut lists = Vec::with_capacity(Provider::ALL.len() + 1);
        for provider in tab {
            let accounts = self.provider_accounts(provider).await?;
            lists.push(ProviderAccountList { provider, accounts });
        }
        Ok(lists)
    }

    /// The id and label of `provider`'s active account, `None` when it has
    /// no account.
    pub async fn active_account(&self, provider: Provider) -> Result<Option<ActiveAccount>, Error> {
        let row: Option<(i64, String)> = sqlx::query_as(
            "SELECT id, label FROM provider_accounts WHERE provider = $1 AND active",
        )
        .bind(provider.slug())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(id, label)| ActiveAccount {
            id: ProviderAccountId::from(id),
            label,
        }))
    }

    /// Saves a new account `label` for `provider` after the provider
    /// accepted its key (spec #54, US 2). The provider's first account
    /// becomes active; later ones are added inactive. A refused key saves
    /// nothing.
    pub async fn add_provider_account(
        &self,
        provider: Provider,
        label: &str,
        key: &str,
        region: Option<&str>,
    ) -> Result<ProviderAccount, ProviderAccountError> {
        if provider == Provider::CustomLlm {
            // Saved with its endpoint: `add_custom_llm_account`.
            return Err(ProviderAccountError::BaseUrl);
        }
        self.add_account(provider, label, self.check_key(provider, key, region))
            .await
    }

    /// Saves a new account `label` for `provider` once `check` (the
    /// provider's own test of what the Operator entered) passes; `check`
    /// runs only after the label is found free. The provider's first
    /// account becomes active; later ones are added inactive.
    pub(crate) async fn add_account<E>(
        &self,
        provider: Provider,
        label: &str,
        check: impl Future<Output = Result<CheckedKey, E>>,
    ) -> Result<ProviderAccount, ProviderAccountError>
    where
        ProviderAccountError: From<E>,
    {
        let label = valid_label(label)?;
        let existing = self.provider_accounts(provider).await?;
        if provider == Provider::Telegram && !existing.is_empty() {
            return Err(ProviderAccountError::SingleAccount);
        }
        if existing
            .iter()
            .any(|account| same_label(&account.label, label))
        {
            return Err(ProviderAccountError::LabelTaken);
        }
        let master_key = self.master_key()?;
        let checked = check.await?;

        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        lock_provider(&mut tx, provider).await?;
        let (count, has_active): (i64, bool) = sqlx::query_as(
            "SELECT count(*), coalesce(bool_or(active), false) FROM provider_accounts \
             WHERE provider = $1",
        )
        .bind(provider.slug())
        .fetch_one(&mut *tx)
        .await?;
        if provider == Provider::Telegram && count > 0 {
            return Err(ProviderAccountError::SingleAccount);
        }
        let id = next_account_id(&mut tx).await?;
        let (nonce, ciphertext) = master_key.seal(&sealed_for(provider, id), &checked.key);
        insert_account(
            &mut tx,
            NewAccount {
                id,
                provider,
                label,
                nonce,
                ciphertext,
                region: checked.region.as_deref(),
                quota_used_percent: checked.quota_used_percent,
                usage_limit_until: checked.usage_limit_until,
                now,
                active: !has_active,
                base_url: checked.base_url.as_deref(),
                model: checked.model.as_deref(),
            },
        )
        .await
        .map_err(label_taken)?;
        tx.commit().await?;
        tracing::info!(
            provider = provider.slug(),
            account = id,
            "Provider Account added"
        );
        if provider == Provider::Telegram {
            self.telegram_bot_changed().await?;
        }
        self.provider_account(ProviderAccountId::from(id)).await
    }

    /// Makes `id` its provider's active account: every following call to
    /// the provider uses it, including calls by Productions already
    /// running (spec #54, US 3). Calls in flight keep the key they have.
    pub async fn activate_provider_account(
        &self,
        id: ProviderAccountId,
    ) -> Result<ProviderAccount, ProviderAccountError> {
        let provider = self.account_provider(id).await?;
        let mut tx = self.pool.begin().await?;
        lock_provider(&mut tx, provider).await?;
        // Two statements: the one-active index is checked row by row.
        sqlx::query(
            "UPDATE provider_accounts SET active = false \
             WHERE provider = $1 AND active AND id <> $2",
        )
        .bind(provider.slug())
        .bind(id.get())
        .execute(&mut *tx)
        .await?;
        let activated = sqlx::query("UPDATE provider_accounts SET active = true WHERE id = $1")
            .bind(id.get())
            .execute(&mut *tx)
            .await?;
        if activated.rows_affected() == 0 {
            return Err(ProviderAccountError::NotFound);
        }
        tx.commit().await?;
        tracing::info!(
            provider = provider.slug(),
            account = id.get(),
            "Provider Account activated"
        );
        if provider == Provider::Telegram {
            self.telegram_bot_changed().await?;
        }
        let account = self.provider_account(id).await?;
        if provider == Provider::ClaudeSubscription {
            self.claude_account_ready(&account).await?;
        }
        Ok(account)
    }

    /// Replaces the key of account `id` after the provider accepted the
    /// new one (with its region, for Azure Speech). A refused key leaves
    /// the old one in place.
    pub async fn replace_provider_account_key(
        &self,
        id: ProviderAccountId,
        key: &str,
        region: Option<&str>,
    ) -> Result<ProviderAccount, ProviderAccountError> {
        let provider = self.account_provider(id).await?;
        self.replace_account(id, provider, None, self.check_key(provider, key, region))
            .await
    }

    /// Replaces what account `id` of `provider` holds once `check` passes:
    /// its key and what the provider keeps next to it, and its name when
    /// `label` is given. A failed check, or a name another account has,
    /// leaves it as it was.
    pub(crate) async fn replace_account<E>(
        &self,
        id: ProviderAccountId,
        provider: Provider,
        label: Option<&str>,
        check: impl Future<Output = Result<CheckedKey, E>>,
    ) -> Result<ProviderAccount, ProviderAccountError>
    where
        ProviderAccountError: From<E>,
    {
        let label = label.map(valid_label).transpose()?;
        let master_key = self.master_key()?;
        let checked = check.await?;
        let (nonce, ciphertext) = master_key.seal(&sealed_for(provider, id.get()), &checked.key);
        let updated = sqlx::query(
            "UPDATE provider_accounts SET nonce = $2, ciphertext = $3, legacy_seal = false, \
             quota_used_percent = $4, region = $5, check_result = 'valid', checked_at = $6, \
             usage_limit_until = $7, base_url = $8, model = $9, label = coalesce($10, label) \
             WHERE id = $1 AND provider = $11",
        )
        .bind(id.get())
        .bind(nonce)
        .bind(ciphertext)
        .bind(checked.quota_used_percent.map(i16::from))
        .bind(checked.region.as_deref())
        .bind(self.clock.now())
        .bind(checked.usage_limit_until)
        .bind(checked.base_url.as_deref())
        .bind(checked.model.as_deref())
        .bind(label)
        .bind(provider.slug())
        .execute(&self.pool)
        .await
        .map_err(label_taken)?;
        if updated.rows_affected() == 0 {
            return Err(ProviderAccountError::NotFound);
        }
        tracing::info!(
            provider = provider.slug(),
            account = id.get(),
            "Provider Account key replaced"
        );
        let account = self.provider_account(id).await?;
        if provider == Provider::Telegram && account.active {
            self.telegram_bot_changed().await?;
        }
        if provider == Provider::ClaudeSubscription && account.active {
            self.claude_account_ready(&account).await?;
        }
        Ok(account)
    }

    /// Renames account `id`. Its key stays as it is.
    pub async fn rename_provider_account(
        &self,
        id: ProviderAccountId,
        label: &str,
    ) -> Result<ProviderAccount, ProviderAccountError> {
        let label = valid_label(label)?;
        let renamed = sqlx::query("UPDATE provider_accounts SET label = $2 WHERE id = $1")
            .bind(id.get())
            .bind(label)
            .execute(&self.pool)
            .await
            .map_err(label_taken)?;
        if renamed.rows_affected() == 0 {
            return Err(ProviderAccountError::NotFound);
        }
        self.provider_account(id).await
    }

    /// Deletes account `id` (spec #54, US 4). The active account is kept
    /// while its provider has others; deleting a provider's only account
    /// leaves the provider without a key.
    pub async fn delete_provider_account(
        &self,
        id: ProviderAccountId,
    ) -> Result<(), ProviderAccountError> {
        let provider = self.account_provider(id).await?;
        let mut tx = self.pool.begin().await?;
        lock_provider(&mut tx, provider).await?;
        let row: Option<(bool, i64)> = sqlx::query_as(
            "SELECT active, (SELECT count(*) FROM provider_accounts o \
                             WHERE o.provider = a.provider AND o.id <> a.id) \
             FROM provider_accounts a WHERE id = $1",
        )
        .bind(id.get())
        .fetch_optional(&mut *tx)
        .await?;
        match row {
            None => return Err(ProviderAccountError::NotFound),
            Some((true, others)) if others > 0 => {
                return Err(ProviderAccountError::ActiveAccountInUse);
            }
            Some((_, 0))
                if provider == Provider::CustomLlm
                    && crate::claude_settings::custom_llm_in_use(&mut tx).await? =>
            {
                return Err(ProviderAccountError::LanguageModelInUse);
            }
            Some(_) => {}
        }
        sqlx::query("DELETE FROM provider_accounts WHERE id = $1")
            .bind(id.get())
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        tracing::info!(
            provider = provider.slug(),
            account = id.get(),
            "Provider Account deleted"
        );
        Ok(())
    }

    async fn provider_account(
        &self,
        id: ProviderAccountId,
    ) -> Result<ProviderAccount, ProviderAccountError> {
        Ok(self.provider_account_with_key(id).await?.0)
    }

    /// Account `id` and its key (`None` when this master key cannot read
    /// it).
    pub(crate) async fn provider_account_with_key(
        &self,
        id: ProviderAccountId,
    ) -> Result<(ProviderAccount, Option<ApiKey>), ProviderAccountError> {
        let row: Option<AccountRow> = sqlx::query_as(&format!(
            "SELECT {ACCOUNT_COLUMNS} FROM provider_accounts WHERE id = $1"
        ))
        .bind(id.get())
        .fetch_optional(&self.pool)
        .await?;
        let row = row.ok_or(ProviderAccountError::NotFound)?;
        Ok(self.open_account(row).await?)
    }

    async fn account_provider(
        &self,
        id: ProviderAccountId,
    ) -> Result<Provider, ProviderAccountError> {
        let slug: Option<String> =
            sqlx::query_scalar("SELECT provider FROM provider_accounts WHERE id = $1")
                .bind(id.get())
                .fetch_optional(&self.pool)
                .await?;
        let slug = slug.ok_or(ProviderAccountError::NotFound)?;
        Ok(provider_of(&slug)?)
    }

    /// The account in `row` and its decrypted key (`None` when this master
    /// key cannot read it). A key sealed before Provider Accounts existed
    /// is sealed again to its account on the way.
    async fn open_account(
        &self,
        row: AccountRow,
    ) -> Result<(ProviderAccount, Option<ApiKey>), Error> {
        let AccountRow {
            id,
            provider: slug,
            label,
            nonce,
            ciphertext,
            legacy_seal,
            region,
            quota_used_percent,
            checked_at,
            created_at,
            active,
            usage_limit_until,
            base_url,
            model,
        } = row;
        let provider = provider_of(&slug)?;
        let master_key = self.master_key()?;
        let context = if legacy_seal {
            slug.clone()
        } else {
            sealed_for(provider, id)
        };
        let key = master_key.open(&context, &nonce, &ciphertext);
        match &key {
            Some(key) if legacy_seal => {
                let (nonce, ciphertext) = master_key.seal(&sealed_for(provider, id), key);
                sqlx::query(
                    "UPDATE provider_accounts SET nonce = $2, ciphertext = $3, \
                     legacy_seal = false WHERE id = $1 AND legacy_seal",
                )
                .bind(id)
                .bind(nonce)
                .bind(ciphertext)
                .execute(&self.pool)
                .await?;
            }
            Some(_) => {}
            None => tracing::warn!(
                provider = provider.slug(),
                account = id,
                "saved API key cannot be decrypted with this master key; it must be entered again"
            ),
        }
        // An LLM Custom account without an API key seals an empty one.
        let keyless = key.as_deref() == Some("");
        let account = ProviderAccount {
            id: ProviderAccountId::from(id),
            provider,
            label,
            active,
            masked: key.as_deref().filter(|key| !key.is_empty()).map(mask),
            quota_used_percent: quota_used_percent.and_then(|used| u8::try_from(used).ok()),
            region,
            checked_at,
            created_at,
            usage_limit_until,
            base_url,
            model,
            keyless,
        };
        Ok((account, key.map(ApiKey)))
    }
}

/// The associated data a key is sealed with: its provider and account, so
/// a ciphertext moved to another row no longer opens.
fn sealed_for(provider: Provider, id: i64) -> String {
    format!("{}:{id}", provider.slug())
}

fn provider_of(slug: &str) -> Result<Provider, Error> {
    Provider::from_slug(slug)
        .ok_or_else(|| Error::Internal(format!("unknown provider {slug:?} in provider_accounts")))
}

/// `label` trimmed, if it is a usable account name.
fn valid_label(label: &str) -> Result<&str, ProviderAccountError> {
    let label = label.trim();
    if label.is_empty() {
        return Err(ProviderAccountError::LabelMissing);
    }
    if label.chars().count() > ACCOUNT_LABEL_MAX_CHARS {
        return Err(ProviderAccountError::LabelTooLong);
    }
    Ok(label)
}

/// Labels compare ignoring case, as the database's unique index does.
fn same_label(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// A label clash reported by the database becomes [`LabelTaken`].
///
/// [`LabelTaken`]: ProviderAccountError::LabelTaken
fn label_taken(error: sqlx::Error) -> ProviderAccountError {
    match &error {
        sqlx::Error::Database(database)
            if database.constraint() == Some("provider_accounts_label") =>
        {
            ProviderAccountError::LabelTaken
        }
        _ => error.into(),
    }
}

/// Serialises changes to one provider's accounts (the one-active rule spans
/// rows).
pub(crate) async fn lock_provider(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    provider: Provider,
) -> Result<(), sqlx::Error> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("provider_accounts:{}", provider.slug()))
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// A fresh account id, known before the row is written so the key can be
/// sealed to it.
async fn next_account_id(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT nextval(pg_get_serial_sequence('provider_accounts', 'id'))")
        .fetch_one(&mut **tx)
        .await
}

async fn insert_account(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    account: NewAccount<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO provider_accounts (id, provider, label, nonce, ciphertext, region, \
         quota_used_percent, checked_at, created_at, active, usage_limit_until, base_url, model) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, $9, $10, $11, $12)",
    )
    .bind(account.id)
    .bind(account.provider.slug())
    .bind(account.label)
    .bind(account.nonce)
    .bind(account.ciphertext)
    .bind(account.region)
    .bind(account.quota_used_percent.map(i16::from))
    .bind(account.now)
    .bind(account.active)
    .bind(account.usage_limit_until)
    .bind(account.base_url)
    .bind(account.model)
    .execute(&mut **tx)
    .await?;
    Ok(())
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

    fn account_key(
        &self,
        provider: Provider,
    ) -> providers::BoxFuture<'_, Result<Option<AccountKey>, providers::ProviderError>> {
        Box::pin(async move {
            self.0
                .stored_key(provider)
                .await
                .map(|stored| {
                    stored.map(|stored| AccountKey {
                        key: stored.key.0,
                        account: Some(stored.account),
                    })
                })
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

    fn active_account(
        &self,
        provider: Provider,
    ) -> providers::BoxFuture<'_, Result<Option<ActiveAccount>, providers::ProviderError>> {
        Box::pin(async move {
            self.0.active_account(provider).await.map_err(|error| {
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

    fn language_model(
        &self,
        task: LanguageTask,
    ) -> providers::BoxFuture<'_, Result<LanguageModel, providers::ProviderError>> {
        Box::pin(async move {
            self.0.language_model(task).await.map_err(|error| {
                providers::ProviderError::retryable(format!("language model unavailable: {error}"))
            })
        })
    }

    fn custom_llm(
        &self,
    ) -> providers::BoxFuture<'_, Result<Option<CustomLlmAccount>, providers::ProviderError>> {
        Box::pin(async move {
            self.0.active_custom_llm().await.map_err(|error| {
                providers::ProviderError::retryable(format!(
                    "LLM Custom account unavailable: {error}"
                ))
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
