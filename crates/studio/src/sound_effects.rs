//! Sound Effects per Scene (US 19, 79): the per-Niche switch, the Sound
//! Effect moments a Story marks (stored with its Scenes), and where each
//! one lands on the video timeline once the Lines are voiced.
//!
//! The music step generates them (`pipeline/music.rs`); assembly places
//! them with [`placed`].

use std::time::Duration;

use providers::sound_effects::ElevenLabsSoundEffects;
use providers::writer::SoundEffectDraft;
use sqlx::{PgConnection, Row};

use crate::voicing::word_timings;
use crate::{Error, NicheId, ProductionId, SaveNicheError, Studio};

/// A Sound Effect of a Production, where it lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundEffect {
    /// The Scene it belongs to (1 = the first).
    pub scene: u32,
    /// What it sounds like.
    pub description: String,
    /// When it starts on the video timeline; `None` until the Lines are
    /// voiced.
    pub at: Option<Duration>,
    /// How long it was asked to last.
    pub duration: Duration,
    /// Its generated sound's asset key; `None` until generated, or when
    /// the provider refused to make it.
    pub audio: Option<String>,
}

/// What a typical Sound Effect costs at the list price.
pub fn sound_effect_cost() -> crate::Cost {
    ElevenLabsSoundEffects::typical_cost()
}

impl Studio {
    /// Turns Sound Effects on or off for the Niche `id`. Productions follow
    /// it from their next step on.
    pub async fn set_sound_effects(&self, id: NicheId, on: bool) -> Result<(), SaveNicheError> {
        let updated =
            sqlx::query("UPDATE niches SET sound_effects = $2, updated_at = $3 WHERE id = $1")
                .bind(id.get())
                .bind(on)
                .bind(self.clock.now())
                .execute(&self.pool)
                .await?
                .rows_affected();
        if updated == 0 {
            return Err(SaveNicheError::NotFound);
        }
        Ok(())
    }

    /// The Sound Effects of the Production `id`, in timeline order.
    pub async fn production_sound_effects(
        &self,
        id: ProductionId,
    ) -> Result<Vec<SoundEffect>, Error> {
        let mut conn = self.pool.acquire().await?;
        Ok(placed(&mut conn, id).await?)
    }

    /// The Sound Effects of the Niche's most recent Production whose Story
    /// marked any: examples of what the writer asks for.
    pub async fn latest_sound_effects(&self, niche: NicheId) -> Result<Vec<SoundEffect>, Error> {
        let production: Option<i64> = sqlx::query_scalar(
            "SELECT p.id FROM productions p \
             WHERE p.niche_id = $1 AND EXISTS (SELECT 1 FROM sound_effects e \
                 JOIN scenes s ON s.id = e.scene_id WHERE s.production_id = p.id) \
             ORDER BY p.id DESC LIMIT 1",
        )
        .bind(niche.get())
        .fetch_optional(&self.pool)
        .await?;
        match production {
            Some(id) => self.production_sound_effects(ProductionId::from(id)).await,
            None => Ok(Vec::new()),
        }
    }
}

/// Saves the Sound Effects the writer marked in the Scene `scene`.
pub(crate) async fn insert(
    conn: &mut PgConnection,
    scene: i64,
    effects: &[SoundEffectDraft],
) -> Result<(), sqlx::Error> {
    let effects = effects
        .iter()
        .filter(|effect| !effect.description.trim().is_empty());
    for (position, effect) in (0i32..).zip(effects) {
        sqlx::query(
            "INSERT INTO sound_effects \
             (scene_id, position, description, line_position, word, duration_ms) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(scene)
        .bind(position)
        .bind(effect.description.trim())
        .bind(i32::try_from(effect.line).unwrap_or(i32::MAX))
        .bind(
            effect
                .word
                .as_deref()
                .map(str::trim)
                .filter(|word| !word.is_empty()),
        )
        .bind(i32::try_from(effect.duration_ms.max(1)).unwrap_or(i32::MAX))
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// The Sound Effects the Scene `scene` marks, as the writer gave them.
pub(crate) async fn drafts(
    conn: &mut PgConnection,
    scene: i64,
) -> Result<Vec<SoundEffectDraft>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT description, line_position, word, duration_ms FROM sound_effects \
         WHERE scene_id = $1 ORDER BY position",
    )
    .bind(scene)
    .fetch_all(conn)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(SoundEffectDraft {
                description: row.try_get("description")?,
                line: u32::try_from(row.try_get::<i32, _>("line_position")?).unwrap_or(0),
                word: row.try_get("word")?,
                duration_ms: u32::try_from(row.try_get::<i32, _>("duration_ms")?).unwrap_or(1),
            })
        })
        .collect()
}

