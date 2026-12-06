//! *Coba lagi dari langkah ini*: the Operator retries a failed Production
//! from the step that failed (US 73). The step runs again from the start;
//! because every step skips what it already recorded, finished work (a
//! Line's voice, a Scene's still) is reused, not made or charged again.

use sqlx::Row;

use crate::pipeline::{self, Step};
use crate::{Error, ProductionId, ProductionStatus, Studio};

/// Why a Production could not be retried.
#[derive(Debug, thiserror::Error)]
pub enum RetryProductionError {
    #[error("the Production does not exist")]
    ProductionNotFound,
    #[error("the Production has not failed")]
    NotFailed,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for RetryProductionError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

impl Studio {
    /// Puts the failed Production `id` back in line at the step that
    /// failed. It runs as soon as a place is free.
    pub async fn retry_production(&self, id: ProductionId) -> Result<(), RetryProductionError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query("SELECT status, step FROM productions WHERE id = $1 FOR UPDATE")
            .bind(id.get())
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(RetryProductionError::ProductionNotFound)?;
        let status: String = row.try_get("status")?;
        if status != ProductionStatus::Failed.code() {
            return Err(RetryProductionError::NotFailed);
        }
        let step: String = row.try_get("step")?;
        let step = Step::from_slug(&step)
            .ok_or_else(|| Error::Internal(format!("unknown step {step:?}")))?;

        sqlx::query(
            "UPDATE production_steps SET state = 'pending', detail = NULL, finished_at = NULL, \
             retries = 0 WHERE production_id = $1 AND step = $2",
        )
        .bind(id.get())
        .bind(step.slug())
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE productions SET error = NULL, out_of_credit_provider = NULL, \
             out_of_credit_account = NULL, out_of_credit_message = NULL, \
             out_of_credit_scene = NULL WHERE id = $1",
        )
        .bind(id.get())
        .execute(&mut *tx)
        .await?;
        let message = format!("Dicoba lagi dari {} oleh Operator", step.label());
        pipeline::log_event(&mut tx, id, step, &message, now).await?;
        pipeline::queue_production(&mut tx, id, step, now).await?;
        tx.commit().await?;
        tracing::info!(
            production = id.get(),
            step = step.slug(),
            "Production retried"
        );
        Ok(())
    }
}
