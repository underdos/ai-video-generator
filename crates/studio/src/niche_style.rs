//! A Niche's style and voice: the Niche Editor's *Gaya & Suara* tab
//! (spec #1, US 12, 13, 18, 19, 80). Visual style preset, image and video
//! models, Narrator voice, Captions, the local music library folder, and
//! the Quality Check (US 19, 73–75).

use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::time::Duration;

use providers::media_model::{MediaProvider, ModelId};
use renderer::look::{CodedLook, LookError};

use sqlx::Row;
use sqlx::postgres::PgRow;

use crate::{
    Cost, Error, Format, Language, MusicLibraryProblem, MusicMode, NicheId, Studio, VoiceId,
    VoiceProvider, generated_music_cost,
};

/// How many Motion Clip attempts a Niche may give a Scene.
pub const QUALITY_CHECK_ATTEMPTS: RangeInclusive<u8> = 1..=5;
/// The Motion Clip attempts of a new Niche.
pub const DEFAULT_QUALITY_CHECK_ATTEMPTS: u8 = 3;

/// Where a Niche's Scene visuals come from (spec #75).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VisualSource {
    /// Stills (and Motion Clips) from image and video models.
    #[default]
    Generated,
    /// Coded Scenes: HTML animated with Three.js, which the app renders
    /// itself in headless Chromium (ADR-0009). Costs nothing; the image and
    /// video models are not used.
    Coded,
}

impl VisualSource {
    /// Stable identifier, used in the database and between UI and server.
    pub fn slug(self) -> &'static str {
        match self {
            VisualSource::Generated => "generated",
            VisualSource::Coded => "coded",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "generated" => Some(VisualSource::Generated),
            "coded" => Some(VisualSource::Coded),
            _ => None,
        }
    }

    pub fn is_coded(self) -> bool {
        self == VisualSource::Coded
    }
}

/// The Look a Niche starts with: the first preset.
pub fn default_coded_look() -> CodedLook {
    renderer::look::presets()
        .into_iter()
        .next()
        .map(|preset| preset.look)
        .expect("there is at least one Coded Look preset")
}

/// The Quality Check of a Niche's Scene visuals (US 19, 73–75).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QualityCheckSettings {
    /// Each Scene visual is Quality Checked; off, none is.
    pub enabled: bool,
    /// How many times a Scene's Motion Clip is made before a failing one
    /// is Downgraded to an Animated Still, one of [`QUALITY_CHECK_ATTEMPTS`].
    pub max_attempts: u8,
}

impl Default for QualityCheckSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_attempts: DEFAULT_QUALITY_CHECK_ATTEMPTS,
        }
    }
}

/// The look every still, Character Reference, and Motion Clip of a Niche
/// shares (US 12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VisualStyle {
    #[default]
    CinematicDark,
    Watercolor,
    AnimeNoir,
    Documentary,
}

impl VisualStyle {
    /// Every preset, in the order the editor shows them.
    pub const ALL: [VisualStyle; 4] = [
        VisualStyle::CinematicDark,
        VisualStyle::Watercolor,
        VisualStyle::AnimeNoir,
        VisualStyle::Documentary,
    ];

    /// Stable identifier, used in the database and between UI and server.
    pub fn slug(self) -> &'static str {
        match self {
            VisualStyle::CinematicDark => "cinematic-dark",
            VisualStyle::Watercolor => "watercolor",
            VisualStyle::AnimeNoir => "anime-noir",
            VisualStyle::Documentary => "documentary",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.slug() == slug)
    }

    /// The preset's name in the editor.
    pub fn name(self) -> &'static str {
        match self {
            VisualStyle::CinematicDark => "Sinematik Gelap",
            VisualStyle::Watercolor => "Ilustrasi Cat Air",
            VisualStyle::AnimeNoir => "Anime Noir",
            VisualStyle::Documentary => "Foto Dokumenter",
        }
    }

    /// How the preset is described to the image model.
    pub fn prompt(self) -> &'static str {
        match self {
            VisualStyle::CinematicDark => {
                "cinematic film still, low-key lighting, deep shadows, muted desaturated \
                 colours with red accents, shallow depth of field, 35mm film grain"
            }
            VisualStyle::Watercolor => {
                "hand-painted watercolour illustration, soft bleeding edges, textured paper, \
                 gentle muted palette"
            }
            VisualStyle::AnimeNoir => {
                "anime key visual, noir mood, hard rim light, high contrast, inked line art, \
                 dramatic camera angle"
            }
            VisualStyle::Documentary => {
                "documentary photograph, natural available light, realistic detail, \
                 handheld 50mm, true-to-life colour"
            }
        }
    }
}

