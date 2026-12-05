//! Reopening a finished Production from the browser (S5-02): the server
//! functions that load what can change, estimate a set of changes, and
//! reopen, and the plain data they exchange. Studio decides; this module
//! only translates.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

/// The reopen page of the Production `id`.
pub fn reopen_path(id: i64) -> String {
    format!("/produksi/{id}/buka-ulang")
}

/// *Produksi Baru* with the Niche `niche` and the Idea `idea` filled in.
pub fn new_production_from_idea(niche: i64, idea: &str) -> String {
    let mut encoded = String::with_capacity(idea.len());
    for byte in idea.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("/produksi/baru?niche={niche}&ide={encoded}")
}

/// The reopen screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReopenView {
    pub id: i64,
    pub niche: i64,
    pub idea: String,
    /// The Working Files are gone (or past the retention).
    pub expired: bool,
    /// `14 Des`
    pub until: String,
    pub retention_days: i64,
    pub working_files: u32,
    pub video_url: String,
    pub poster: Option<String>,
    pub vertical: bool,
    pub music: MusicOptionView,
    pub scenes: Vec<SceneOptionView>,
    pub lines: Vec<LineOptionView>,
    /// What voicing 1,000 characters costs, in micro-dollars.
    pub voice_price_per_1000_micros: i64,
    /// The Captions style in force (slug); `None` when the Niche has no
    /// Captions.
    pub captions: Option<String>,
    /// `(slug, name)` of every Captions style.
    pub caption_styles: Vec<(String, String)>,
}

/// *Ganti Background Music*.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MusicOptionView {
    /// `Generate baru · mood: sunyi, menegangkan`
    pub label: String,
    /// `+$0.10` or `gratis`
    pub cost: String,
    pub micros: i64,
    /// The current music, to listen to.
    pub url: Option<String>,
}

/// One Scene for *Ulangi visual Scene*.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneOptionView {
    pub id: i64,
    pub number: u32,
    /// `Scene 3 · Rumah di ujung gang · Motion Clip`
    pub label: String,
    pub micros: i64,
}

/// One Line for *Edit satu Line*.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineOptionView {
    pub id: i64,
    /// `Scene 2 · Narator`
    pub label: String,
    pub text: String,
    /// `4.1s`
    pub duration: String,
}

/// The changes the Operator ticked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReopenForm {
    pub music: bool,
    pub scene: Option<i64>,
    pub feedback: String,
    pub line: Option<i64>,
    pub text: String,
    /// A Captions style slug.
    pub caption_style: Option<String>,
}

/// What the ticked changes cost and reuse, or why they cannot be made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReopenEstimateView {
    Estimate {
        /// `$0.18`
        cost: String,
        reused: u32,
        working_files: u32,
    },
    Refused(String),
}

/// How reopening ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReopenOutcome {
    Reopened,
    Refused(String),
}

/// `+$0.10`, or `gratis` for nothing.
pub fn cost_delta(micros: i64) -> String {
    if micros <= 0 {
        return "gratis".into();
    }
    let cents = (micros + 5_000) / 10_000;
    format!("+${}.{:02}", cents / 100, cents % 100)
}

/// What voicing `text` costs at `price_per_1000` micro-dollars.
pub fn voice_micros(price_per_1000: i64, text: &str) -> i64 {
    let characters = i64::try_from(text.trim().chars().count()).unwrap_or(i64::MAX);
    price_per_1000.saturating_mul(characters) / 1000
}

