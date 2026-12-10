//! Niches: the Operator's standing content directions (US 9–11, 14, 15, 17)
//! and the Word Budget their Format implies (US 43).

use sqlx::postgres::PgRow;
use sqlx::{Postgres, Row, Transaction};

use crate::niche_music::{MUSIC_COLUMNS, MusicSettings, music_from_row};
use crate::niche_style::{STYLE_COLUMNS, style_from_row};
use crate::review_gates::{REVIEW_GATE_COLUMNS, review_gates_from_row};
use crate::{Error, NicheStyle, ReviewGateSettings, Studio};

/// Identifies a Niche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NicheId(i64);

impl NicheId {
    pub fn get(self) -> i64 {
        self.0
    }
}

impl From<i64> for NicheId {
    fn from(id: i64) -> Self {
        Self(id)
    }
}

/// The language research, Story, voices, and Captions of a Niche use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Language {
    #[default]
    Indonesian,
    English,
}

/// A Format's aspect ratio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AspectRatio {
    /// 9:16, for Shorts, Reels, and TikTok.
    #[default]
    Vertical,
    /// 16:9, for YouTube.
    Horizontal,
}

/// Only 9:16 and 16:9 are Formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the aspect ratio must be 9:16 or 16:9")]
pub struct UnsupportedAspectRatio;

impl std::fmt::Display for AspectRatio {
    /// `9:16` or `16:9`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(aspect_ratio_code(*self))
    }
}

impl std::str::FromStr for AspectRatio {
    type Err = UnsupportedAspectRatio;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        aspect_ratio_from_code(text).ok_or(UnsupportedAspectRatio)
    }
}

impl AspectRatio {
    /// Width and height of a Final Video in this aspect ratio (1080p).
    pub fn frame_size(self) -> (u32, u32) {
        match self {
            AspectRatio::Vertical => (1080, 1920),
            AspectRatio::Horizontal => (1920, 1080),
        }
    }

    /// As [`frame_size`](Self::frame_size), but `short_side` px on the short
    /// side (720 for a lighter render), the long side rounded to an even
    /// number.
    pub fn frame_size_at(self, short_side: u32) -> (u32, u32) {
        let long = (short_side * 16 / 9) & !1;
        match self {
            AspectRatio::Vertical => (short_side, long),
            AspectRatio::Horizontal => (long, short_side),
        }
    }
}

impl Language {
    /// ISO 639-1 code: `id` or `en`.
    pub fn code(self) -> &'static str {
        language_code(self)
    }

    /// The language with ISO 639-1 code `code`, if Niches support it.
    pub fn from_code(code: &str) -> Option<Self> {
        language_from_code(code)
    }

    /// Typical narration speed, which sizes the Word Budget: about 2.5
    /// words per second for Indonesian, 2.6 for English.
    pub fn words_per_minute(self) -> u32 {
        match self {
            Language::Indonesian => 150,
            Language::English => 156,
        }
    }
}

/// The aspect ratio and target duration of a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    pub aspect_ratio: AspectRatio,
    pub duration_seconds: u32,
}

impl Format {
    /// The Word Budget: how many words a Story may have so that, voiced, it
    /// lands near the target duration. Rounded to the nearest word.
    pub fn word_budget(self, language: Language) -> u32 {
        let words_per_minute = language.words_per_minute();
        (self.duration_seconds * words_per_minute + 30) / 60
    }
}

impl Default for Format {
    fn default() -> Self {
        Self {
            aspect_ratio: AspectRatio::default(),
            duration_seconds: 60,
        }
    }
}

/// One beat of a Story Template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryBeat {
    pub name: String,
    /// What the beat should do, as guidance for the writer.
    pub description: String,
    /// The writer may leave an optional beat out.
    pub optional: bool,
}

/// An amount in US dollars, kept in whole cents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Usd {
    cents: i64,
}

impl Usd {
    pub const fn from_cents(cents: i64) -> Self {
        Self { cents }
    }

    pub const fn cents(self) -> i64 {
        self.cents
    }

    /// The amount without the dollar sign, e.g. `3.00`, as an input shows it.
    pub fn amount(self) -> String {
        let sign = if self.cents < 0 { "-" } else { "" };
        let cents = self.cents.unsigned_abs();
        format!("{sign}{}.{:02}", cents / 100, cents % 100)
    }
}

impl From<Usd> for crate::Cost {
    fn from(usd: Usd) -> Self {
        Self::from_cents(usd.cents)
    }
}

impl std::fmt::Display for Usd {
    /// `$3.00`
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "${}", self.amount())
    }
}

/// The text was not an amount of dollars with at most two decimals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not a dollar amount")]
pub struct ParseUsdError;

impl std::str::FromStr for Usd {
    type Err = ParseUsdError;