/// How Captions look when burned in (US 80).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaptionStyle {
    /// Big, heavy upper-case words.
    #[default]
    BoldPop,
    /// Small lower-case words.
    Minimal,
    /// The spoken word lights up in the accent colour.
    Karaoke,
}

impl CaptionStyle {
    /// Every caption style, in the order the editor shows them.
    pub const ALL: [CaptionStyle; 3] = [
        CaptionStyle::BoldPop,
        CaptionStyle::Minimal,
        CaptionStyle::Karaoke,
    ];

    /// Stable identifier, used in the database and between UI and server.
    pub fn slug(self) -> &'static str {
        match self {
            CaptionStyle::BoldPop => "bold-pop",
            CaptionStyle::Minimal => "minimal",
            CaptionStyle::Karaoke => "karaoke",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.slug() == slug)
    }

    /// The style's name in the editor.
    pub fn name(self) -> &'static str {
        match self {
            CaptionStyle::BoldPop => "Bold Pop",
            CaptionStyle::Minimal => "Minimal",
            CaptionStyle::Karaoke => "Karaoke",
        }
    }
}

/// A Niche's image model (spec #1 US 18, spec #54 US 16–22).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageModel {
    /// Provider-qualified model id, e.g. `fal:fal-ai/flux-2`
    /// ([`providers::media_model::ModelId`]).
    pub id: &'static str,
    pub name: &'static str,
    /// One line on what the model is for, under its name in the picker.
    pub note: &'static str,
    /// Its option's node in the picker's open menu (S8-03 `SJXr1` in
    /// `design/ai-video-studio.pen`), when the design draws it.
    pub design_node: Option<&'static str>,
}

/// The stills a video's image estimate counts.
pub const STILLS_PER_VIDEO: u32 = 10;
/// How many of [`STILLS_PER_VIDEO`] show a Character, so they are made
/// from Character References.
pub const CHARACTER_STILLS_PER_VIDEO: u32 = 3;
/// The Character References each of [`CHARACTER_STILLS_PER_VIDEO`] is
/// made from, for models that price each reference (Seedream 5.5).
pub const REFERENCES_PER_CHARACTER_STILL: usize = 2;

/// The frame the picker's estimates are priced at (9:16).
const ESTIMATE_FRAME: (u32, u32) = (1080, 1920);

/// The provider a qualified model id names (fal.ai for a bare one).
fn provider_of(id: &str) -> MediaProvider {
    ModelId::parse(id).map_or(MediaProvider::Fal, |id| id.provider())
}

impl ImageModel {
    /// Who makes the model's stills, from its id.
    pub fn provider(&self) -> MediaProvider {
        provider_of(self.id)
    }

    /// What the stills of one video cost on this model, at list prices:
    /// [`STILLS_PER_VIDEO`] stills, [`CHARACTER_STILLS_PER_VIDEO`] of them
    /// made from [`REFERENCES_PER_CHARACTER_STILL`] Character References.
    /// Prices come from the provider adapter.
    pub fn estimate_per_video(&self) -> Cost {
        let (width, height) = ESTIMATE_FRAME;
        let price = |references| {
            providers::image::list_price(self.id, width, height, references).unwrap_or(Cost::ZERO)
        };
        let plain = STILLS_PER_VIDEO - CHARACTER_STILLS_PER_VIDEO;
        price(0) * i64::from(plain)
            + price(REFERENCES_PER_CHARACTER_STILL) * i64::from(CHARACTER_STILLS_PER_VIDEO)
    }
}

