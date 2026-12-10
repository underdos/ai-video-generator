//! A Niche's style and voice from the browser: the server functions behind
//! the Niche Editor's *Gaya & Suara* tab (S1-08) and the plain data they
//! exchange. Studio decides; this module only translates for the browser.

#[cfg(feature = "ssr")]
use crate::server::{internal, studio};

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};

use crate::niches::NICHES_PATH;

/// The *Gaya & Suara* tab of the Niche `id`.
pub fn niche_style_path(id: i64) -> String {
    format!("{NICHES_PATH}/{id}/gaya-suara")
}

/// Where API keys are entered.
pub const SETTINGS_PATH: &str = "/pengaturan";

/// The tab's settings, as the browser edits them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NicheStyleForm {
    /// A visual style slug, e.g. `cinematic-dark`.
    pub visual_style: String,
    /// Provider-qualified id of the image model, e.g.
    /// `runware:bytedance:seedream@5.5`.
    pub image_model: String,
    pub narrator_voice: Option<NarratorVoiceForm>,
    pub captions: bool,
    /// A caption style slug, e.g. `bold-pop`.
    pub caption_style: String,
    /// Absolute path on the server; empty for none.
    pub music_folder: String,
    /// Provider-qualified id of the video model; empty for Animated
    /// Stills only.
    pub video_model: String,
    /// Quality Check each Scene visual.
    #[serde(default = "quality_check_on")]
    pub quality_check: bool,
    /// Motion Clip attempts before a Downgrade, 1–5.
    #[serde(default = "default_quality_check_attempts")]
    pub quality_check_attempts: u8,
    /// `generated` or `coded` (S9-01 *Sumber visual*).
    pub visual_source: String,
    /// The Niche's Coded Look; kept while the Niche is generated.
    pub coded_look: CodedLookForm,
}

/// A Coded Look as the form edits it (S9-01 `FU0L5`): colours as `#rrggbb`
/// text, the rest by slug (`font` `inter`..`jetbrains-mono`,
/// `background_style` `gradient`..`solid`, `energy` `tenang`..`dinamis`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodedLookForm {
    pub background: String,
    pub primary: String,
    pub accent: String,
    pub text: String,
    pub font: String,
    pub background_style: String,
    pub energy: String,
}

impl CodedLookForm {
    /// Whether the four colours are `#rrggbb`, so the sample can show them.
    pub fn colours_valid(&self) -> bool {
        [&self.background, &self.primary, &self.accent, &self.text]
            .into_iter()
            .all(|colour| is_hex_colour(colour))
    }

    /// The public Look sample page for this Look (`/look-sample?...`), or
    /// `None` while a colour is not yet a valid `#rrggbb`.
    pub fn sample_url(&self) -> Option<String> {
        self.colours_valid().then(|| {
            let colour = |hex: &str| hex.replace('#', "%23");
            format!(
                "/look-sample?background={}&primary={}&accent={}&text={}&font={}&style={}&energy={}",
                colour(&self.background),
                colour(&self.primary),
                colour(&self.accent),
                colour(&self.text),
                self.font,
                self.background_style,
                self.energy,
            )
        })
    }
}

/// `#rrggbb`.
pub fn is_hex_colour(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// What the Coded Look card and the estimate need to open (S9-01).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodedEditorData {
    /// `(name, Look)` of every preset; the first is the default.
    pub presets: Vec<(String, CodedLookForm)>,
    /// `(slug, name)` of the bundled fonts.
    pub fonts: Vec<(String, String)>,
    /// `(slug, label)` of the background styles.
    pub backgrounds: Vec<(String, String)>,
    /// `(slug, label)` of the camera energies.
    pub energies: Vec<(String, String)>,
    /// What an ElevenLabs narration of one video costs, in micro-dollars
    /// (Azure F0 and the Operator's own voice cost nothing).
    pub paid_voice_micros: i64,
    /// What the Niche's Background Music costs per video as saved.
    pub music_micros: i64,
}

