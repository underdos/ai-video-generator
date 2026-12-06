//! The Recording Gate (spec #41, US 15–18, 20, 24–26): where the Operator
//! records the Recorded Lines, the Lines spoken in their own voice
//! (`operator`), right after the Story Gate.
//!
//! The gate lists every Line with its speaker, whether it is recorded or
//! voiced by TTS, and each take; it shows the total spoken duration against
//! the Format's target (the ±10% band is shown, never enforced: Recorded
//! Lines are exempt from the automatic duration fit, ADR-0004). A take
//! uploaded for a Line becomes that Line's voice (the last take wins), and
//! "Lanjut" passes the gate once every Recorded Line has one. Autopilot
//! never passes it.
//!
//! Each take is cleaned up with `ffmpeg` and aligned to its Line's text
//! (spec #41, US 21–23), so it mixes and captions like a TTS Line; a take
//! that couldn't be aligned gets its words spread by length and is marked
//! "timing perkiraan".

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use compositor::{CompositorError, TAKE_EXTENSION};
use providers::alignment::{self, Aligned, AlignmentRequest};
use providers::speech::WordTiming;
use providers::voices::{VoiceId, VoiceProvider};
use providers::{Billed, Capability, Media, Provider};
use sqlx::{PgConnection, Row};

use crate::pipeline::{self, Gate, ProductionRecord, Step};
use crate::{AssetKind, Error, LineId, Niche, ProductionId, ProductionStatus, Studio, cast};

/// The largest take the Operator may upload.
pub const MAX_TAKE_BYTES: usize = 20 * 1024 * 1024;

/// Silence after each Line before the next one starts (as voicing places
/// them).
const LINE_GAP_MS: u64 = 150;

/// What the Operator sees at the Recording Gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingGate {
    pub production: ProductionId,
    /// Whether the Production waits at the Recording Gate now.
    pub at_gate: bool,
    /// The Story's title.
    pub title: String,
    /// The Narrator's voice, by name; `None` for the provider's default.
    pub narrator: Option<String>,
    /// The Format's duration.
    pub target_ms: u64,
    /// How long the Story runs spoken: takes and voiced Lines as they
    /// are, the other Lines estimated from their words.
    pub total_ms: u64,
    /// Every Line of the Story, in script order.
    pub lines: Vec<RecordingLine>,
}

impl RecordingGate {
    /// The Recorded Lines still without a take.
    pub fn missing_takes(&self) -> usize {
        self.lines
            .iter()
            .filter(|line| line.recorded && line.take.is_none())
            .count()
    }

    /// The Recorded Lines.
    pub fn recorded_lines(&self) -> usize {
        self.lines.iter().filter(|line| line.recorded).count()
    }

    /// Whether the total is within ±10% of the target.
    pub fn within_tolerance(&self) -> bool {
        self.total_ms.abs_diff(self.target_ms) * 10 <= self.target_ms
    }
}

/// One Line at the Recording Gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingLine {
    pub id: LineId,
    /// Its number in the script, from 1.
    pub number: u32,
    /// The number of its Scene, from 1.
    pub scene: u32,
    pub scene_title: String,
    /// What the Scene shows.
    pub visual_description: String,
    /// `None` = the Narrator.
    pub character: Option<String>,
    pub text: String,
    /// How to say it, from the Story writer.
    pub delivery: Option<String>,
    /// Spoken in the Operator's own voice (a Recorded Line); otherwise
    /// voiced by TTS after the gate.
    pub recorded: bool,
    /// The TTS voice (`elevenlabs:<id>`, `azure:<name>`; empty = the
    /// provider's default) and its name; `None` for a Recorded Line.
    pub voice: Option<(String, String)>,
    /// How long the Line should take, from its words at the language's
    /// narration speed.
    pub target_ms: u64,
    /// The Recorded Line's current take.
    pub take: Option<Take>,
}

/// The take that is a Recorded Line's voice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Take {
    /// The Line's Working File (`line-<id>/voice.<ext>`).
    pub key: String,
    pub duration_ms: u64,
    /// How many takes were recorded for the Line; the last one counts.
    pub takes: u32,
    /// When each word is spoken.
    pub words: Vec<WordTiming>,
    /// The words were spread over the take by their length because it
    /// couldn't be aligned ("timing perkiraan").
    pub timing_estimated: bool,
}