    /// Accepts `3`, `3.5`, `3.50`, `$3.50`, and the Indonesian `3,50`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        let text = text.strip_prefix('$').unwrap_or(text).trim();
        let (whole, fraction) = text.split_once(['.', ',']).unwrap_or((text, ""));
        let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
        if whole.is_empty() || !digits(whole) || !digits(fraction) || fraction.len() > 2 {
            return Err(ParseUsdError);
        }
        let whole: i64 = whole.parse().map_err(|_| ParseUsdError)?;
        let fraction: i64 = format!("{fraction:0<2}")
            .parse()
            .map_err(|_| ParseUsdError)?;
        whole
            .checked_mul(100)
            .and_then(|cents| cents.checked_add(fraction))
            .map(Self::from_cents)
            .ok_or(ParseUsdError)
    }
}

/// Everything the Operator sets on a Niche in the editor's *Umum* tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NicheSettings {
    pub name: String,
    /// Free text that keeps every Idea and Story on theme.
    pub content_direction: String,
    pub language: Language,
    /// The default Format; a Production may override it.
    pub format: Format,
    /// The Story Template's beats, in order.
    pub story_template: Vec<StoryBeat>,
    /// Topics this Niche never produces, on top of the fixed Content Rules.
    pub avoid_list: Vec<String>,
    /// The most one Production of this Niche may spend.
    pub video_budget: Usd,
}

impl Default for NicheSettings {
    /// A new Niche: Bahasa Indonesia, 9:16 at 60 s, the default Story
    /// Template, and a $3.00 Video Budget. Name and direction are empty.
    fn default() -> Self {
        Self {
            name: String::new(),
            content_direction: String::new(),
            language: Language::default(),
            format: Format::default(),
            story_template: default_story_template(),
            avoid_list: Vec::new(),
            video_budget: Usd::from_cents(300),
        }
    }
}

/// Hook, build, payoff, then an optional call to action.
pub fn default_story_template() -> Vec<StoryBeat> {
    let beat = |name: &str, description: &str, optional| StoryBeat {
        name: name.to_owned(),
        description: description.to_owned(),
        optional,
    };
    vec![
        beat("Hook", "3 dtk pertama — pertanyaan atau kejutan", false),
        beat("Build", "Bangun ketegangan, 2–4 Scene", false),
        beat("Payoff", "Twist / jawaban", false),
        beat("CTA", "Ajakan di akhir, mis. “Follow untuk part 2”", true),
    ]
}

/// A saved Niche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Niche {
    pub id: NicheId,
    /// The *Umum* tab.
    pub settings: NicheSettings,
    /// The *Gaya & Suara* tab.
    pub style: NicheStyle,
    /// The *Review Gate* tab: Autopilot per gate, Idea Backlog expiry, and
    /// the Novelty threshold.
    pub review_gates: ReviewGateSettings,
    /// The *Musik & SFX* tab's Background Music settings.
    pub music: MusicSettings,
    /// The *Musik & SFX* tab's switch: whether Stories mark Sound Effects
    /// and Productions make them.
    pub sound_effects: bool,
}

/// The Novelty threshold of a new Niche.
pub const DEFAULT_NOVELTY_THRESHOLD: u8 = 40;
/// The highest Novelty threshold (and score).
pub const MAX_NOVELTY: u8 = 100;

/// Shortest target duration of a Format.
pub const MIN_DURATION_SECONDS: u32 = 15;
/// Longest target duration of a Format (3 minutes).
pub const MAX_DURATION_SECONDS: u32 = 180;

/// Something wrong with the settings of a Niche, in the order the editor
/// shows the fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NicheProblem {
    NameMissing,
    ContentDirectionMissing,
    DurationOutOfRange {
        min_seconds: u32,
        max_seconds: u32,
    },
    StoryTemplateEmpty,
    /// The beat at `index` (from 0) has no name.
    StoryBeatNameMissing {
        index: usize,
    },
    VideoBudgetNotPositive,
    /// A Novelty threshold above [`MAX_NOVELTY`].
    NoveltyThresholdOutOfRange,
    /// An Idea Backlog expiry outside `min_days..=max_days`.
    IdeaBacklogDaysOutOfRange {
        min_days: u16,
        max_days: u16,
    },
    /// A music ducking level outside `min_db..=max_db`.
    DuckingOutOfRange {
        min_db: u8,
        max_db: u8,
    },
    /// Music from the library only, but the Niche has no music library.
    MusicLibraryMissing,
}

