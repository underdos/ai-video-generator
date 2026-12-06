//! "Kredit habis" (spec #54, US 23–25): a provider refused a paid call
//! because the account the call used has no credit left. The pipeline stops
//! the Production at that step with no automatic retry, recording the
//! provider, that account's label, the provider's message, and the Scene
//! the step was making. Coba lagi ([`Studio::retry_production`]) goes on
//! from there with whichever account is active then. A regeneration at the
//! Storyboard Gate that runs out of credit is reported at the Gate instead
//! (`pipeline::regenerate_now`). Nothing switches account or provider on
//! its own.
//!
//! This module is the only one that reads or writes the
//! `productions.out_of_credit_*` columns.

use providers::ProviderError;
use sqlx::{PgConnection, Row};

use crate::{Error, ProductionId, Provider, Studio};

/// Why a Production stopped for lack of credit, as it is read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutOfCredit {
    pub provider: Provider,
    /// The label of the account the refused call used; `None` when the
    /// provider had no account (or it was deleted since).
    pub account: Option<String>,
    /// The provider's own message, e.g. `403 Forbidden: User is locked.`
    pub message: String,
    /// The Scene (1-based) the step was making, when it was making one.
    pub scene: Option<u32>,
    /// How many Scenes the Production's Story has.
    pub scenes: u32,
}

/// A provider's refusal for lack of credit, as it is recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CreditStop {
    pub provider: Provider,
    pub account: Option<String>,
    pub message: String,
    pub scene: Option<u32>,
}

impl CreditStop {
    /// The failure's reason, as the step, the activity log, the Storyboard
    /// Gate and Telegram show it: `Kredit habis · fal.ai, akun “Pribadi”:
    /// 403 Forbidden: …`.
    pub fn reason(&self) -> String {
        let provider = self.provider.name();
        match &self.account {
            Some(account) => format!(
                "Kredit habis · {provider}, akun “{account}”: {}",
                self.message
            ),
            None => format!("Kredit habis · {provider}: {}", self.message),
        }
    }
}

impl Studio {
    /// The stop to record when `error` is a refusal for lack of credit
    /// while the step was making `scene`; `None` for any other error. It
    /// names the account the call used, or the provider's active account
    /// when the adapter did not say (stand-ins).
    pub(crate) async fn credit_stop(
        &self,
        error: &ProviderError,
        scene: Option<u32>,
    ) -> Result<Option<CreditStop>, Error> {
        let Some(provider) = error.out_of_credit else {
            return Ok(None);
        };
        let account = match error.account {
            Some(id) => {
                sqlx::query_scalar("SELECT label FROM provider_accounts WHERE id = $1")
                    .bind(id.get())
                    .fetch_optional(&self.pool)
                    .await?
            }
            None => self
                .active_account(provider)
                .await?
                .map(|account| account.label),
        };
        Ok(Some(CreditStop {
            provider,
            account,
            message: provider_message(provider, &error.message).to_owned(),
            scene,
        }))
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

/// Records why the Production `id` failed for lack of credit, or, with
/// `None`, that it did not (Coba lagi, a failure for another reason).
pub(crate) async fn record(
    conn: &mut PgConnection,
    id: ProductionId,
    stop: Option<&CreditStop>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE productions SET out_of_credit_provider = $2, out_of_credit_account = $3, \
         out_of_credit_message = $4, out_of_credit_scene = $5 WHERE id = $1",
    )
    .bind(id.get())
    .bind(stop.map(|stop| stop.provider.slug()))
    .bind(stop.and_then(|stop| stop.account.as_deref()))
    .bind(stop.map(|stop| stop.message.as_str()))
    .bind(
        stop.and_then(|stop| stop.scene)
            .map(|scene| i32::try_from(scene).unwrap_or(i32::MAX)),
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// The columns [`read`] needs, for a `SELECT` of `productions p`.
pub(crate) const COLUMNS: &str = "p.out_of_credit_provider, p.out_of_credit_account, \
     p.out_of_credit_message, p.out_of_credit_scene";

/// The Production `id`'s stop for lack of credit, from its row (which
/// selected [`COLUMNS`]), while it is failed for it.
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
