//! "Kredit habis" (spec #54, US 23–25): a provider refused a paid call
//! because the active account has no credit left. The pipeline stops the
//! Production at that step with no automatic retry, recording the
//! provider, the active account's label, the provider's message, and the
//! Scene the step was making. Coba lagi ([`Studio::retry_production`])
//! goes on from there with whichever account is active then. Nothing
//! switches account or provider on its own.

use sqlx::{PgConnection, Row};

use crate::{Error, ProductionId, Provider, Studio};

/// Why a Production stopped for lack of credit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutOfCredit {
    pub provider: Provider,
    /// The label of the provider's active account when it stopped; `None`
    /// when the provider had no account.
    pub account: Option<String>,
    /// The provider's own message, e.g. `403 Forbidden: User is locked.`
    pub message: String,
    /// The Scene (1-based) the step was making, when it was making one.
    pub scene: Option<u32>,
    /// How many Scenes the Production's Story has.
    pub scenes: u32,
}

impl OutOfCredit {
    /// The failure's reason, as the step, the activity log and Telegram
    /// show it: `Kredit habis · fal.ai, akun “Pribadi”: 403 Forbidden: …`.
    pub fn reason(&self) -> String {
        match &self.account {
            Some(account) => format!(
                "Kredit habis · {}, akun “{account}”: {}",
                self.provider.name(),
                self.message
            ),
            None => format!("Kredit habis · {}: {}", self.provider.name(), self.message),
        }
    }
}

impl Studio {
    /// What to record when `provider` refused for lack of credit with
    /// `message` while the step was making `scene`.
    pub(crate) async fn out_of_credit(
        &self,
        provider: Provider,
        message: &str,
        scene: Option<u32>,
    ) -> Result<OutOfCredit, Error> {
        let account = self.active_account(provider).await?;
        Ok(OutOfCredit {
            provider,
            account: account.map(|account| account.label),
            message: provider_message(provider, message).to_owned(),
            scene,
            // Filled in when the Production is read.
            scenes: 0,
        })
    }
}

/// `message` without the provider's name the adapter put first
/// (`fal.ai: 403 Forbidden` → `403 Forbidden`).
fn provider_message(provider: Provider, message: &str) -> &str {
    let name = provider.name();
    message
        .strip_prefix(name)
        .or_else(|| message.strip_prefix("Claude"))
        .and_then(|rest| rest.strip_prefix(": "))
        .unwrap_or(message)
}

/// The Production `id`'s stop for lack of credit, from its row (which
/// selected the `out_of_credit_*` columns), while it is failed for it.
pub(crate) async fn read(
    conn: &mut PgConnection,
    id: ProductionId,
    row: &sqlx::postgres::PgRow,
) -> Result<Option<OutOfCredit>, Error> {
    let provider: Option<String> = row.try_get("out_of_credit_provider")?;
    let Some(provider) = provider.as_deref().and_then(Provider::from_slug) else {
        return Ok(None);
    };
    let scenes: i64 = sqlx::query_scalar("SELECT count(*) FROM scenes WHERE production_id = $1")
        .bind(id.get())
        .fetch_one(&mut *conn)
        .await?;
    Ok(Some(OutOfCredit {
        provider,
        account: row.try_get("out_of_credit_account")?,
        message: row
            .try_get::<Option<String>, _>("out_of_credit_message")?
            .unwrap_or_default(),
        scene: row
            .try_get::<Option<i32>, _>("out_of_credit_scene")?
            .and_then(|scene| u32::try_from(scene).ok()),
        scenes: u32::try_from(scenes).unwrap_or(0),
    }))
}