/// Why a Recording Gate command was refused.
#[derive(Debug, thiserror::Error)]
pub enum RecordingGateError {
    #[error("production not found")]
    ProductionNotFound,
    #[error("the Production is not waiting at the Recording Gate")]
    NotAtGate,
    #[error("the Line is not part of this Production")]
    LineNotFound,
    /// The Line is voiced by TTS, not recorded.
    #[error("the Line is not a Recorded Line")]
    NotRecorded,
    #[error("the take is larger than 20 MB")]
    TooLarge,
    #[error("the take is not audio in a supported format")]
    UnsupportedAudio,
    /// The take is silent from start to end.
    #[error("the take has no sound")]
    NoSound,
    /// "Lanjut" before every Recorded Line has a take.
    #[error("{missing} Recorded Lines have no take yet")]
    TakesMissing { missing: usize },
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for RecordingGateError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

impl Studio {
    /// The Recording Gate of the Production `id`; `None` without a Story.
    pub async fn recording_gate(&self, id: ProductionId) -> Result<Option<RecordingGate>, Error> {
        let Some(record) = self.production_record(id).await? else {
            return Ok(None);
        };
        let mut conn = self.pool.acquire().await?;
        let rows = sqlx::query(
            "SELECT l.id, s.position AS scene, s.title, s.visual_description, l.character, \
             l.text, l.delivery, l.voice_asset, l.duration_ms, l.words, l.takes, \
             l.timing_estimated \
             FROM lines l JOIN scenes s ON s.id = l.scene_id \
             WHERE s.production_id = $1 ORDER BY s.position, l.position",
        )
        .bind(id.get())
        .fetch_all(&mut *conn)
        .await?;
        let title: Option<String> =
            sqlx::query_scalar("SELECT title FROM stories WHERE production_id = $1")
                .bind(id.get())
                .fetch_optional(&mut *conn)
                .await?;
        let (Some(title), false) = (title, rows.is_empty()) else {
            return Ok(None);
        };
        let cast = cast::cast(&mut conn, id, &record.niche).await?;
        let words_per_minute = u64::from(record.niche.settings.language.words_per_minute());
        let mut lines = Vec::with_capacity(rows.len());
        let mut total_ms = 0;
        for (number, row) in (1..).zip(&rows) {
            let character: Option<String> = row.try_get("character")?;
            let text: String = row.try_get("text")?;
            let voice = cast::voice_for(&cast, character.as_deref());
            let recorded = voice.as_deref().is_some_and(is_operator);
            let duration_ms: Option<i32> = row.try_get("duration_ms")?;
            let duration_ms = duration_ms.and_then(|ms| u64::try_from(ms).ok());
            let voice_asset: Option<String> = row.try_get("voice_asset")?;
            let words = u64::try_from(text.split_whitespace().count()).unwrap_or(0);
            let target_ms = (words * 60_000 / words_per_minute.max(1)).max(500);
            total_ms += duration_ms.unwrap_or(target_ms) + LINE_GAP_MS;
            let take = match (recorded, voice_asset, duration_ms) {
                (true, Some(key), Some(duration_ms)) => Some(Take {
                    key,
                    duration_ms,
                    takes: u32::try_from(row.try_get::<i32, _>("takes")?).unwrap_or(0),
                    words: word_timings(row.try_get("words")?),
                    timing_estimated: row.try_get("timing_estimated")?,
                }),
                _ => None,
            };
            let voice = (!recorded).then(|| {
                let member = cast.iter().find(|member| {
                    member.name.as_deref().map(cast::key)
                        == character
                            .as_deref()
                            .filter(|name| !name.trim().is_empty())
                            .map(cast::key)
                });
                let name = member
                    .and_then(|member| member.voice.as_ref())
                    .map(|voice| voice.name.clone())
                    .unwrap_or_default();
                (voice.clone().unwrap_or_default(), name)
            });
            lines.push(RecordingLine {
                id: LineId::from(row.try_get::<i64, _>("id")?),
                number,
                scene: u32::try_from(row.try_get::<i32, _>("scene")? + 1).unwrap_or(0),
                scene_title: row.try_get("title")?,
                visual_description: row.try_get("visual_description")?,
                character,
                text,
                delivery: row.try_get("delivery")?,
                recorded,
                voice,
                target_ms,
                take,
            });
        }
        Ok(Some(RecordingGate {
            production: id,
            at_gate: record.status == ProductionStatus::Waiting && record.step == Step::Recording,
            title,
            narrator: record.niche.style.narrator_voice.map(|voice| voice.name),
            target_ms: u64::from(record.format.duration_seconds) * 1000,
            total_ms,
            lines,
        }))
    }

