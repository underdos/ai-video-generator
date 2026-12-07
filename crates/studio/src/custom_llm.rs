//! LLM Custom accounts (spec #64, US 11–13): the Operator's own
//! OpenAI-compatible endpoints, kept as Provider Accounts of
//! [`Provider::CustomLlm`]. Each holds a base URL and a model in plain
//! text and an optional API key, sealed like every other key (an account
//! without one seals an empty key). An endpoint is tested before it is
//! saved, and again whenever its base URL, model or key changes.
//!
//! Activating, renaming and deleting use the common Provider Account
//! commands.

use providers::keys::Provider;
use providers::openai_compat::{CustomLlmAccount, Endpoint, EndpointCheck, EndpointError};

use crate::api_keys::{
    ACCOUNT_COLUMNS, AccountRow, NewAccount, ProviderAccount, ProviderAccountError,
    ProviderAccountId, insert_account, label_taken, lock_provider, next_account_id, same_label,
    sealed_for, valid_label,
};
use crate::{Error, Studio};

/// What the Operator enters for an LLM Custom account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustomLlmFields<'a> {
    /// The account's name, e.g. `Server rumah`.
    pub label: &'a str,
    /// E.g. `http://10.0.0.5:8000/v1`; `/v1` is appended when missing.
    pub base_url: &'a str,
    /// The model name exactly as the server lists it.
    pub model: &'a str,
    /// The server's API key: `None` or empty for a server without one,
    /// or, when editing, to keep the account's key.
    pub api_key: Option<&'a str>,
}