/// Why a Niche was not saved.
#[derive(Debug, thiserror::Error)]
pub enum SaveNicheError {
    #[error("the Niche does not exist")]
    NotFound,
    #[error("the Niche settings are invalid: {0:?}")]
    Invalid(Vec<NicheProblem>),
    #[error(transparent)]
    Studio(#[from] Error),
}

impl NicheSettings {
    /// Trims text, tidies the avoid-list, and checks every rule.
    fn validated(mut self) -> Result<Self, SaveNicheError> {
        self.name = self.name.trim().to_owned();
        self.content_direction = self.content_direction.trim().to_owned();
        for beat in &mut self.story_template {
            beat.name = beat.name.trim().to_owned();
            beat.description = beat.description.trim().to_owned();
        }
        let mut avoid_list: Vec<String> = Vec::new();
        for topic in self.avoid_list.iter().map(|t| t.trim()) {
            let seen = avoid_list
                .iter()
                .any(|t| t.to_lowercase() == topic.to_lowercase());
            if !topic.is_empty() && !seen {
                avoid_list.push(topic.to_owned());
            }
        }
        self.avoid_list = avoid_list;

        let mut problems = Vec::new();
        if self.name.is_empty() {
            problems.push(NicheProblem::NameMissing);
        }
        if self.content_direction.is_empty() {
            problems.push(NicheProblem::ContentDirectionMissing);
        }
        if !(MIN_DURATION_SECONDS..=MAX_DURATION_SECONDS).contains(&self.format.duration_seconds) {
            problems.push(NicheProblem::DurationOutOfRange {
                min_seconds: MIN_DURATION_SECONDS,
                max_seconds: MAX_DURATION_SECONDS,
            });
        }
        if self.story_template.is_empty() {
            problems.push(NicheProblem::StoryTemplateEmpty);
        }
        for (index, beat) in self.story_template.iter().enumerate() {
            if beat.name.is_empty() {
                problems.push(NicheProblem::StoryBeatNameMissing { index });
            }
        }
        if self.video_budget.cents() <= 0 {
            problems.push(NicheProblem::VideoBudgetNotPositive);
        }
        if problems.is_empty() {
            Ok(self)
        } else {
            Err(SaveNicheError::Invalid(problems))
        }
    }
}

impl From<sqlx::Error> for SaveNicheError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

const NICHE_COLUMNS: &str = "id, name, content_direction, language, aspect_ratio, \
     duration_seconds, avoid_list, video_budget_cents, sound_effects";

fn niche_columns() -> String {
    format!("{NICHE_COLUMNS}, {STYLE_COLUMNS}, {REVIEW_GATE_COLUMNS}, {MUSIC_COLUMNS}")
}

impl Studio {
    /// Creates a Niche.
    pub async fn create_niche(&self, settings: NicheSettings) -> Result<NicheId, SaveNicheError> {
        let settings = settings.validated()?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO niches (name, content_direction, language, aspect_ratio, \
             duration_seconds, avoid_list, video_budget_cents, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8) RETURNING id",
        )
        .bind(&settings.name)
        .bind(&settings.content_direction)
        .bind(language_code(settings.language))
        .bind(aspect_ratio_code(settings.format.aspect_ratio))
        .bind(duration_column(settings.format))
        .bind(&settings.avoid_list)
        .bind(settings.video_budget.cents())
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        insert_beats(&mut tx, id, &settings.story_template).await?;
        tx.commit().await?;
        tracing::info!(niche = id, "Niche created");
        Ok(NicheId(id))
    }

    /// Replaces every setting of the Niche `id`.
    pub async fn edit_niche(
        &self,
        id: NicheId,
        settings: NicheSettings,
    ) -> Result<(), SaveNicheError> {
        let settings = settings.validated()?;
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE niches SET name = $2, content_direction = $3, language = $4, \
             aspect_ratio = $5, duration_seconds = $6, avoid_list = $7, \
             video_budget_cents = $8, updated_at = $9 WHERE id = $1",
        )
        .bind(id.0)
        .bind(&settings.name)
        .bind(&settings.content_direction)
        .bind(language_code(settings.language))
        .bind(aspect_ratio_code(settings.format.aspect_ratio))
        .bind(duration_column(settings.format))
        .bind(&settings.avoid_list)
        .bind(settings.video_budget.cents())
        .bind(now)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if updated == 0 {
            return Err(SaveNicheError::NotFound);
        }
        sqlx::query("DELETE FROM niche_story_beats WHERE niche_id = $1")
            .bind(id.0)
            .execute(&mut *tx)
            .await?;
        insert_beats(&mut tx, id.0, &settings.story_template).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Sets the Novelty threshold (0–100) of the Niche `id`: researched
    /// Ideas scoring lower on Novelty are discarded.
    pub async fn set_novelty_threshold(
        &self,
        id: NicheId,
        threshold: u8,
    ) -> Result<(), SaveNicheError> {
        if threshold > MAX_NOVELTY {
            return Err(SaveNicheError::Invalid(vec![
                NicheProblem::NoveltyThresholdOutOfRange,
            ]));
        }
        let updated =
            sqlx::query("UPDATE niches SET novelty_threshold = $2, updated_at = $3 WHERE id = $1")
                .bind(id.0)
                .bind(i16::from(threshold))
                .bind(self.clock.now())
                .execute(&self.pool)
                .await?;
        if updated.rows_affected() == 0 {
            return Err(SaveNicheError::NotFound);
        }
        Ok(())
    }