    /// Makes `audio` (a recording or an uploaded file) the voice of the
    /// Recorded Line `line`, replacing any earlier take. The take is
    /// cleaned up with `ffmpeg` (silence trimmed, loudness normalised,
    /// MP3 like the TTS Lines) into the Line's Working File and aligned to
    /// the Line's text by the [`Aligner`](providers::alignment::Aligner),
    /// whose cost goes to the ledger. When alignment fails, is unsure, or
    /// the Monthly Spending Limit is reached, its words are spread over it
    /// by their length and the take is marked
    /// [`timing_estimated`](Take::timing_estimated).
    pub async fn record_take(
        &self,
        id: ProductionId,
        line: LineId,
        audio: &[u8],
    ) -> Result<Take, RecordingGateError> {
        if audio.len() > MAX_TAKE_BYTES {
            return Err(RecordingGateError::TooLarge);
        }
        // Checked first, and again when the take is stored: nothing stays
        // locked while ffmpeg and the alignment run.
        let (record, text) = {
            let mut tx = self.pool.begin().await?;
            let record = self.lock_at_recording_gate(&mut tx, id).await?;
            let text = recorded_line_text(&mut tx, &record, line).await?;
            tx.rollback().await?;
            (record, text)
        };
        let extension = audio_extension(audio).ok_or(RecordingGateError::UnsupportedAudio)?;
        let stamp = unique_stamp();
        let upload = format!("line-{}/upload-{stamp}.{extension}", line.get());
        let upload = self
            .assets
            .write(id, &upload, audio)
            .await
            .map_err(file_error)?;
        let cleaned_key = format!("line-{}/take-{stamp}.{TAKE_EXTENSION}", line.get());
        let cleaned = self.assets.path(id, &cleaned_key);
        let result = self.compositor.clean_take(&upload, &cleaned).await;
        let _ = tokio::fs::remove_file(&upload).await;
        let duration_ms = match result {
            Ok(duration) => u32::try_from(duration.as_millis())
                .unwrap_or(u32::MAX)
                .max(1),
            Err(CompositorError::Silent) => return Err(RecordingGateError::NoSound),
            Err(error @ (CompositorError::TimedOut | CompositorError::Spawn { .. })) => {
                return Err(RecordingGateError::Studio(Error::Internal(format!(
                    "take cleanup failed: {error}"
                ))));
            }
            Err(error) => {
                tracing::info!(%error, production = id.get(), "an uploaded take was not audio");
                return Err(RecordingGateError::UnsupportedAudio);
            }
        };
        let alignment = self.align_take(&record, &cleaned, &text, duration_ms).await;
        let stored = self
            .store_take(id, line, &cleaned, duration_ms, &alignment)
            .await;
        if stored.is_err() {
            let _ = tokio::fs::remove_file(&cleaned).await;
        }
        stored
    }

