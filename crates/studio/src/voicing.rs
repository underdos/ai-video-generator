//! Voicing as the Operator follows it (US 51, 54, 55): how many Lines are
//! voiced, each Scene's audio-driven duration, every Line's word
//! timestamps, and how often the Story was fitted to its duration.

use std::path::PathBuf;

use sqlx::Row;

use crate::{Error, ProductionId, Studio};

pub use providers::speech::WordTiming;

/// The voicing of a Production's Story.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voicing {
    /// The Format's duration, in milliseconds.
    pub target_ms: u32,
    /// The voiced total (every Scene's duration), once every Line is
    /// voiced.
    pub duration_ms: Option<u32>,
    /// How many Lines the Story has.
    pub lines: u32,
    /// How many of them are voiced.
    pub voiced_lines: u32,
    /// How many times the Story was trimmed or extended to fit its
    /// duration.
    pub fits: u32,
    /// The Scenes, in order.
    pub scenes: Vec<VoicedScene>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoicedScene {
    /// Set from the Scene's voiced Lines (ADR-0004).
    pub duration_ms: Option<u32>,
    pub lines: Vec<VoicedLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoicedLine {
    /// `None` for the Narrator, else the Character's name.
    pub character: Option<String>,
    pub text: String,
    /// When the Line starts within its Scene.
    pub start_ms: Option<u32>,
    /// Length of its voice.
    pub duration_ms: Option<u32>,
    /// When each word is spoken, relative to the Line's start.
    pub words: Vec<WordTiming>,
    /// The voice file.
    pub audio: Option<PathBuf>,
}

fn millis(value: Option<i32>) -> Option<u32> {
    value.and_then(|value| u32::try_from(value).ok())
}

impl Studio {
    /// The voicing of the Production `id`; `None` until it has a Story.
    pub async fn production_voicing(&self, id: ProductionId) -> Result<Option<Voicing>, Error> {
        let story = sqlx::query(
            "SELECT st.fits, p.duration_seconds FROM stories st \
             JOIN productions p ON p.id = st.production_id WHERE st.production_id = $1",
        )
        .bind(id.get())
        .fetch_optional(&self.pool)
        .await?;
        let Some(story) = story else {
            return Ok(None);
        };
        let rows = sqlx::query(
            "SELECT s.id AS scene_id, s.duration_ms AS scene_ms, l.character, l.text, \
             l.start_ms, l.duration_ms, l.words, l.voice_asset \
             FROM scenes s JOIN lines l ON l.scene_id = s.id \
             WHERE s.production_id = $1 ORDER BY s.position, l.position",
        )
        .bind(id.get())
        .fetch_all(&self.pool)
        .await?;

        let mut scenes: Vec<(i64, VoicedScene)> = Vec::new();
        for row in &rows {
            let scene_id: i64 = row.try_get("scene_id")?;
            if scenes.last().is_none_or(|(id, _)| *id != scene_id) {
                scenes.push((
                    scene_id,
                    VoicedScene {
                        duration_ms: millis(row.try_get("scene_ms")?),
                        lines: Vec::new(),
                    },
                ));
            }
            let words: Option<serde_json::Value> = row.try_get("words")?;
            let voice: Option<String> = row.try_get("voice_asset")?;
            let line = VoicedLine {
                character: row.try_get("character")?,
                text: row.try_get("text")?,
                start_ms: millis(row.try_get("start_ms")?),
                duration_ms: millis(row.try_get("duration_ms")?),
                words: words.as_ref().map(word_timings).unwrap_or_default(),
                audio: voice.map(|key| self.assets.path(id, &key)),
            };
            if let Some((_, scene)) = scenes.last_mut() {
                scene.lines.push(line);
            }
        }
        let scenes: Vec<VoicedScene> = scenes.into_iter().map(|(_, scene)| scene).collect();
        let lines = scenes.iter().map(|scene| scene.lines.len()).sum::<usize>();
        let voiced = scenes
            .iter()
            .flat_map(|scene| &scene.lines)
            .filter(|line| line.audio.is_some())
            .count();
        let duration_ms = if voiced == lines && lines > 0 {
            scenes
                .iter()
                .map(|scene| scene.duration_ms)
                .sum::<Option<u32>>()
        } else {
            None
        };
        let duration_seconds: i32 = story.try_get("duration_seconds")?;
        let fits: i32 = story.try_get("fits")?;
        Ok(Some(Voicing {
            target_ms: u32::try_from(duration_seconds).unwrap_or_default() * 1000,
            duration_ms,
            lines: u32::try_from(lines).unwrap_or(u32::MAX),
            voiced_lines: u32::try_from(voiced).unwrap_or(u32::MAX),
            fits: u32::try_from(fits).unwrap_or_default(),
            scenes,
        }))
    }
}

/// The stored `[{"word", "start_ms", "end_ms"}]`.
pub(crate) fn word_timings(words: &serde_json::Value) -> Vec<WordTiming> {
    let number = |word: &serde_json::Value, field: &str| {
        word.get(field)
            .and_then(serde_json::Value::as_u64)
            .and_then(|ms| u32::try_from(ms).ok())
            .unwrap_or_default()
    };
    words
        .as_array()
        .into_iter()
        .flatten()
        .map(|word| WordTiming {
            word: word
                .get("word")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            start_ms: number(word, "start_ms"),
            end_ms: number(word, "end_ms"),
        })
        .collect()
}

/// `words` as stored: `[{"word", "start_ms", "end_ms"}]`.
pub(crate) fn words_json(words: &[WordTiming]) -> serde_json::Value {
    serde_json::Value::Array(
        words
            .iter()
            .map(|word| {
                serde_json::json!({
                    "word": word.word,
                    "start_ms": word.start_ms,
                    "end_ms": word.end_ms,
                })
            })
            .collect(),
    )
}