impl CodedEditorData {
    /// The estimate under *Coded (Claude)*: `$0` for free voices and
    /// music, else `$0.31`.
    pub fn estimate(&self, voice_paid: bool) -> String {
        let micros = self.music_micros
            + if voice_paid {
                self.paid_voice_micros
            } else {
                0
            };
        dollars(micros)
    }
}

/// `$0` for nothing, else whole cents: `$0.15`.
pub fn dollars(micros: i64) -> String {
    let cents = (micros + 5_000) / 10_000;
    if micros <= 0 {
        "$0".to_owned()
    } else {
        format!("${}.{:02}", cents / 100, cents % 100)
    }
}

fn quality_check_on() -> bool {
    true
}

fn default_quality_check_attempts() -> u8 {
    3
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NarratorVoiceForm {
    pub id: String,
    pub name: String,
}

/// What the tab needs to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NicheStyleEditorData {
    pub niche_name: String,
    /// The Niche's language code (`id` or `en`), whose voices are offered.
    pub language: String,
    pub style: NicheStyleForm,
    /// `(slug, name)` of every visual style preset.
    pub visual_styles: Vec<(String, String)>,
    /// Every image model, grouped by provider.
    pub image_models: Vec<ModelGroupView>,
    /// Every video model, grouped by provider (the choice of none is the
    /// page's own).
    pub video_models: Vec<ModelGroupView>,
    /// `(slug, name)` of every caption style.
    pub caption_styles: Vec<(String, String)>,
    /// The saved music folder as it is now, if one is saved.
    pub music_library: Option<MusicFolderCheck>,
    /// The Quality Check attempt counts to choose from
    /// (`studio::QUALITY_CHECK_ATTEMPTS`).
    pub quality_check_attempt_choices: Vec<u8>,
    /// What the pickers' estimates count.
    pub estimate_basis: EstimateBasis,
    /// The Coded Look card's options and the coded estimate.
    pub coded: CodedEditorData,
}

/// What the model pickers' estimates count, from Studio's constants
/// (`studio::STILLS_PER_VIDEO`, `CHARACTER_STILLS_PER_VIDEO`,
/// `ESTIMATE_CLIP`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstimateBasis {
    /// Stills in one video's image estimate.
    pub stills: u32,
    /// How many of them show a Character.
    pub character_stills: u32,
    /// The clip length of a video model's estimate, in seconds.
    pub clip_seconds: u64,
}

impl EstimateBasis {
    /// Under the image picker: "Perkiraan untuk 10 still (3 dengan
    /// Character). …".
    pub fn image_note(self) -> String {
        format!(
            "Perkiraan untuk {} still ({} dengan Character). {CHARGED_TO_ACTIVE}",
            self.stills, self.character_stills
        )
    }

    /// Under the video picker: "Perkiraan per klip 5 detik. …".
    pub fn video_note(self) -> String {
        format!(
            "Perkiraan per klip {} detik. {CHARGED_TO_ACTIVE}",
            self.clip_seconds
        )
    }

    /// The unit of a video model's estimate in its option: "klip 5 dtk".
    pub fn clip_unit(self) -> String {
        format!("klip {} dtk", self.clip_seconds)
    }
}

/// One provider's models in a model picker (S7-03 `TftIX`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelGroupView {
    /// The provider's name, e.g. `fal.ai`.
    pub provider: String,
    /// Whose account the provider's calls use.
    pub key_provider: crate::api_keys::KeyProvider,
    /// The label of the provider's active account; without one its models
    /// are shown disabled.
    pub account: Option<String>,
    pub models: Vec<ModelOptionView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelOptionView {
    /// Provider-qualified model id.
    pub id: String,
    pub name: String,
    /// What the model is for, e.g. "Still biasa · Character lewat Seedream
    /// 4.5 Edit".
    pub note: String,
    /// The estimate, e.g. `$0.29` (per video for images, per 5 s clip for
    /// video).
    pub estimate: String,
    /// Its option's node in the design, when the design draws it.
    pub pencil_id: Option<String>,
}