/// Every Sound Effect of `production` in timeline order, placed: it
/// starts as its Line speaks the word it lands on (the first match), or as
/// the Line starts when it names no word or the word is not spoken. A Line
/// past the Scene's last stands for the last.
pub(crate) async fn placed(
    conn: &mut PgConnection,
    production: ProductionId,
) -> Result<Vec<SoundEffect>, sqlx::Error> {
    let scenes = sqlx::query(
        "SELECT id, position, duration_ms FROM scenes WHERE production_id = $1 ORDER BY position",
    )
    .bind(production.get())
    .fetch_all(&mut *conn)
    .await?;
    let lines = sqlx::query(
        "SELECT l.scene_id, l.start_ms, l.words FROM lines l \
         JOIN scenes s ON s.id = l.scene_id WHERE s.production_id = $1 \
         ORDER BY s.position, l.position",
    )
    .bind(production.get())
    .fetch_all(&mut *conn)
    .await?;
    let effects = sqlx::query(
        "SELECT e.scene_id, e.description, e.line_position, e.word, e.duration_ms, e.asset \
         FROM sound_effects e JOIN scenes s ON s.id = e.scene_id \
         WHERE s.production_id = $1 ORDER BY s.position, e.position",
    )
    .bind(production.get())
    .fetch_all(&mut *conn)
    .await?;

    let mut placed = Vec::with_capacity(effects.len());
    // When the Scene starts, while every Scene before it is voiced.
    let mut scene_start = Some(0u64);
    for scene in &scenes {
        let id: i64 = scene.try_get("id")?;
        let position: i32 = scene.try_get("position")?;
        let scene_lines: Vec<_> = lines
            .iter()
            .filter(|line| line.get::<i64, _>("scene_id") == id)
            .collect();
        for effect in effects
            .iter()
            .filter(|effect| effect.get::<i64, _>("scene_id") == id)
        {
            let line_position: i32 = effect.try_get("line_position")?;
            let word: Option<String> = effect.try_get("word")?;
            let line = usize::try_from(line_position)
                .ok()
                .and_then(|n| scene_lines.get(n).or(scene_lines.last()));
            let offset = match line {
                Some(line) => {
                    let start: Option<i32> = line.try_get("start_ms")?;
                    let words: Option<serde_json::Value> = line.try_get("words")?;
                    let lands = word.as_deref().and_then(|word| {
                        let wanted = normalized(word);
                        words
                            .as_ref()
                            .map(word_timings)
                            .unwrap_or_default()
                            .into_iter()
                            .find(|timing| normalized(&timing.word) == wanted)
                            .map(|timing| u64::from(timing.start_ms))
                    });
                    start
                        .and_then(|start| u64::try_from(start).ok())
                        .map(|start| start + lands.unwrap_or(0))
                }
                None => Some(0),
            };
            placed.push(SoundEffect {
                scene: u32::try_from(position).unwrap_or(0) + 1,
                description: effect.try_get("description")?,
                at: scene_start
                    .zip(offset)
                    .map(|(scene, offset)| Duration::from_millis(scene + offset)),
                duration: Duration::from_millis(
                    u64::try_from(effect.try_get::<i32, _>("duration_ms")?).unwrap_or(0),
                ),
                audio: effect.try_get("asset")?,
            });
        }
        let duration: Option<i32> = scene.try_get("duration_ms")?;
        scene_start = scene_start
            .zip(duration.and_then(|ms| u64::try_from(ms).ok()))
            .map(|(start, duration)| start + duration);
    }
    Ok(placed)
}

/// A word as compared with a spoken one: lower case, letters and digits
/// only.
fn normalized(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