    /// Word timings for the cleaned take at `path`: aligned when the
    /// Aligner is sure, otherwise spread by length.
    async fn align_take(
        &self,
        record: &ProductionRecord,
        path: &Path,
        text: &str,
        duration_ms: u32,
    ) -> TakeAlignment {
        let estimate = |billed: Option<Billed<Aligned>>| TakeAlignment {
            words: alignment::proportional(text, duration_ms),
            estimated: true,
            billed,
        };
        let (providers, _slot) = if record.dry_run {
            (&self.dry_run_providers, None)
        } else {
            let slot = self.provider_slots.take(Provider::ElevenLabs).await;
            let limit_reached = match self.pool.acquire().await {
                Ok(mut conn) => ledger::limit_reached(&mut conn, self.clock.now())
                    .await
                    .unwrap_or(true),
                Err(_) => true,
            };
            if limit_reached {
                tracing::info!(
                    production = record.id.get(),
                    "a take was not aligned: spending limit"
                );
                return estimate(None);
            }
            (&self.providers, slot)
        };
        let bytes = match tokio::fs::read(path).await {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::warn!(%error, "could not read a cleaned take");
                return estimate(None);
            }
        };
        let request = AlignmentRequest {
            audio: Media {
                bytes,
                extension: TAKE_EXTENSION,
            },
            text: text.to_owned(),
            language: record.niche.settings.language.code().to_owned(),
            duration_ms,
        };
        match providers.aligner.align(&request).await {
            Ok(billed)
                if billed.value.confident
                    && billed.value.words.len() == text.split_whitespace().count() =>
            {
                TakeAlignment {
                    words: billed.value.words.clone(),
                    estimated: false,
                    billed: Some(billed),
                }
            }
            Ok(billed) => {
                tracing::info!(
                    production = record.id.get(),
                    "a take's alignment was unsure"
                );
                estimate(Some(billed))
            }
            Err(error) => {
                tracing::warn!(%error, production = record.id.get(), "a take could not be aligned");
                estimate(None)
            }
        }
    }