/// Who pays for an estimate, after what it counts.
const CHARGED_TO_ACTIVE: &str = "Biaya dibebankan ke akun yang aktif di Pengaturan → API Keys.";

/// Shown on a provider without a saved account (US 22).
pub const ADD_ACCOUNT_HINT: &str = "Tambahkan akun di Pengaturan → API Keys";

/// Model groups as [`crate::components::Select`] option groups: each
/// provider's models under "fal.ai · akun aktif: Kantor", each option
/// `name · ≈$0.29/<unit>`. A provider without a saved account is a
/// disabled group whose heading says to add one.
pub fn model_option_groups(
    groups: &[ModelGroupView],
    unit: &str,
) -> Vec<crate::components::OptionGroup> {
    groups
        .iter()
        .map(|group| crate::components::OptionGroup {
            label: match &group.account {
                Some(account) => format!("{} · akun aktif: {account}", group.provider),
                None => format!("{} · {ADD_ACCOUNT_HINT}", group.provider),
            },
            options: group
                .models
                .iter()
                .map(|model| {
                    (
                        model.id.clone(),
                        format!("{} · ≈{}/{unit}", model.name, model.estimate),
                    )
                })
                .collect(),
            disabled: group.account.is_none(),
            ..crate::components::OptionGroup::default()
        })
        .collect()
}

/// [`model_option_groups`] of the image picker, tagged with the nodes of
/// its open menu in S8-03 (`SJXr1`): each provider's group and its models.
pub fn image_option_groups(groups: &[ModelGroupView]) -> Vec<crate::components::OptionGroup> {
    model_option_groups(groups, "video")
        .into_iter()
        .zip(groups)
        .map(|(option_group, group)| crate::components::OptionGroup {
            pencil_id: IMAGE_MENU_GROUPS
                .iter()
                .find(|(provider, _)| *provider == group.key_provider)
                .map(|(_, id)| *id),
            option_pencil_ids: group
                .models
                .iter()
                .filter_map(|model| Some((model.id.clone(), model.pencil_id.clone()?)))
                .collect(),
            ..option_group
        })
        .collect()
}

/// S8-03 `u1dxVa`: the image select (`cw3zX`) and its open menu.
pub const IMAGE_SELECT_PENCIL_ID: &str = "cw3zX";
pub const IMAGE_MENU_PENCIL_ID: &str = "SJXr1";
/// S8-03's video select (`a14Ig`). The design draws no open menu for it;
/// its groups follow the image menu's pattern, providers in
/// `VIDEO_MODELS` order (Runware first).
pub const VIDEO_SELECT_PENCIL_ID: &str = "a14Ig";
/// The menu's provider groups, by provider. Its options' nodes come with
/// the models (`studio::ImageModel::design_node`).
const IMAGE_MENU_GROUPS: [(crate::api_keys::KeyProvider, &str); 3] = [
    (crate::api_keys::KeyProvider::Runware, "iXQmQ"),
    (crate::api_keys::KeyProvider::Fal, "fTezY"),
    (crate::api_keys::KeyProvider::Google, "FOfgW"),
];

/// The note of the model `id` among `groups`, if it is one of them.
pub fn model_note(groups: &[ModelGroupView], id: &str) -> Option<String> {
    groups
        .iter()
        .flat_map(|group| &group.models)
        .find(|model| model.id == id)
        .map(|model| model.note.clone())
}

/// What a music folder holds, or why it is not usable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MusicFolderCheck {
    Usable {
        track_count: usize,
        /// `(mood, tracks)` by mood name.
        moods: Vec<(String, usize)>,
    },
    Unusable(MusicFolderProblem),
}