    /// The Niche `id`, if it exists.
    pub async fn niche(&self, id: NicheId) -> Result<Option<Niche>, Error> {
        let row = sqlx::query(&format!(
            "SELECT {} FROM niches WHERE id = $1",
            niche_columns()
        ))
        .bind(id.0)
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let story_template = sqlx::query(
            "SELECT name, description, optional FROM niche_story_beats \
             WHERE niche_id = $1 ORDER BY position",
        )
        .bind(id.0)
        .fetch_all(&self.pool)
        .await?
        .iter()
        .map(beat_from_row)
        .collect::<Result<_, sqlx::Error>>()?;
        niche_from_row(&row, story_template).map(Some)
    }

    /// Every Niche, oldest first.
    pub async fn niches(&self) -> Result<Vec<Niche>, Error> {
        let rows = sqlx::query(&format!(
            "SELECT {} FROM niches ORDER BY id",
            niche_columns()
        ))
        .fetch_all(&self.pool)
        .await?;
        let beats = sqlx::query(
            "SELECT niche_id, name, description, optional FROM niche_story_beats \
             ORDER BY niche_id, position",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let id: i64 = row.try_get("id")?;
                let story_template = beats
                    .iter()
                    .filter(|beat| beat.get::<i64, _>("niche_id") == id)
                    .map(beat_from_row)
                    .collect::<Result<_, sqlx::Error>>()?;
                niche_from_row(&row, story_template)
            })
            .collect()
    }
}

fn duration_column(format: Format) -> i32 {
    i32::try_from(format.duration_seconds).unwrap_or(i32::MAX)
}

async fn insert_beats(
    tx: &mut Transaction<'_, Postgres>,
    niche_id: i64,
    beats: &[StoryBeat],
) -> Result<(), sqlx::Error> {
    for (position, beat) in beats.iter().enumerate() {
        sqlx::query(
            "INSERT INTO niche_story_beats (niche_id, position, name, description, optional) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(niche_id)
        .bind(i32::try_from(position).unwrap_or(i32::MAX))
        .bind(&beat.name)
        .bind(&beat.description)
        .bind(beat.optional)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

fn beat_from_row(row: &PgRow) -> Result<StoryBeat, sqlx::Error> {
    Ok(StoryBeat {
        name: row.try_get("name")?,
        description: row.try_get("description")?,
        optional: row.try_get("optional")?,
    })
}

fn niche_from_row(row: &PgRow, story_template: Vec<StoryBeat>) -> Result<Niche, Error> {
    let language: String = row.try_get("language")?;
    let aspect_ratio: String = row.try_get("aspect_ratio")?;
    let duration_seconds: i32 = row.try_get("duration_seconds")?;
    Ok(Niche {
        id: NicheId(row.try_get("id")?),
        settings: NicheSettings {
            name: row.try_get("name")?,
            content_direction: row.try_get("content_direction")?,
            language: language_from_code(&language)
                .ok_or_else(|| Error::Internal(format!("unknown language {language:?}")))?,
            format: Format {
                aspect_ratio: aspect_ratio_from_code(&aspect_ratio).ok_or_else(|| {
                    Error::Internal(format!("unknown aspect ratio {aspect_ratio:?}"))
                })?,
                duration_seconds: u32::try_from(duration_seconds)
                    .map_err(|_| Error::Internal(format!("bad duration {duration_seconds}")))?,
            },
            story_template,
            avoid_list: row.try_get("avoid_list")?,
            video_budget: Usd::from_cents(row.try_get("video_budget_cents")?),
        },
        style: style_from_row(row)?,
        review_gates: review_gates_from_row(row)?,
        music: music_from_row(row)?,
        sound_effects: row.try_get("sound_effects")?,
    })
}

fn language_code(language: Language) -> &'static str {
    match language {
        Language::Indonesian => "id",
        Language::English => "en",
    }
}

fn language_from_code(code: &str) -> Option<Language> {
    match code {
        "id" => Some(Language::Indonesian),
        "en" => Some(Language::English),
        _ => None,
    }
}

fn aspect_ratio_code(aspect_ratio: AspectRatio) -> &'static str {
    match aspect_ratio {
        AspectRatio::Vertical => "9:16",
        AspectRatio::Horizontal => "16:9",
    }
}

fn aspect_ratio_from_code(code: &str) -> Option<AspectRatio> {
    match code {
        "9:16" => Some(AspectRatio::Vertical),
        "16:9" => Some(AspectRatio::Horizontal),
        _ => None,
    }
}