    /// Stores the cleaned take at `cleaned` as the voice of `line`, with
    /// its word timings and the alignment's charge, in one transaction.
    async fn store_take(
        &self,
        id: ProductionId,
        line: LineId,
        cleaned: &Path,
        duration_ms: u32,
        alignment: &TakeAlignment,
    ) -> Result<Take, RecordingGateError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let checked = match self.lock_at_recording_gate(&mut tx, id).await {
            Ok(record) => recorded_line_text(&mut tx, &record, line)
                .await
                .map(|_| record),
            Err(error) => Err(error),
        };
        let number: Option<i64> = sqlx::query_scalar(
            "SELECT n FROM (SELECT l.id, row_number() OVER (ORDER BY s.position, l.position) AS n \
             FROM lines l JOIN scenes s ON s.id = l.scene_id WHERE s.production_id = $1) t \
             WHERE id = $2",
        )
        .bind(id.get())
        .bind(line.get())
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(billed) = &alignment.billed {
            // Paid for, whatever happens to the take.
            let charge = ledger::Charge {
                production_id: Some(id.get()),
                niche_id: checked.as_ref().ok().map(|record| record.niche.id.get()),
                provider: billed.provider,
                capability: Capability::Alignment,
                step: Step::Recording.slug().to_owned(),
                cost: billed.cost,
                estimate: billed.estimate,
                note: format!("Line {} · penyelarasan take", number.unwrap_or(0)),
            };
            ledger::record(&mut tx, &charge, now).await?;
        }
        if let Err(error) = checked {
            tx.commit().await?;
            return Err(error);
        }
        let row = sqlx::query("SELECT voice_asset, takes FROM lines WHERE id = $1")
            .bind(line.get())
            .fetch_one(&mut *tx)
            .await?;
        let previous: Option<String> = row.try_get("voice_asset")?;
        let takes = u32::try_from(row.try_get::<i32, _>("takes")?).unwrap_or(0) + 1;
        let key = format!("line-{}/voice.{TAKE_EXTENSION}", line.get());
        let path = self.assets.path(id, &key);
        tokio::fs::rename(cleaned, &path)
            .await
            .map_err(file_error)?;
        sqlx::query(
            "UPDATE lines SET voice_asset = $2, duration_ms = $3, words = $4, start_ms = NULL, \
             takes = $5, timing_estimated = $6 WHERE id = $1",
        )
        .bind(line.get())
        .bind(&key)
        .bind(i32::try_from(duration_ms).unwrap_or(i32::MAX))
        .bind(words_json(&alignment.words))
        .bind(i32::try_from(takes).unwrap_or(i32::MAX))
        .bind(alignment.estimated)
        .execute(&mut *tx)
        .await?;
        if let Some(previous) = previous.as_ref().filter(|previous| **previous != key) {
            sqlx::query("DELETE FROM production_assets WHERE production_id = $1 AND key = $2")
                .bind(id.get())
                .bind(previous)
                .execute(&mut *tx)
                .await?;
        }
        record_asset(&mut tx, id, &key, &path, now).await?;
        let seconds = f64::from(duration_ms) / 1000.0;
        let mut message = format!("Take {takes} direkam · {seconds:.1} dtk");
        if alignment.estimated {
            message.push_str(" · timing perkiraan");
        }
        pipeline::log_event(&mut tx, id, Step::Recording, &message, now).await?;
        tx.commit().await?;
        if let Some(previous) = previous.filter(|previous| *previous != key) {
            let _ = tokio::fs::remove_file(self.assets.path(id, &previous)).await;
        }
        Ok(Take {
            key,
            duration_ms: u64::from(duration_ms),
            takes,
            words: alignment.words.clone(),
            timing_estimated: alignment.estimated,
        })
    }

    /// "Lanjut": passes the Recording Gate once every Recorded Line has a
    /// take. The other Lines are voiced next.
    pub async fn finish_recording(&self, id: ProductionId) -> Result<(), RecordingGateError> {
        let mut tx = self.pool.begin().await?;
        let record = self.lock_at_recording_gate(&mut tx, id).await?;
        let recorded = recorded_line_ids(&mut tx, id, &record.niche).await?;
        let with_take: Vec<i64> = sqlx::query_scalar(
            "SELECT l.id FROM lines l JOIN scenes s ON s.id = l.scene_id \
             WHERE s.production_id = $1 AND l.voice_asset IS NOT NULL",
        )
        .bind(id.get())
        .fetch_all(&mut *tx)
        .await?;
        let missing = recorded
            .iter()
            .filter(|line| !with_take.contains(line))
            .count();
        if missing > 0 {
            return Err(RecordingGateError::TakesMissing { missing });
        }
        let now = self.clock.now();
        sqlx::query(
            "UPDATE production_steps SET detail = $2 WHERE production_id = $1 AND step = $3",
        )
        .bind(id.get())
        .bind(format!("{} Line direkam", recorded.len()))
        .bind(Step::Recording.slug())
        .execute(&mut *tx)
        .await?;
        pipeline::pass_gate(
            &mut tx,
            id,
            Gate::Recording,
            "Rekaman selesai · Lanjut",
            now,
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Locks the Production `id`, which must wait at the Recording Gate,
    /// and returns it (its Niche with its own Narrator voice, if it has
    /// one).
    async fn lock_at_recording_gate(
        &self,
        tx: &mut PgConnection,
        id: ProductionId,
    ) -> Result<ProductionRecord, RecordingGateError> {
        let row = sqlx::query("SELECT status, step FROM productions WHERE id = $1 FOR UPDATE")
            .bind(id.get())
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(RecordingGateError::ProductionNotFound)?;
        let status: String = row.try_get("status")?;
        let step: String = row.try_get("step")?;
        if status != ProductionStatus::Waiting.code() || step != Step::Recording.slug() {
            return Err(RecordingGateError::NotAtGate);
        }
        self.production_record(id)
            .await?
            .ok_or(RecordingGateError::ProductionNotFound)
    }
}

/// How a take's words were timed.
struct TakeAlignment {
    words: Vec<WordTiming>,
    /// Spread by length rather than aligned.
    estimated: bool,
    /// The alignment call, when one was paid for.
    billed: Option<Billed<Aligned>>,
}

/// The text of `line`, which must be a Recorded Line of `record`.
async fn recorded_line_text(
    tx: &mut PgConnection,
    record: &ProductionRecord,
    line: LineId,
) -> Result<String, RecordingGateError> {
    let text: String = sqlx::query_scalar(
        "SELECT l.text FROM lines l JOIN scenes s ON s.id = l.scene_id \
         WHERE s.production_id = $1 AND l.id = $2",
    )
    .bind(record.id.get())
    .bind(line.get())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(RecordingGateError::LineNotFound)?;
    if !recorded_line_ids(tx, record.id, &record.niche)
        .await?
        .contains(&line.get())
    {
        return Err(RecordingGateError::NotRecorded);
    }
    Ok(text)
}

/// Tells this process's temporary take files apart.
fn unique_stamp() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    format!("{nanos}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Whether the stored voice id `voice` is the Operator's own.
pub(crate) fn is_operator(voice: &str) -> bool {
    VoiceId::parse(voice).is_some_and(|voice| voice.provider() == VoiceProvider::Operator)
}

/// The Recorded Lines of `production`: the Lines whose speaker speaks in
/// the Operator's own voice.
pub(crate) async fn recorded_line_ids(
    conn: &mut PgConnection,
    production: ProductionId,
    niche: &Niche,
) -> Result<HashSet<i64>, sqlx::Error> {
    let lines = sqlx::query(
        "SELECT l.id, l.character FROM lines l JOIN scenes s ON s.id = l.scene_id \
         WHERE s.production_id = $1",
    )
    .bind(production.get())
    .fetch_all(&mut *conn)
    .await?;
    let cast = cast::cast(conn, production, niche).await?;
    let mut recorded = HashSet::new();
    for line in &lines {
        let speaker: Option<String> = line.try_get("character")?;
        if cast::voice_for(&cast, speaker.as_deref()).is_some_and(|voice| is_operator(&voice)) {
            recorded.insert(line.try_get("id")?);
        }
    }
    Ok(recorded)
}

/// The file extension of the audio in `bytes`, from its first bytes;
/// `None` for anything that is not a supported audio format.
fn audio_extension(bytes: &[u8]) -> Option<&'static str> {
    let starts = |prefix: &[u8]| bytes.starts_with(prefix);
    if starts(b"RIFF") && bytes.get(8..12) == Some(b"WAVE") {
        Some("wav")
    } else if starts(&[0x1A, 0x45, 0xDF, 0xA3]) {
        Some("webm")
    } else if starts(b"OggS") {
        Some("ogg")
    } else if starts(b"fLaC") {
        Some("flac")
    } else if bytes.get(4..8) == Some(b"ftyp") {
        Some("m4a")
    } else if starts(b"ID3")
        || matches!(bytes, [0xFF, second, ..] if second & 0xE0 == 0xE0 && second & 0x06 != 0)
    {
        Some("mp3")
    } else if matches!(bytes, [0xFF, second, ..] if second & 0xF6 == 0xF0) {
        Some("aac")
    } else {
        None
    }
}

fn word_timings(words: Option<serde_json::Value>) -> Vec<WordTiming> {
    words
        .as_ref()
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|word| {
            Some(WordTiming {
                word: word.get("word")?.as_str()?.to_owned(),
                start_ms: u32::try_from(word.get("start_ms")?.as_u64()?).ok()?,
                end_ms: u32::try_from(word.get("end_ms")?.as_u64()?).ok()?,
            })
        })
        .collect()
}

fn words_json(words: &[WordTiming]) -> serde_json::Value {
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

async fn record_asset(
    tx: &mut PgConnection,
    production: ProductionId,
    key: &str,
    path: &Path,
    now: time::OffsetDateTime,
) -> Result<(), RecordingGateError> {
    let bytes = tokio::fs::metadata(path).await.map_err(file_error)?.len();
    sqlx::query(
        "INSERT INTO production_assets (production_id, key, kind, bytes, created_at) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT (production_id, key) \
         DO UPDATE SET kind = EXCLUDED.kind, bytes = EXCLUDED.bytes, \
         created_at = EXCLUDED.created_at",
    )
    .bind(production.get())
    .bind(key)
    .bind(AssetKind::Working.code())
    .bind(i64::try_from(bytes).unwrap_or(i64::MAX))
    .bind(now)
    .execute(tx)
    .await?;
    Ok(())
}

fn file_error(error: std::io::Error) -> RecordingGateError {
    RecordingGateError::Studio(Error::Internal(format!("take file error: {error}")))
}