/// The image models the editor offers, grouped by provider in the
/// picker's order, the default (Seedream 5.5 on Runware, spec #64 US 10)
/// first.
pub const IMAGE_MODELS: [ImageModel; 9] = [
    ImageModel {
        id: "runware:bytedance:seedream@5.5",
        name: "Seedream 5.5",
        note: "Still & Character (≤10 referensi) dalam satu model · default",
        design_node: Some("V8Qqn"),
    },
    ImageModel {
        id: "runware:bytedance:seedream@5.0-flash",
        name: "Seedream 5.0 Flash · hemat",
        note: "Referensi gratis · coba dulu di beberapa Scene",
        design_node: Some("o5HcC"),
    },
    ImageModel {
        id: "fal:fal-ai/flux-2",
        name: "FLUX.2 Dev",
        note: "Still biasa · Character lewat Seedream 4.5 Edit",
        design_node: Some("eG1sG"),
    },
    ImageModel {
        id: "fal:fal-ai/flux-pro/v1.1",
        name: "FLUX 1.1 Pro",
        note: "Kualitas tinggi · Character lewat Seedream 4.5 Edit",
        design_node: Some("d6I9D7"),
    },
    ImageModel {
        id: "fal:fal-ai/flux-pro/v1.1-ultra",
        name: "FLUX 1.1 Pro Ultra",
        note: "Kualitas tertinggi FLUX · Character lewat Seedream 4.5 Edit",
        design_node: None,
    },
    ImageModel {
        id: "fal:fal-ai/flux/dev",
        name: "FLUX.1 Dev",
        note: "Character lewat Seedream 4.5 Edit",
        design_node: None,
    },
    ImageModel {
        id: "fal:fal-ai/flux/schnell",
        name: "FLUX.1 Schnell",
        note: "Paling murah, kualitas terendah",
        design_node: Some("H8iJ9i"),
    },
    ImageModel {
        id: "google:gemini-3.1-flash-image@1K",
        name: "Nano Banana 2",
        note: "Still & Character dalam satu model · 1K",
        design_node: Some("w6gjYX"),
    },
    ImageModel {
        id: "google:gemini-3.1-flash-image@0.5K",
        name: "Nano Banana 2 · hemat",
        note: "Resolusi 0.5K, di-upscale ke 1080×1920",
        design_node: Some("e5WG9w"),
    },
];

/// A video model a Niche can make Motion Clips with (spec #1 US 18,
/// spec #54 US 18–22).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoModel {
    /// Provider-qualified model id, e.g.
    /// `fal:fal-ai/bytedance/seedance/v1/pro/fast/image-to-video`.
    pub id: &'static str,
    pub name: &'static str,
    /// One line on what the model is for, under its name in the picker.
    pub note: &'static str,
}

/// The clip length a video model's estimate is for.
pub const ESTIMATE_CLIP: Duration = Duration::from_secs(5);

impl VideoModel {
    /// Who makes the model's clips, from its id.
    pub fn provider(&self) -> MediaProvider {
        provider_of(self.id)
    }

    /// What one [`ESTIMATE_CLIP`] clip costs on this model, at list
    /// prices from the provider adapter.
    pub fn estimate_per_clip(&self) -> Cost {
        providers::video::list_price(self.id, ESTIMATE_CLIP).unwrap_or(Cost::ZERO)
    }
}

/// The video models the editor offers, grouped by provider in the
/// picker's order, the default (Seedance 1.0 Pro Fast on Runware, spec #64
/// US 10) first. Clip lengths come from the provider adapter, not from
/// here.
pub const VIDEO_MODELS: [VideoModel; 8] = [
    VideoModel {
        id: "runware:bytedance:2@2",
        name: "Seedance 1.0 Pro Fast · 720p",
        note: "Klip 2–12 detik sepanjang Scene · default",
    },
    VideoModel {
        id: "runware:klingai:6@0",
        name: "Kling 2.5 Turbo",
        note: "Standard · klip 5 atau 10 detik",
    },
    VideoModel {
        id: "fal:fal-ai/bytedance/seedance/v1/pro/fast/image-to-video",
        name: "Seedance 1.0 Pro Fast",
        note: "720p · klip 2–12 detik",
    },
    VideoModel {
        id: "fal:fal-ai/kling-video/v2.1/standard/image-to-video",
        name: "Kling 2.1 Standard",
        note: "Klip 5 atau 10 detik",
    },
    VideoModel {
        id: "fal:fal-ai/kling-video/v2.1/pro/image-to-video",
        name: "Kling 2.1 Pro",
        note: "Kualitas tinggi · klip 5 atau 10 detik",
    },
    VideoModel {
        id: "fal:fal-ai/minimax/hailuo-02/standard/image-to-video",
        name: "Hailuo 02 Standard",
        note: "Klip 6 atau 10 detik",
    },
    VideoModel {
        id: "google:gemini-omni-1.2-flash@360p",
        name: "Omni Flash 360p",
        note: "Klip 3–15 detik sepanjang Scene · di-upscale ke 1080×1920",
    },
    VideoModel {
        id: "google:gemini-omni-1.2-flash@720p",
        name: "Omni Flash 720p",
        note: "Klip 3–15 detik sepanjang Scene · kualitas lebih tinggi",
    },
];