impl MusicFolderCheck {
    /// `38 track · mood: misterius 15, sedih 9, tegang 14`, or what is
    /// wrong with the folder.
    pub fn summary(&self) -> String {
        match self {
            MusicFolderCheck::Usable { track_count, moods } if moods.is_empty() => {
                format!("{track_count} track · tanpa tag mood")
            }
            MusicFolderCheck::Usable { track_count, moods } => {
                let moods: Vec<String> = moods
                    .iter()
                    .map(|(mood, tracks)| format!("{mood} {tracks}"))
                    .collect();
                format!("{track_count} track · mood: {}", moods.join(", "))
            }
            MusicFolderCheck::Unusable(problem) => problem.message().to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MusicFolderProblem {
    NotAbsolute,
    NotFound,
    NotADirectory,
    Unreadable,
    NoTracks,
}

impl MusicFolderProblem {
    pub fn message(self) -> &'static str {
        match self {
            MusicFolderProblem::NotAbsolute => {
                "Tulis path lengkap di server, diawali “/”, mis. /data/music/horror."
            }
            MusicFolderProblem::NotFound => "Folder ini tidak ada di server.",
            MusicFolderProblem::NotADirectory => "Path ini file, bukan folder.",
            MusicFolderProblem::Unreadable => "Folder ini tidak bisa dibaca oleh aplikasi.",
            MusicFolderProblem::NoTracks => {
                "Tidak ada track musik (mp3, wav, m4a, aac, ogg, opus, flac) di folder ini."
            }
        }
    }
}

/// A voice the Operator can pick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceOption {
    pub id: String,
    pub name: String,
    pub description: String,
    pub preview_url: Option<String>,
}

/// Who speaks a voice; mirrors `studio::VoiceProvider`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoiceProviderKind {
    ElevenLabs,
    Azure,
    /// The Operator's own voice, recorded at the Recording Gate.
    Operator,
}

impl VoiceProviderKind {
    /// The group heading in pickers.
    pub fn title(self) -> &'static str {
        match self {
            VoiceProviderKind::ElevenLabs => "ElevenLabs",
            VoiceProviderKind::Azure => "Azure Speech",
            VoiceProviderKind::Operator => "Suara saya",
        }
    }

    /// What its voices cost, shown next to the heading.
    pub fn price(self) -> &'static str {
        match self {
            VoiceProviderKind::ElevenLabs => "Berbayar",
            VoiceProviderKind::Azure => "Gratis F0",
            VoiceProviderKind::Operator => "Rekaman",
        }
    }
}

/// The stored id of the Operator's own voice (`studio::VoiceId::OPERATOR`).
pub const OPERATOR_VOICE: &str = "operator";

/// The Operator's own voice in pickers (S6-04 `X72kOy`), never assigned
/// automatically (US 15).
pub fn operator_voice_group() -> VoiceGroupView {
    VoiceGroupView {
        provider: VoiceProviderKind::Operator,
        state: VoiceGroupState::Listed(vec![VoiceOption {
            id: OPERATOR_VOICE.to_owned(),
            name: "Suara saya (rekaman)".to_owned(),
            description: "Anda merekam setiap Line di Recording Gate. Pipeline berhenti sampai \
                          semua terekam."
                .to_owned(),
            preview_url: None,
        }]),
    }
}

/// One provider's voices in a picker (S6-04 `NzsmP`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceGroupView {
    pub provider: VoiceProviderKind,
    pub state: VoiceGroupState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoiceGroupState {
    Listed(Vec<VoiceOption>),
    /// No key is saved for the provider: shown as unavailable, with a link
    /// to Settings.
    NoApiKey,
    /// The provider refused or could not be reached.
    Failed {
        retryable: bool,
    },
}

impl VoiceGroupView {
    /// The group's voices; none while it is unavailable.
    pub fn voices(&self) -> &[VoiceOption] {
        match &self.state {
            VoiceGroupState::Listed(voices) => voices,
            _ => &[],
        }
    }

    /// Why the group has no voices to offer, if it has none for a reason.
    pub fn unavailable(&self) -> Option<String> {
        let name = self.provider.title();
        match self.state {
            VoiceGroupState::Listed(_) => None,
            VoiceGroupState::NoApiKey => Some(format!("{name}: simpan key-nya di Pengaturan")),
            VoiceGroupState::Failed { retryable: true } => {
                Some(format!("{name} sedang tidak bisa dihubungi"))
            }
            VoiceGroupState::Failed { retryable: false } => Some(format!(
                "{name} menolak permintaan; periksa key-nya di Pengaturan"
            )),
        }
    }
}