/// `POST /api/reopen/load`. `None` when the Production `id` does not exist
/// or is not finished.
#[server(endpoint = "reopen/load")]
pub async fn load_reopen(id: i64) -> Result<Option<ReopenView>, ServerFnError> {
    let studio = studio()?;
    let Some(production) = studio.production(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let Some(options) = studio.reopen_options(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let thumbnail = studio
        .final_video(id.into())
        .await
        .map_err(internal)?
        .map(|delivered| delivered.publish_kit.thumbnail().file.key.clone());
    Ok(Some(convert::view(production, options, thumbnail)))
}

/// `POST /api/reopen/estimate`: what reopening with `form` would cost.
#[server(endpoint = "reopen/estimate", input = Json)]
pub async fn estimate_reopen(
    id: i64,
    form: ReopenForm,
) -> Result<ReopenEstimateView, ServerFnError> {
    let changes = convert::changes(&form);
    match studio()?.estimate_reopen(id.into(), &changes).await {
        Ok(estimate) => Ok(ReopenEstimateView::Estimate {
            cost: estimate.cost.to_string(),
            reused: estimate.reused,
            working_files: estimate.working_files,
        }),
        Err(studio::ReopenError::Studio(error)) => Err(internal(error)),
        Err(refusal) => Ok(ReopenEstimateView::Refused(convert::refusal(&refusal))),
    }
}

/// `POST /api/reopen`: reopens the Production `id` with `form`.
#[server(endpoint = "reopen", input = Json)]
pub async fn reopen_production(id: i64, form: ReopenForm) -> Result<ReopenOutcome, ServerFnError> {
    let changes = convert::changes(&form);
    match studio()?.reopen_production(id.into(), changes).await {
        Ok(_) => Ok(ReopenOutcome::Reopened),
        Err(studio::ReopenError::Studio(error)) => Err(internal(error)),
        Err(refusal) => Ok(ReopenOutcome::Refused(convert::refusal(&refusal))),
    }
}

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "reopen request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}

/// Between Studio's reopen and the browser's.
#[cfg(feature = "ssr")]
mod convert {
    use studio::{
        CaptionStyle, LineChange, MusicMode, Production, ReopenChanges, ReopenError, ReopenOptions,
        SceneChange, VisualKind,
    };

    use super::cost_delta;
    use super::{LineOptionView, MusicOptionView, ReopenForm, ReopenView, SceneOptionView};
    use crate::productions::media_url;

    pub const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];

    pub fn view(
        production: Production,
        options: ReopenOptions,
        thumbnail: Option<String>,
    ) -> ReopenView {
        let id = production.id.get();
        let until = options.working_files_until;
        let music = &options.music;
        let source = match music.source {
            MusicMode::Library => "Dari library",
            MusicMode::Generated | MusicMode::GeneratedOrLibrary => "Generate baru",
        };
        ReopenView {
            id,
            niche: production.niche.get(),
            idea: production.idea.clone(),
            expired: options.expired,
            until: format!(
                "{} {}",
                until.day(),
                MONTHS[usize::from(u8::from(until.month())) - 1]
            ),
            retention_days: options.retention.whole_days(),
            working_files: options.working_files,
            video_url: media_url(id, "final.mp4"),
            poster: thumbnail.map(|key| media_url(id, &key)),
            vertical: production.format.aspect_ratio.to_string() != "16:9",
            music: MusicOptionView {
                label: format!("{source} · mood: {}", music.mood),
                cost: cost_delta(music.cost.micros()),
                micros: music.cost.micros(),
                url: music.file.as_ref().map(|key| media_url(id, key)),
            },
            scenes: options
                .scenes
                .iter()
                .map(|scene| SceneOptionView {
                    id: scene.id.get(),
                    number: scene.number,
                    label: format!(
                        "Scene {} · {} · {}",
                        scene.number,
                        scene.title,
                        match scene.visual_kind {
                            VisualKind::MotionClip => "Motion Clip",
                            VisualKind::AnimatedStill => "Animated Still",
                        }
                    ),
                    micros: scene.cost.micros(),
                })
                .collect(),
            lines: options
                .lines
                .iter()
                .map(|line| LineOptionView {
                    id: line.id.get(),
                    label: format!(
                        "Scene {} · {}",
                        line.scene,
                        line.character.as_deref().unwrap_or("Narator")
                    ),
                    text: line.text.clone(),
                    duration: format!("{:.1}s", line.duration.as_secs_f64()),
                })
                .collect(),
            voice_price_per_1000_micros: options.voice_price_per_1000_characters.micros(),
            captions: options.captions.map(|style| style.slug().to_owned()),
            caption_styles: CaptionStyle::ALL
                .iter()
                .map(|style| (style.slug().to_owned(), style.name().to_owned()))
                .collect(),
        }
    }

    pub fn changes(form: &ReopenForm) -> ReopenChanges {
        ReopenChanges {
            music: form.music,
            scenes: form
                .scene
                .map(|scene| SceneChange {
                    scene: scene.into(),
                    feedback: form.feedback.clone(),
                })
                .into_iter()
                .collect(),
            lines: form
                .line
                .map(|line| LineChange {
                    line: line.into(),
                    text: form.text.clone(),
                })
                .into_iter()
                .collect(),
            caption_style: form
                .caption_style
                .as_deref()
                .and_then(CaptionStyle::from_slug),
        }
    }

    pub fn refusal(error: &ReopenError) -> String {
        match error {
            ReopenError::ProductionNotFound => "Produksi ini tidak ada.",
            ReopenError::NotDone => "Produksi ini belum selesai atau sedang dibuka ulang.",
            ReopenError::Expired => {
                "Working Files sudah dihapus, jadi Produksi ini tidak bisa dibuka ulang lagi."
            }
            ReopenError::NothingChanged => "Pilih minimal satu perubahan.",
            ReopenError::SceneNotFound => "Scene itu tidak ada di Produksi ini.",
            ReopenError::LineNotFound => "Line itu tidak ada di Produksi ini.",
            ReopenError::EmptyLine => "Teks Line tidak boleh kosong.",
            ReopenError::NoCaptions => "Niche ini tidak memakai Captions.",
            ReopenError::Studio(_) => "Terjadi kesalahan di server.",
        }
        .to_owned()
    }
}