/// The ElevenLabs voice that speaks a Niche's Narrator Lines (US 13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NarratorVoice {
    /// ElevenLabs voice id.
    pub id: String,
    /// The voice's name when it was chosen, for showing it without asking
    /// ElevenLabs.
    pub name: String,
}

/// Everything the Operator sets on a Niche in the editor's *Gaya & Suara*
/// tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NicheStyle {
    pub visual_style: VisualStyle,
    /// Provider-qualified id of the image model, one of [`IMAGE_MODELS`].
    pub image_model: String,
    /// `None` until the Operator picks one.
    pub narrator_voice: Option<NarratorVoice>,
    /// Burn word-by-word Captions into the Final Video.
    pub captions: bool,
    pub caption_style: CaptionStyle,
    /// The local, mood-tagged music library Background Music is picked from.
    pub music_folder: Option<PathBuf>,
    /// Provider-qualified id of the video model, one of [`VIDEO_MODELS`];
    /// `None` makes every Scene an Animated Still.
    pub video_model: Option<String>,
    /// Whether and how hard each Scene visual is Quality Checked.
    pub quality_check: QualityCheckSettings,
    /// Generated visuals (the default) or Coded Scenes. A Production reads
    /// it once, when it starts.
    pub visual_source: VisualSource,
    /// The style every Coded Scene of the Niche shares; read only when
    /// `visual_source` is coded, but kept when the Niche is switched back.
    pub coded_look: CodedLook,
}

impl NicheStyle {
    /// Whose key (and concurrency slots) the Niche's stills and Character
    /// stills use: the provider its image model names.
    pub fn image_provider(&self) -> crate::Provider {
        MediaProvider::key_provider_of(&self.image_model)
    }

    /// Whose key (and concurrency slots) the Niche's Motion Clips use.
    pub fn video_provider(&self) -> crate::Provider {
        MediaProvider::key_provider_of(self.video_model.as_deref().unwrap_or_default())
    }
}

impl Default for NicheStyle {
    /// Sinematik Gelap on Seedream 5.5 with Motion Clips by Seedance 1.0
    /// Pro Fast (both on Runware), no Narrator voice yet, Bold Pop Captions
    /// on, and no music library.
    fn default() -> Self {
        Self {
            visual_style: VisualStyle::default(),
            image_model: IMAGE_MODELS[0].id.to_owned(),
            narrator_voice: None,
            captions: true,
            caption_style: CaptionStyle::default(),
            music_folder: None,
            video_model: Some(VIDEO_MODELS[0].id.to_owned()),
            quality_check: QualityCheckSettings::default(),
            visual_source: VisualSource::default(),
            coded_look: default_coded_look(),
        }
    }
}

/// Something wrong with the style of a Niche, in the order the editor
/// shows the fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NicheStyleProblem {
    /// The image model is not one of [`IMAGE_MODELS`].
    UnknownImageModel,
    /// The video model is not one of [`VIDEO_MODELS`].
    UnknownVideoModel,
    /// The music library folder is not usable.
    MusicFolder(MusicLibraryProblem),
    /// The Quality Check's Motion Clip attempts are outside
    /// [`QUALITY_CHECK_ATTEMPTS`].
    QualityCheckAttemptsOutOfRange,
    /// The Coded Look of a coded Niche is not usable (a colour is not
    /// `#rrggbb`).
    CodedLook(LookError),
}