impl Studio {
    /// Tests the endpoint and saves it as a new LLM Custom account. The
    /// first account becomes active; later ones are added inactive. An
    /// endpoint that fails its test saves nothing.
    pub async fn add_custom_llm_account(
        &self,
        fields: CustomLlmFields<'_>,
    ) -> Result<ProviderAccount, ProviderAccountError> {
        let label = valid_label(fields.label)?;
        let endpoint = endpoint(fields.base_url, fields.model, fields.api_key)?;
        if self
            .provider_accounts(Provider::CustomLlm)
            .await?
            .iter()
            .any(|account| same_label(&account.label, label))
        {
            return Err(ProviderAccountError::LabelTaken);
        }
        let master_key = self.master_key()?;
        self.test_endpoint(&endpoint).await?;

        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        lock_provider(&mut tx, Provider::CustomLlm).await?;
        let has_active: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM provider_accounts WHERE provider = $1 AND active)",
        )
        .bind(Provider::CustomLlm.slug())
        .fetch_one(&mut *tx)
        .await?;
        let id = next_account_id(&mut tx).await?;
        let (nonce, ciphertext) = master_key.seal(
            &sealed_for(Provider::CustomLlm, id),
            endpoint.api_key().unwrap_or_default(),
        );
        insert_account(
            &mut tx,
            NewAccount {
                id,
                provider: Provider::CustomLlm,
                label,
                nonce,
                ciphertext,
                region: None,
                quota_used_percent: None,
                usage_limit_until: None,
                now,
                active: !has_active,
                base_url: Some(endpoint.base_url()),
                model: Some(endpoint.model()),
            },
        )
        .await
        .map_err(label_taken)?;
        tx.commit().await?;
        tracing::info!(account = id, "LLM Custom account added");
        self.provider_account(ProviderAccountId::from(id)).await
    }

    /// Renames LLM Custom account `id` and sets its base URL, model and,
    /// when `fields.api_key` is given, its key. A new base URL, model or
    /// key is tested first; an endpoint that fails leaves the account as it
    /// was. A name change alone is not tested.
    pub async fn edit_custom_llm_account(
        &self,
        id: ProviderAccountId,
        fields: CustomLlmFields<'_>,
    ) -> Result<ProviderAccount, ProviderAccountError> {
        let label = valid_label(fields.label)?;
        let (current, current_key) = self.custom_llm_account(id).await?;
        let new_key = fields.api_key.map(str::trim).filter(|key| !key.is_empty());
        let key = new_key.or(current_key.as_deref());
        let endpoint = endpoint(fields.base_url, fields.model, key)?;
        let changed = new_key.is_some()
            || current.base_url.as_deref() != Some(endpoint.base_url())
            || current.model.as_deref() != Some(endpoint.model());

        let mut sealed = None;
        let mut checked_at = None;
        if changed {
            if current_key.is_none() && new_key.is_none() {
                // This master key cannot read the saved key: enter it again.
                return Err(ProviderAccountError::Empty);
            }
            let master_key = self.master_key()?;
            self.test_endpoint(&endpoint).await?;
            if let Some(key) = new_key {
                sealed = Some(master_key.seal(&sealed_for(Provider::CustomLlm, id.get()), key));
            }
            checked_at = Some(self.clock.now());
        }
        let (nonce, ciphertext) = sealed.unzip();
        let updated = sqlx::query(
            "UPDATE provider_accounts SET label = $2, base_url = $3, model = $4, \
             nonce = coalesce($5, nonce), ciphertext = coalesce($6, ciphertext), \
             checked_at = coalesce($7, checked_at) \
             WHERE id = $1 AND provider = $8",
        )
        .bind(id.get())
        .bind(label)
        .bind(endpoint.base_url())
        .bind(endpoint.model())
        .bind(nonce)
        .bind(ciphertext)
        .bind(checked_at)
        .bind(Provider::CustomLlm.slug())
        .execute(&self.pool)
        .await
        .map_err(label_taken)?;
        if updated.rows_affected() == 0 {
            return Err(ProviderAccountError::NotFound);
        }
        tracing::info!(
            account = id.get(),
            tested = changed,
            "LLM Custom account edited"
        );
        self.provider_account(id).await
    }

    /// The active LLM Custom account with its endpoint, for the adapters
    /// (spec #64, US 18): `None` when no account is saved, or this master
    /// key cannot read its key.
    pub(crate) async fn active_custom_llm(&self) -> Result<Option<CustomLlmAccount>, Error> {
        let row: Option<AccountRow> = sqlx::query_as(&format!(
            "SELECT {ACCOUNT_COLUMNS} FROM provider_accounts WHERE provider = $1 AND active"
        ))
        .bind(Provider::CustomLlm.slug())
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let (account, key) = self.open_account(row).await?;
        let Some(key) = key else {
            return Ok(None);
        };
        let endpoint = Endpoint::new(
            account.base_url.as_deref().unwrap_or_default(),
            account.model.as_deref().unwrap_or_default(),
            Some(key.expose()),
        )
        .map_err(|error| {
            Error::Internal(format!("LLM Custom account {}: {error}", account.id.get()))
        })?;
        Ok(Some(CustomLlmAccount {
            id: account.id,
            label: account.label,
            endpoint,
        }))
    }

    /// LLM Custom account `id` and its key (`None` when this master key
    /// cannot read it; empty for an account without one).
    async fn custom_llm_account(
        &self,
        id: ProviderAccountId,
    ) -> Result<(ProviderAccount, Option<String>), ProviderAccountError> {
        let row: Option<AccountRow> = sqlx::query_as(&format!(
            "SELECT {ACCOUNT_COLUMNS} FROM provider_accounts WHERE id = $1 AND provider = $2"
        ))
        .bind(id.get())
        .bind(Provider::CustomLlm.slug())
        .fetch_optional(&self.pool)
        .await?;
        let row = row.ok_or(ProviderAccountError::NotFound)?;
        let (account, key) = self.open_account(row).await?;
        Ok((account, key.map(|key| key.expose().to_owned())))
    }

    /// Asks the server whether the endpoint works (US 12).
    async fn test_endpoint(&self, endpoint: &Endpoint) -> Result<(), ProviderAccountError> {
        let check = self.key_validator.check_endpoint(endpoint).await;
        let error = match check {
            EndpointCheck::Valid => return Ok(()),
            EndpointCheck::Rejected { reason } => ProviderAccountError::Rejected { reason },
            EndpointCheck::Unreachable { reason } => {
                ProviderAccountError::ProviderUnavailable { reason }
            }
            EndpointCheck::ModelMissing { model, available } => {
                ProviderAccountError::ModelMissing { model, available }
            }
            EndpointCheck::NoJsonSchema { reason } => ProviderAccountError::NoJsonSchema { reason },
        };
        tracing::info!(
            base_url = endpoint.base_url(),
            model = endpoint.model(),
            %error,
            "LLM Custom endpoint refused"
        );
        Err(error)
    }
}

/// The endpoint the Operator entered, or which field is wrong.
fn endpoint(
    base_url: &str,
    model: &str,
    api_key: Option<&str>,
) -> Result<Endpoint, ProviderAccountError> {
    Endpoint::new(base_url, model, api_key).map_err(|error| match error {
        EndpointError::BaseUrl => ProviderAccountError::BaseUrl,
        EndpointError::ModelEmpty => ProviderAccountError::ModelEmpty,
    })
}
