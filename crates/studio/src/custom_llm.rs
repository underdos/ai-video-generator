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

use crate::api_keys::{CheckedKey, ProviderAccount, ProviderAccountError, ProviderAccountId};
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
    /// Tests the endpoint and saves it as a new LLM Custom account, through
    /// the common Provider Account path. The first account becomes active;
    /// later ones are added inactive. An endpoint that fails its test saves
    /// nothing.
    pub async fn add_custom_llm_account(
        &self,
        fields: CustomLlmFields<'_>,
    ) -> Result<ProviderAccount, ProviderAccountError> {
        let endpoint = endpoint(fields.base_url, fields.model, fields.api_key)?;
        self.add_account(
            Provider::CustomLlm,
            fields.label,
            self.test_endpoint(endpoint),
        )
        .await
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
        let (current, current_key) = self.provider_account_with_key(id).await?;
        if current.provider != Provider::CustomLlm {
            return Err(ProviderAccountError::NotFound);
        }
        let new_key = fields.api_key.map(str::trim).filter(|key| !key.is_empty());
        let key = new_key.or(current_key.as_ref().map(|key| key.expose()));
        let endpoint = endpoint(fields.base_url, fields.model, key)?;
        let changed = new_key.is_some()
            || current.base_url.as_deref() != Some(endpoint.base_url())
            || current.model.as_deref() != Some(endpoint.model());
        if !changed {
            return self.rename_provider_account(id, fields.label).await;
        }
        if current_key.is_none() && new_key.is_none() {
            // This master key cannot read the saved key: enter it again.
            return Err(ProviderAccountError::Empty);
        }
        let account = self
            .replace_account(
                id,
                Provider::CustomLlm,
                Some(fields.label),
                self.test_endpoint(endpoint),
            )
            .await?;
        tracing::info!(account = id.get(), "LLM Custom endpoint changed");
        Ok(account)
    }

    /// The active LLM Custom account with its endpoint, for the adapters
    /// (spec #64, US 18): `None` when no account is saved, or this master
    /// key cannot read its key.
    pub(crate) async fn active_custom_llm(&self) -> Result<Option<CustomLlmAccount>, Error> {
        let Some((account, key)) = self.active_account_with_key(Provider::CustomLlm).await? else {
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

    /// Asks the server whether `endpoint` works (US 12): what the account
    /// saves when it does.
    async fn test_endpoint(&self, endpoint: Endpoint) -> Result<CheckedKey, ProviderAccountError> {
        let check = self.key_validator.check_endpoint(&endpoint).await;
        let error = match check {
            EndpointCheck::Valid => {
                return Ok(CheckedKey {
                    key: endpoint.api_key().unwrap_or_default().to_owned(),
                    base_url: Some(endpoint.base_url().to_owned()),
                    model: Some(endpoint.model().to_owned()),
                    ..CheckedKey::default()
                });
            }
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