/// Why a Niche's style was not saved.
#[derive(Debug, thiserror::Error)]
pub enum SaveNicheStyleError {
    #[error("the Niche does not exist")]
    NotFound,
    #[error("the Niche style is invalid: {0:?}")]
    Invalid(Vec<NicheStyleProblem>),
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for SaveNicheStyleError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// The `niches` columns [`style_from_row`] reads.
pub(crate) const STYLE_COLUMNS: &str = "visual_style, image_model, narrator_voice_id, \
     narrator_voice_name, captions, caption_style, music_folder, video_model, quality_check, \
     quality_check_attempts, visual_source, coded_look";

/// What one video of a coded Niche costs at list prices (US 2). Visuals and
/// Render run on the Claude subscription, so what is left is the narration
/// and the Background Music.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CodedEstimate {
    /// The Narrator's voice for a Story of the Niche's Word Budget: nothing
    /// on Azure's free tier or in the Operator's own voice.
    pub voices: Cost,
    /// Generated Background Music for the Niche's duration; nothing when
    /// the music comes only from the library.
    pub music: Cost,
}

/// Characters per word, spaces included, for pricing narration.
const CHARACTERS_PER_WORD: u32 = 6;

impl CodedEstimate {
    /// The estimate for a Niche with this Narrator voice (`None` counts as
    /// the default provider, ElevenLabs), Background Music source and
    /// Format.
    pub fn new(
        narrator_voice: Option<&NarratorVoice>,
        music: MusicMode,
        format: Format,
        language: Language,
    ) -> Self {
        let provider = narrator_voice
            .and_then(|voice| VoiceId::parse(&voice.id))
            .map_or(VoiceProvider::ElevenLabs, |voice| voice.provider());
        Self {
            voices: Self::narration(provider, format, language),
            music: match music {
                MusicMode::Library => Cost::ZERO,
                // Generated first; the library is only its fallback.
                MusicMode::Generated | MusicMode::GeneratedOrLibrary => {
                    generated_music_cost(format)
                }
            },
        }
    }

    /// What `provider` charges to voice a Story of `format`'s Word Budget.
    pub fn narration(provider: VoiceProvider, format: Format, language: Language) -> Cost {
        let characters = i64::from(format.word_budget(language) * CHARACTERS_PER_WORD);
        Cost::from_micros(provider.price_per_1000_characters().micros() * characters / 1000)
    }

    pub fn total(&self) -> Cost {
        self.voices + self.music
    }

    /// Nothing to pay: the Niche fits a budget of zero.
    pub fn is_free(&self) -> bool {
        self.total() == Cost::ZERO
    }
}

impl Studio {
    /// Replaces the style and voice settings of the Niche `id`.
    pub async fn edit_niche_style(
        &self,
        id: NicheId,
        style: NicheStyle,
    ) -> Result<(), SaveNicheStyleError> {
        let style = self.validated(style).await?;
        let updated = sqlx::query(
            "UPDATE niches SET visual_style = $2, image_model = $3, narrator_voice_id = $4, \
             narrator_voice_name = $5, captions = $6, caption_style = $7, music_folder = $8, \
             updated_at = $9, video_model = $10, quality_check = $11, \
             quality_check_attempts = $12, visual_source = $13, coded_look = $14 WHERE id = $1",
        )
        .bind(id.get())
        .bind(style.visual_style.slug())
        .bind(&style.image_model)
        .bind(style.narrator_voice.as_ref().map(|voice| &voice.id))
        .bind(style.narrator_voice.as_ref().map(|voice| &voice.name))
        .bind(style.captions)
        .bind(style.caption_style.slug())
        .bind(
            style
                .music_folder
                .as_ref()
                .map(|folder| folder.to_string_lossy().into_owned()),
        )
        .bind(self.clock.now())
        .bind(&style.video_model)
        .bind(style.quality_check.enabled)
        .bind(i16::from(style.quality_check.max_attempts))
        .bind(style.visual_source.slug())
        .bind(sqlx::types::Json(&style.coded_look))
        .execute(&self.pool)
        .await?
        .rows_affected();
        if updated == 0 {
            return Err(SaveNicheStyleError::NotFound);
        }
        Ok(())
    }

    /// What one video of the Niche `id` costs when its visuals are coded,
    /// from its saved Narrator voice, music source and Format. `None` when
    /// the Niche does not exist.
    pub async fn coded_estimate(&self, id: NicheId) -> Result<Option<CodedEstimate>, Error> {
        Ok(self.niche(id).await?.map(|niche| {
            CodedEstimate::new(
                niche.style.narrator_voice.as_ref(),
                niche.music.source,
                niche.settings.format,
                niche.settings.language,
            )
        }))
    }