/// Where a voice without a sample of its own (Azure) is previewed: the
/// app makes the sample the first time it is played.
pub const VOICE_PREVIEW_ROUTE: &str = "/media/voices/{voice}/preview";

pub fn voice_preview_url(id: &str) -> String {
    VOICE_PREVIEW_ROUTE.replace("{voice}", id)
}

/// Whether `url` is a sample the app makes on first play, so players must
/// not fetch it before the Operator presses play.
pub fn made_on_demand(url: &str) -> bool {
    url.starts_with("/media/voices/")
}

/// The display name of a stored voice id's provider ("ElevenLabs",
/// "Azure Speech", "Suara saya"), from its prefix.
pub fn voice_provider_title(id: &str) -> &'static str {
    if id.starts_with("azure:") {
        VoiceProviderKind::Azure.title()
    } else if id == OPERATOR_VOICE {
        VoiceProviderKind::Operator.title()
    } else {
        VoiceProviderKind::ElevenLabs.title()
    }
}

/// A field the tab marks as wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NicheStyleFieldError {
    VisualStyle,
    ImageModel,
    VideoModel,
    CaptionStyle,
    MusicFolder(MusicFolderProblem),
    QualityCheckAttempts,
    /// A colour of the Coded Look is not `#rrggbb`.
    CodedLook,
    /// An unknown visual source (only a hand-made request).
    VisualSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaveNicheStyleOutcome {
    Saved,
    Invalid(Vec<NicheStyleFieldError>),
    NotFound,
}

