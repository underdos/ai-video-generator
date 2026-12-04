//! Character References at the Storyboard Gate (spec #1, US 56, 57): the
//! image that fixes each Character's look in every still. New Characters'
//! references are made in the Storyboard step and can be made again here;
//! Recurring Characters reuse the reference their Niche keeps, locked.

use queue::Queue;
use sqlx::Row;

use crate::pipeline::{self, Step};
use crate::{CharacterId, ProductionId, StoryboardGateError, Studio};

/// Identifies a new Character of one Production (a Character its Story
/// names that is not one of the Niche's Recurring Characters).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NewCharacterId(i64);

impl NewCharacterId {
    pub fn get(self) -> i64 {
        self.0
    }
}

impl From<i64> for NewCharacterId {
    fn from(id: i64) -> Self {
        Self(id)
    }
}

/// Whose Character Reference it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceKind {
    /// A Recurring Character's: kept by the Niche and locked here.
    Recurring(CharacterId),
    /// A new Character's: made for this Production, and regenerable at the
    /// Storyboard Gate.
    New(NewCharacterId),
}

/// One Character's reference, as the Storyboard Gate shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryboardCharacter {
    pub name: String,
    pub kind: ReferenceKind,
    /// The reference file, once there is one: for a new Character the
    /// Production's asset key, for a Recurring Character the Niche's file
    /// name (it changes with every new reference).
    pub reference: Option<String>,
    /// A new reference is being made.
    pub regenerating: bool,
    /// Why the latest attempt to make one failed.
    pub error: Option<String>,
}

impl Studio {
    /// Makes the Character Reference of the new Character `character`
    /// again while the Production waits at the Storyboard Gate. It runs in
    /// the background; once the new reference is stored, every still the
    /// Character is in is made again from it.
    pub async fn regenerate_new_character_reference(
        &self,
        production: ProductionId,
        character: NewCharacterId,
    ) -> Result<(), StoryboardGateError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let dry_run = self.lock_at_gate(&mut tx, production).await?;
        let row = sqlx::query(
            "SELECT name, reference_regenerating FROM production_characters \
             WHERE id = $1 AND production_id = $2 FOR UPDATE",
        )
        .bind(character.0)
        .bind(production.get())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(StoryboardGateError::CharacterNotFound)?;
        if row.try_get::<bool, _>("reference_regenerating")? {
            return Err(StoryboardGateError::Regenerating);
        }
        let name: String = row.try_get("name")?;
        sqlx::query(
            "UPDATE production_characters SET reference_regenerating = true, \
             reference_error = NULL WHERE id = $1",
        )
        .bind(character.0)
        .execute(&mut *tx)
        .await?;
        Queue::enqueue(
            &mut tx,
            &pipeline::regenerate_reference_job(production, character.0, dry_run, now),
        )
        .await?;
        let message = format!("Character Reference · {name} diulang");
        pipeline::log_event(&mut tx, production, Step::Storyboard, &message, now).await?;
        tx.commit().await?;
        Ok(())
    }
}