    /// Checks every rule of `style`; the music library is looked at on disk.
    async fn validated(&self, style: NicheStyle) -> Result<NicheStyle, SaveNicheStyleError> {
        let style = NicheStyle {
            image_model: qualified_model(&style.image_model),
            video_model: style.video_model.as_deref().map(qualified_model),
            ..style
        };
        let mut problems = Vec::new();
        if style.visual_source.is_coded() {
            // A coded Niche makes no stills or Motion Clips: it needs no
            // image model and its video model is ignored.
            if let Err(problem) = style.coded_look.validate() {
                problems.push(NicheStyleProblem::CodedLook(problem));
            }
        } else {
            if !IMAGE_MODELS
                .iter()
                .any(|model| model.id == style.image_model)
            {
                problems.push(NicheStyleProblem::UnknownImageModel);
            }
            if let Some(video_model) = &style.video_model
                && !VIDEO_MODELS.iter().any(|model| model.id == video_model)
            {
                problems.push(NicheStyleProblem::UnknownVideoModel);
            }
        }
        if let Some(folder) = &style.music_folder
            && let Err(problem) = self.music_library(folder).await
        {
            problems.push(NicheStyleProblem::MusicFolder(problem));
        }
        if !QUALITY_CHECK_ATTEMPTS.contains(&style.quality_check.max_attempts) {
            problems.push(NicheStyleProblem::QualityCheckAttemptsOutOfRange);
        }
        if problems.is_empty() {
            Ok(NicheStyle {
                narrator_voice: qualified_narrator(style.narrator_voice),
                ..style
            })
        } else {
            Err(SaveNicheStyleError::Invalid(problems))
        }
    }
}

/// The Narrator voice with its provider-qualified id (an unqualified id is
/// an ElevenLabs voice); `None` for an empty or unusable id.
pub(crate) fn qualified_narrator(voice: Option<NarratorVoice>) -> Option<NarratorVoice> {
    let voice = voice?;
    Some(NarratorVoice {
        id: crate::narrator_voices::qualified(&voice.id)?,
        name: voice.name.trim().to_owned(),
    })
}

pub(crate) fn style_from_row(row: &PgRow) -> Result<NicheStyle, Error> {
    let visual_style: String = row.try_get("visual_style")?;
    let caption_style: String = row.try_get("caption_style")?;
    let voice_id: Option<String> = row.try_get("narrator_voice_id")?;
    let voice_name: Option<String> = row.try_get("narrator_voice_name")?;
    let music_folder: Option<String> = row.try_get("music_folder")?;
    let visual_source: String = row.try_get("visual_source")?;
    let coded_look: Option<sqlx::types::Json<CodedLook>> = row.try_get("coded_look")?;
    Ok(NicheStyle {
        visual_style: VisualStyle::from_slug(&visual_style)
            .ok_or_else(|| Error::Internal(format!("unknown visual style {visual_style:?}")))?,
        image_model: row.try_get("image_model")?,
        narrator_voice: voice_id
            .zip(voice_name)
            .map(|(id, name)| NarratorVoice { id, name }),
        captions: row.try_get("captions")?,
        caption_style: CaptionStyle::from_slug(&caption_style)
            .ok_or_else(|| Error::Internal(format!("unknown caption style {caption_style:?}")))?,
        music_folder: music_folder.map(PathBuf::from),
        video_model: row.try_get("video_model")?,
        quality_check: QualityCheckSettings {
            enabled: row.try_get("quality_check")?,
            max_attempts: u8::try_from(row.try_get::<i16, _>("quality_check_attempts")?)
                .unwrap_or(DEFAULT_QUALITY_CHECK_ATTEMPTS),
        },
        visual_source: VisualSource::from_slug(&visual_source)
            .ok_or_else(|| Error::Internal(format!("unknown visual source {visual_source:?}")))?,
        coded_look: coded_look.map_or_else(default_coded_look, |look| look.0),
    })
}

/// `id` with its provider: a bare fal.ai endpoint (as stored before spec
/// #54) gains `fal:`. An id no provider claims stays as it is, to be
/// refused.
fn qualified_model(id: &str) -> String {
    ModelId::parse(id).map_or_else(|| id.to_owned(), |id| id.to_string())
}
