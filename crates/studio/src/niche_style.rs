//! A Niche's style and voice: the Niche Editor's *Gaya & Suara* tab
//! (spec #1, US 12, 13, 18, 19, 80). Visual style preset, image and video
//! models, Narrator voice, Captions, the local music library folder, and
//! the Quality Check (US 19, 73–75).

use std::ops::RangeInclusive;
use std::path::PathBuf;

use sqlx::Row;
use sqlx::postgres::PgRow;

use crate::{Error, MusicLibraryProblem, NicheId, Studio};

/// How many Motion Clip attempts a Niche may give a Scene.
pub const QUALITY_CHECK_ATTEMPTS: RangeInclusive<u8> = 1..=5;
/// The Motion Clip attempts of a new Niche.
pub const DEFAULT_QUALITY_CHECK_ATTEMPTS: u8 = 3;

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

/// A fal.ai image model a Niche can use (US 18).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageModel {
    /// fal.ai endpoint id, e.g. `fal-ai/flux-pro/v1.1`.
    pub id: &'static str,
    pub name: &'static str,
}

/// The image models the editor offers, best quality first. Prices come
/// from the fal.ai adapter, not from here.
pub const IMAGE_MODELS: [ImageModel; 4] = [
    ImageModel {
        id: "fal-ai/flux-pro/v1.1",
        name: "FLUX 1.1 Pro",
    },
    ImageModel {
        id: "fal-ai/flux-pro/v1.1-ultra",
        name: "FLUX 1.1 Pro Ultra",
    },
    ImageModel {
        id: "fal-ai/flux/dev",
        name: "FLUX.1 Dev",
    },
    ImageModel {
        id: "fal-ai/flux/schnell",
        name: "FLUX.1 Schnell · paling murah",
    },
];

/// A fal.ai video model a Niche can make Motion Clips with (US 18).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoModel {
    /// fal.ai endpoint id, e.g. `fal-ai/kling-video/v2.1/standard/image-to-video`.
    pub id: &'static str,
    pub name: &'static str,
}

/// The video models the editor offers, the default first. Prices and clip
/// lengths come from the fal.ai adapter, not from here.
pub const VIDEO_MODELS: [VideoModel; 3] = [
    VideoModel {
        id: "fal-ai/kling-video/v2.1/standard/image-to-video",
        name: "Kling 2.1 Standard",
    },
    VideoModel {
        id: "fal-ai/kling-video/v2.1/pro/image-to-video",
        name: "Kling 2.1 Pro",
    },
    VideoModel {
        id: "fal-ai/minimax/hailuo-02/standard/image-to-video",
        name: "Hailuo 02 Standard · paling murah",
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
    /// fal.ai endpoint id of the image model, one of [`IMAGE_MODELS`].
    pub image_model: String,
    /// `None` until the Operator picks one.
    pub narrator_voice: Option<NarratorVoice>,
    /// Burn word-by-word Captions into the Final Video.
    pub captions: bool,
    pub caption_style: CaptionStyle,
    /// The local, mood-tagged music library Background Music is picked from.
    pub music_folder: Option<PathBuf>,
    /// fal.ai endpoint id of the video model, one of [`VIDEO_MODELS`];
    /// `None` makes every Scene an Animated Still.
    pub video_model: Option<String>,
    /// Whether and how hard each Scene visual is Quality Checked.
    pub quality_check: QualityCheckSettings,
}

impl Default for NicheStyle {
    /// Sinematik Gelap on FLUX 1.1 Pro with Motion Clips by Kling 2.1
    /// Standard, no Narrator voice yet, Bold Pop Captions on, and no music
    /// library.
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
     quality_check_attempts";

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
             quality_check_attempts = $12 WHERE id = $1",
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
        .execute(&self.pool)
        .await?
        .rows_affected();
        if updated == 0 {
            return Err(SaveNicheStyleError::NotFound);
        }
        Ok(())
    }

    /// Checks every rule of `style`; the music library is looked at on disk.
    async fn validated(&self, style: NicheStyle) -> Result<NicheStyle, SaveNicheStyleError> {
        let mut problems = Vec::new();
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
    })
}