/// *Gaya & Suara*: `POST /api/niche/style/load`. `None` when the Niche
/// `id` does not exist.
#[server(endpoint = "niche/style/load")]
pub async fn load_niche_style(id: i64) -> Result<Option<NicheStyleEditorData>, ServerFnError> {
    use studio::{
        CHARACTER_STILLS_PER_VIDEO, CaptionStyle, ESTIMATE_CLIP, QUALITY_CHECK_ATTEMPTS,
        STILLS_PER_VIDEO, VisualStyle,
    };

    let studio = studio()?;
    let Some(niche) = studio.niche(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let coded = convert::coded_editor_data(&niche);
    let choices = studio.media_model_choices().await.map_err(internal)?;
    let music_library = match &niche.style.music_folder {
        Some(folder) => Some(convert::music_check(studio.music_library(folder).await)),
        None => None,
    };
    Ok(Some(NicheStyleEditorData {
        niche_name: niche.settings.name,
        language: niche.settings.language.code().to_owned(),
        style: convert::to_form(niche.style),
        visual_styles: VisualStyle::ALL
            .into_iter()
            .map(|style| (style.slug().to_owned(), style.name().to_owned()))
            .collect(),
        image_models: convert::model_groups(choices.images),
        video_models: convert::model_groups(choices.video),
        caption_styles: CaptionStyle::ALL
            .into_iter()
            .map(|style| (style.slug().to_owned(), style.name().to_owned()))
            .collect(),
        music_library,
        quality_check_attempt_choices: QUALITY_CHECK_ATTEMPTS.collect(),
        estimate_basis: EstimateBasis {
            stills: STILLS_PER_VIDEO,
            character_stills: CHARACTER_STILLS_PER_VIDEO,
            clip_seconds: ESTIMATE_CLIP.as_secs(),
        },
        coded,
    }))
}

/// Voices for `language`, grouped by provider (ElevenLabs, then Azure
/// Speech, then the Operator's own voice): `POST /api/niche/voices`. A
/// provider without a saved key is listed as unavailable.
#[server(endpoint = "niche/voices")]
pub async fn list_voice_choices(language: String) -> Result<Vec<VoiceGroupView>, ServerFnError> {
    use studio::{Language, VoiceProvider};

    let language = Language::from_code(&language)
        .ok_or_else(|| ServerFnError::new("Bahasa tidak dikenal."))?;
    let groups = studio()?.voice_choices(language).await.map_err(internal)?;
    Ok(groups
        .into_iter()
        .filter_map(|group| {
            let provider = match group.provider {
                VoiceProvider::ElevenLabs => VoiceProviderKind::ElevenLabs,
                VoiceProvider::Azure => VoiceProviderKind::Azure,
                VoiceProvider::Operator => return None,
            };
            let state = match group.state {
                studio::VoiceGroupState::Listed(voices) => VoiceGroupState::Listed(
                    voices
                        .into_iter()
                        .map(|voice| VoiceOption {
                            preview_url: voice.preview_url.or_else(|| {
                                (provider == VoiceProviderKind::Azure)
                                    .then(|| voice_preview_url(&voice.id))
                            }),
                            id: voice.id,
                            name: voice.name,
                            description: voice.description,
                        })
                        .collect(),
                ),
                studio::VoiceGroupState::NoApiKey => VoiceGroupState::NoApiKey,
                studio::VoiceGroupState::Failed { retryable } => {
                    VoiceGroupState::Failed { retryable }
                }
            };
            Some(VoiceGroupView { provider, state })
        })
        .chain(std::iter::once(operator_voice_group()))
        .collect())
}

/// Checks a music folder before it is saved: `POST /api/niche/music-folder`.
#[server(endpoint = "niche/music-folder")]
pub async fn check_music_folder(folder: String) -> Result<MusicFolderCheck, ServerFnError> {
    let folder = std::path::PathBuf::from(folder.trim());
    Ok(convert::music_check(studio()?.music_library(&folder).await))
}

/// *Gaya & Suara*, *Simpan*: `POST /api/niche/style/save` (JSON).
#[server(endpoint = "niche/style/save", input = Json)]
pub async fn save_niche_style(
    id: i64,
    style: NicheStyleForm,
) -> Result<SaveNicheStyleOutcome, ServerFnError> {
    use studio::SaveNicheStyleError;

    let style = match convert::from_form(style) {
        Ok(style) => style,
        Err(errors) => return Ok(SaveNicheStyleOutcome::Invalid(errors)),
    };
    match studio()?.edit_niche_style(id.into(), style).await {
        Ok(()) => Ok(SaveNicheStyleOutcome::Saved),
        Err(SaveNicheStyleError::NotFound) => Ok(SaveNicheStyleOutcome::NotFound),
        Err(SaveNicheStyleError::Invalid(problems)) => Ok(SaveNicheStyleOutcome::Invalid(
            problems.into_iter().map(convert::field_error).collect(),
        )),
        Err(SaveNicheStyleError::Studio(error)) => Err(internal(error)),
    }
}

/// Between Studio's style types and the browser's forms.
#[cfg(feature = "ssr")]
pub(crate) mod convert {
    use std::path::PathBuf;

    use studio::coded_look::{self, BackgroundStyle, CameraEnergy, CodedLook, Font, Palette};
    use studio::{
        CaptionStyle, CodedEstimate, MusicLibrary, MusicLibraryProblem, NarratorVoice, Niche,
        NicheStyle, NicheStyleProblem, QualityCheckSettings, VisualSource, VisualStyle,
    };

    use super::{
        CodedEditorData, CodedLookForm, ModelGroupView, ModelOptionView, MusicFolderCheck,
        MusicFolderProblem, NarratorVoiceForm, NicheStyleFieldError, NicheStyleForm,
    };

    pub fn model_groups(groups: Vec<studio::ModelGroup>) -> Vec<ModelGroupView> {
        groups
            .into_iter()
            .map(|group| ModelGroupView {
                provider: group.provider.title().to_owned(),
                key_provider: group.provider.key_provider().into(),
                account: group.account,
                models: group
                    .models
                    .into_iter()
                    .map(|model| ModelOptionView {
                        id: model.id.to_owned(),
                        name: model.name.to_owned(),
                        note: model.note.to_owned(),
                        estimate: model.estimate.to_string(),
                        pencil_id: model.design_node.map(str::to_owned),
                    })
                    .collect(),
            })
            .collect()
    }

    pub fn to_form(style: NicheStyle) -> NicheStyleForm {
        NicheStyleForm {
            visual_style: style.visual_style.slug().to_owned(),
            image_model: style.image_model,
            narrator_voice: style.narrator_voice.map(|voice| NarratorVoiceForm {
                id: voice.id,
                name: voice.name,
            }),
            captions: style.captions,
            caption_style: style.caption_style.slug().to_owned(),
            music_folder: style
                .music_folder
                .map(|folder| folder.display().to_string())
                .unwrap_or_default(),
            video_model: style.video_model.unwrap_or_default(),
            quality_check: style.quality_check.enabled,
            quality_check_attempts: style.quality_check.max_attempts,
            visual_source: style.visual_source.slug().to_owned(),
            coded_look: look_form(&style.coded_look),
        }
    }

    fn slug<T: serde::Serialize>(value: &T) -> String {
        serde_json::to_value(value)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    pub fn look_form(look: &CodedLook) -> CodedLookForm {
        CodedLookForm {
            background: look.palette.background.clone(),
            primary: look.palette.primary.clone(),
            accent: look.palette.accent.clone(),
            text: look.palette.text.clone(),
            font: slug(&look.font),
            background_style: slug(&look.background),
            energy: slug(&look.energy),
        }
    }

    /// The Look of the form, or `None` for a slug that names no font,
    /// background or energy (only a hand-made request). Colours are
    /// checked by Studio.
    fn look_from_form(form: CodedLookForm) -> Option<CodedLook> {
        let parse = |slug: &str| serde_json::Value::String(slug.to_owned());
        Some(CodedLook {
            palette: Palette {
                background: form.background,
                primary: form.primary,
                accent: form.accent,
                text: form.text,
            },
            font: serde_json::from_value(parse(&form.font)).ok()?,
            background: serde_json::from_value(parse(&form.background_style)).ok()?,
            energy: serde_json::from_value(parse(&form.energy)).ok()?,
        })
    }

    pub fn coded_editor_data(niche: &Niche) -> CodedEditorData {
        let backgrounds = ["Gradien", "Grid", "Partikel", "Kabut", "Polos"];
        let energies = ["Tenang", "Sedang", "Dinamis"];
        let estimate = CodedEstimate::new(
            None,
            niche.music.source,
            niche.settings.format,
            niche.settings.language,
        );
        CodedEditorData {
            presets: coded_look::presets()
                .into_iter()
                .map(|preset| (preset.name.to_owned(), look_form(&preset.look)))
                .collect(),
            fonts: Font::ALL
                .into_iter()
                .map(|font| (slug(&font), font.family().to_owned()))
                .collect(),
            backgrounds: BackgroundStyle::ALL
                .into_iter()
                .zip(backgrounds)
                .map(|(style, label)| (slug(&style), label.to_owned()))
                .collect(),
            energies: CameraEnergy::ALL
                .into_iter()
                .zip(energies)
                .map(|(energy, label)| (slug(&energy), label.to_owned()))
                .collect(),
            paid_voice_micros: estimate.voices.micros(),
            music_micros: estimate.music.micros(),
        }
    }

    /// The style, or the fields that are not even the right kind of value
    /// (only a hand-made request sends an unknown slug).
    pub fn from_form(form: NicheStyleForm) -> Result<NicheStyle, Vec<NicheStyleFieldError>> {
        let visual_style = VisualStyle::from_slug(&form.visual_style);
        let caption_style = CaptionStyle::from_slug(&form.caption_style);
        let visual_source = VisualSource::from_slug(&form.visual_source);
        let coded_look = look_from_form(form.coded_look.clone());
        let (Some(visual_style), Some(caption_style), Some(visual_source), Some(coded_look)) =
            (visual_style, caption_style, visual_source, coded_look)
        else {
            let mut errors = Vec::new();
            if visual_source.is_none() {
                errors.push(NicheStyleFieldError::VisualSource);
            }
            if look_from_form(form.coded_look).is_none() {
                errors.push(NicheStyleFieldError::CodedLook);
            }
            if visual_style.is_none() {
                errors.push(NicheStyleFieldError::VisualStyle);
            }
            if caption_style.is_none() {
                errors.push(NicheStyleFieldError::CaptionStyle);
            }
            return Err(errors);
        };
        let music_folder = form.music_folder.trim();
        let video_model = form.video_model.trim();
        Ok(NicheStyle {
            visual_style,
            image_model: form.image_model,
            narrator_voice: form
                .narrator_voice
                .filter(|voice| !voice.id.trim().is_empty())
                .map(|voice| NarratorVoice {
                    id: voice.id.trim().to_owned(),
                    name: voice.name.trim().to_owned(),
                }),
            captions: form.captions,
            caption_style,
            music_folder: (!music_folder.is_empty()).then(|| PathBuf::from(music_folder)),
            video_model: (!video_model.is_empty()).then(|| video_model.to_owned()),
            quality_check: QualityCheckSettings {
                enabled: form.quality_check,
                max_attempts: form.quality_check_attempts,
            },
            visual_source,
            coded_look,
        })
    }

    pub fn music_check(library: Result<MusicLibrary, MusicLibraryProblem>) -> MusicFolderCheck {
        match library {
            Ok(library) => MusicFolderCheck::Usable {
                track_count: library.track_count,
                moods: library
                    .moods
                    .into_iter()
                    .map(|mood| (mood.mood, mood.tracks))
                    .collect(),
            },
            Err(problem) => MusicFolderCheck::Unusable(music_problem(problem)),
        }
    }

    fn music_problem(problem: MusicLibraryProblem) -> MusicFolderProblem {
        match problem {
            MusicLibraryProblem::NotAbsolute => MusicFolderProblem::NotAbsolute,
            MusicLibraryProblem::NotFound => MusicFolderProblem::NotFound,
            MusicLibraryProblem::NotADirectory => MusicFolderProblem::NotADirectory,
            MusicLibraryProblem::Unreadable => MusicFolderProblem::Unreadable,
            MusicLibraryProblem::NoTracks => MusicFolderProblem::NoTracks,
        }
    }

    pub fn field_error(problem: NicheStyleProblem) -> NicheStyleFieldError {
        match problem {
            NicheStyleProblem::UnknownImageModel => NicheStyleFieldError::ImageModel,
            NicheStyleProblem::UnknownVideoModel => NicheStyleFieldError::VideoModel,
            NicheStyleProblem::QualityCheckAttemptsOutOfRange => {
                NicheStyleFieldError::QualityCheckAttempts
            }
            NicheStyleProblem::MusicFolder(problem) => {
                NicheStyleFieldError::MusicFolder(music_problem(problem))
            }
            NicheStyleProblem::CodedLook(_) => NicheStyleFieldError::CodedLook,
        }
    }
}

/// Voice groups as [`crate::components::Select`] option groups: each
/// provider's voices under "ElevenLabs · Berbayar" / "Azure Speech · Gratis
/// F0"; a provider without voices to offer is a disabled heading saying why.
pub fn voice_option_groups(
    groups: &[VoiceGroupView],
    label: impl Fn(&VoiceOption) -> String,
) -> Vec<crate::components::OptionGroup> {
    groups
        .iter()
        .map(|group| match group.unavailable() {
            Some(reason) => crate::components::OptionGroup {
                label: reason,
                options: Vec::new(),
                disabled: true,
                ..crate::components::OptionGroup::default()
            },
            None => crate::components::OptionGroup {
                label: format!("{} · {}", group.provider.title(), group.provider.price()),
                options: group
                    .voices()
                    .iter()
                    .map(|voice| (voice.id.clone(), label(voice)))
                    .collect(),
                disabled: false,
                ..crate::components::OptionGroup::default()
            },
        })
        .collect()
}
