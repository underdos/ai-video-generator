//! The Storyboard Gate from the browser (S1-13, S3-03, S4-01): the server
//! functions that load a Production's Storyboard and answer the gate, and
//! the plain data they exchange. Studio decides; this module only
//! translates.

#[cfg(feature = "ssr")]
use crate::server::{internal, studio};

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The Storyboard Gate screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoryboardView {
    pub id: i64,
    pub idea: String,
    /// The Production waits at the Storyboard Gate.
    pub at_gate: bool,
    /// The pipeline strip: label and step state (`done`, `waiting`, ...).
    pub pipeline: Vec<(String, String)>,
    /// `9:16` or `16:9`: the shape of every still.
    pub aspect_ratio: String,
    /// The Character References strip; empty when no Character speaks.
    pub characters: Vec<CharacterReferenceView>,
    pub tiles: Vec<TileView>,
    /// Every voiced Line on one track, for *Putar semua*.
    pub voice_track_url: Option<String>,
    /// `0:58`
    pub voiced: String,
    /// `2 Motion · 3 Still`
    pub visual_summary: String,
    /// `$2.84`: what visual production will cost once approved.
    pub estimated_cost: String,
    /// `$0.04`: the Video Budget left after what was spent and the
    /// estimate; negative when over.
    pub budget_left: String,
    /// The estimate is over the Video Budget.
    pub over_budget: bool,
    /// `$0.04`: one still made again.
    pub still_price: String,
    /// The Niche has a video model, so Scenes can be Motion Clips.
    pub motion_clips_available: bool,
    /// Why some planned Motion Clips are Animated Stills.
    pub downgrade: Option<DowngradeView>,
    pub breakdown: BudgetBreakdownView,
    /// A coded Niche's Production: the gate shows a Scene Brief per Scene
    /// (`briefs`) instead of a still (`tiles`).
    pub coded: bool,
    /// The Coded Look's preset (S9-02 *Coded Look*), e.g. `Malam Tosca`.
    pub look_name: String,
    /// One per Scene of a coded Production; empty otherwise.
    pub briefs: Vec<BriefView>,
    /// Claude is writing all the Briefs again.
    pub briefs_rewriting: bool,
    /// Why the latest rewrite of the Briefs failed.
    pub briefs_error: Option<String>,
}

/// One Scene Brief card of the Storyboard Gate (S9-02 `Q300vc`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefView {
    pub scene_id: i64,
    pub number: u32,
    /// The Scene's title, a few words.
    pub title: String,
    /// `0:09`
    pub duration: String,
    pub audio_url: Option<String>,
    /// What is said in the Scene.
    pub line: String,
    /// The visual idea.
    pub idea: String,
    /// The on-screen words, one block each.
    pub blocks: Vec<String>,
    /// `Dolly in · tenang`
    pub camera: String,
    /// The Scene Kit parts, by name.
    pub parts: Vec<String>,
}

/// The Downgrade notice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DowngradeView {
    /// `2 Scene di-Downgrade otomatis ke Animated Still`
    pub title: String,
    /// `Perkiraan awal $4.92 melebihi Video Budget $3.00. Scene 2 dan 4 …`
    pub description: String,
}

/// *Perkiraan biaya Produksi*: what was spent and what the visuals will
/// cost, against the Video Budget.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BudgetBreakdownView {
    /// `$2.84 + $0.12 terpakai = $2.96 / $3.00`
    pub total: String,
    /// In bar order; the rest of the bar is the budget left.
    pub segments: Vec<BudgetSegment>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BudgetSegment {
    /// `Motion Clip 2× $2.40`
    pub label: String,
    pub part: BudgetPart,
    /// Share of the bar, 0–100.
    pub percent: f64,
}

/// What a budget segment is, for its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BudgetPart {
    Story,
    Voices,
    MotionClips,
    StillsAndMusic,
}

/// One Character Reference on the strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterReferenceView {
    pub name: String,
    /// The new Character's id, which *Ulangi referensi* sends; `None` for a
    /// Recurring Character, whose reference is locked.
    pub new_character: Option<i64>,
    pub image_url: Option<String>,
    /// A new reference is being made.
    pub regenerating: bool,
    /// Why the latest attempt failed.
    pub error: Option<String>,
}

/// How a Scene's visual is made, as its tile shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TileVisual {
    MotionClip,
    AnimatedStill,
    /// An Animated Still because of the Video Budget.
    Downgraded,
}

/// One Storyboard Tile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileView {
    pub scene_id: i64,
    pub number: u32,
    pub visual: TileVisual,
    /// `Motion Clip`, `Animated Still`, or `Still · di-Downgrade`.
    pub kind: String,
    /// `$1.20`: what the Scene's visual costs (its Motion Clip, or its
    /// still).
    pub cost: String,
    /// What switching to a Motion Clip would cost; `None` without a video
    /// model.
    pub motion_cost: Option<String>,
    /// `6.8s`
    pub duration: String,
    /// The Scene's visual description.
    pub caption: String,
    pub still_url: Option<String>,
    pub audio_url: Option<String>,
    pub regenerating: bool,
    pub feedback: Option<String>,
    /// Why the latest regeneration failed.
    pub error: Option<String>,
}

/// How the gate took an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GateAnswer {
    Accepted,
    /// The Production is not (or no longer) waiting at the gate.
    NotAtGate,
    /// A still or Character Reference is still being made again.
    Regenerating,
    /// No such Production, Scene, or Character.
    NotFound,
    /// The Niche has no video model, so no Scene can be a Motion Clip.
    NoVideoModel,
    /// The Production is not coded, so it has no Scene Briefs.
    NotCoded,
    /// The edited Brief breaks the Scene Kit's limits.
    BriefInvalid,
}

impl GateAnswer {
    /// What the Operator is told when the answer was not taken.
    pub fn message(self) -> Option<&'static str> {
        match self {
            GateAnswer::Accepted => None,
            GateAnswer::NotAtGate => Some("Produksi ini tidak sedang menunggu di Storyboard Gate."),
            GateAnswer::Regenerating => {
                Some("Tunggu sampai still dan Character Reference selesai dibuat ulang.")
            }
            GateAnswer::NotFound => Some("Scene, tokoh, atau Produksi ini tidak ditemukan."),
            GateAnswer::NotCoded => Some("Produksi ini tidak memakai Coded Scene."),
            GateAnswer::BriefInvalid => Some(
                "Brief harus punya ide visual dan 1–6 blok teks di layar, masing-masing maksimal 6 kata.",
            ),
            GateAnswer::NoVideoModel => {
                Some("Niche ini belum punya model video. Pilih model video di tab Gaya & Suara.")
            }
        }
    }
}

/// `POST /api/storyboard/load`. `None` when the Production `id` does not
/// exist.
#[server(endpoint = "storyboard/load")]
pub async fn load_storyboard(id: i64) -> Result<Option<StoryboardView>, ServerFnError> {
    let studio = studio()?;
    let Some(storyboard) = studio.storyboard(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let Some(production) = studio.production(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    Ok(Some(convert::view(storyboard, &production)))
}

/// *Ulangi*: `POST /api/storyboard/regenerate`. Makes the still of
/// `scene` again, with the Operator's optional `feedback`.
#[server(endpoint = "storyboard/regenerate")]
pub async fn regenerate_still(
    production: i64,
    scene: i64,
    feedback: String,
) -> Result<GateAnswer, ServerFnError> {
    let result = studio()?
        .regenerate_still(production.into(), scene.into(), Some(feedback))
        .await;
    convert::answer(result)
}

/// *Ulangi referensi*: `POST /api/storyboard/reference`. Makes the
/// Character Reference of the new Character `character` again; the stills
/// it is in follow.
#[server(endpoint = "storyboard/reference")]
pub async fn regenerate_reference(
    production: i64,
    character: i64,
) -> Result<GateAnswer, ServerFnError> {
    let result = studio()?
        .regenerate_new_character_reference(production.into(), character.into())
        .await;
    convert::answer(result)
}

/// *Jadikan Motion* / *Jadikan Still*: `POST /api/storyboard/visual-kind`.
/// Makes `scene` a Motion Clip (`motion`) or an Animated Still.
#[server(endpoint = "storyboard/visual-kind")]
pub async fn switch_visual_kind(
    production: i64,
    scene: i64,
    motion: bool,
) -> Result<GateAnswer, ServerFnError> {
    let kind = if motion {
        studio::VisualKind::MotionClip
    } else {
        studio::VisualKind::AnimatedStill
    };
    let result = studio()?
        .switch_visual_kind(production.into(), scene.into(), kind)
        .await;
    convert::answer(result)
}

/// *Simpan Brief*: `POST /api/storyboard/brief`. Edits the visual idea and
/// the on-screen words of the Scene Brief of `scene`, with no Claude call.
#[server(endpoint = "storyboard/brief", input = server_fn::codec::Json)]
pub async fn edit_scene_brief(
    production: i64,
    scene: i64,
    idea: String,
    blocks: Vec<String>,
) -> Result<GateAnswer, ServerFnError> {
    let result = studio()?
        .edit_scene_brief(production.into(), scene.into(), idea, blocks)
        .await;
    convert::answer(result)
}

/// *Tulis ulang semua Brief*: `POST /api/storyboard/rewrite-briefs`. Claude
/// writes every Scene Brief of the Production again.
#[server(endpoint = "storyboard/rewrite-briefs")]
pub async fn rewrite_scene_briefs(production: i64) -> Result<GateAnswer, ServerFnError> {
    let result = studio()?.rewrite_scene_briefs(production.into()).await;
    convert::answer(result)
}

/// *Setujui Storyboard*: `POST /api/storyboard/approve`.
#[server(endpoint = "storyboard/approve")]
pub async fn approve_storyboard(production: i64) -> Result<GateAnswer, ServerFnError> {
    let result = studio()?.approve_storyboard(production.into()).await;
    convert::answer(result)
}

/// Between Studio's Storyboard types and the browser's.
#[cfg(feature = "ssr")]
mod convert {
    use studio::{
        Capability, Cost, DowngradeNotice, Production, ReferenceKind, Storyboard,
        StoryboardCharacter, StoryboardGateError, StoryboardScene, Usd, VisualKind,
    };

    use super::{
        BriefView, BudgetBreakdownView, BudgetPart, BudgetSegment, CharacterReferenceView,
        DowngradeView, GateAnswer, ServerFnError, StoryboardView, TileView, TileVisual, internal,
    };
    use crate::productions::media_url;
    use crate::recurring_characters::reference_url;

    pub fn answer(result: Result<(), StoryboardGateError>) -> Result<GateAnswer, ServerFnError> {
        match result {
            Ok(()) => Ok(GateAnswer::Accepted),
            Err(StoryboardGateError::NotAtGate) => Ok(GateAnswer::NotAtGate),
            Err(StoryboardGateError::Regenerating) => Ok(GateAnswer::Regenerating),
            Err(StoryboardGateError::NoVideoModel) => Ok(GateAnswer::NoVideoModel),
            Err(StoryboardGateError::NotCoded) => Ok(GateAnswer::NotCoded),
            Err(StoryboardGateError::BriefInvalid(_)) => Ok(GateAnswer::BriefInvalid),
            Err(
                StoryboardGateError::ProductionNotFound
                | StoryboardGateError::SceneNotFound
                | StoryboardGateError::CharacterNotFound,
            ) => Ok(GateAnswer::NotFound),
            Err(StoryboardGateError::Studio(error)) => Err(internal(error)),
        }
    }

    fn character(production: i64, character: &StoryboardCharacter) -> CharacterReferenceView {
        let (new_character, image_url) = match character.kind {
            ReferenceKind::Recurring(id) => (
                None,
                character
                    .reference
                    .as_ref()
                    .map(|file| reference_url(id.get(), file)),
            ),
            ReferenceKind::New(id) => (
                Some(id.get()),
                character
                    .reference
                    .as_ref()
                    .map(|key| media_url(production, key)),
            ),
        };
        CharacterReferenceView {
            name: character.name.clone(),
            new_character,
            image_url,
            regenerating: character.regenerating,
            error: character.error.clone(),
        }
    }

    fn visual(scene: &StoryboardScene) -> TileVisual {
        match (scene.visual_kind, scene.downgraded) {
            (VisualKind::MotionClip, _) => TileVisual::MotionClip,
            (VisualKind::AnimatedStill, true) => TileVisual::Downgraded,
            (VisualKind::AnimatedStill, false) => TileVisual::AnimatedStill,
        }
    }

    fn kind_label(visual: TileVisual) -> &'static str {
        match visual {
            TileVisual::MotionClip => "Motion Clip",
            TileVisual::AnimatedStill => "Animated Still",
            TileVisual::Downgraded => "Still · di-Downgrade",
        }
    }

    /// `2 Motion · 3 Still`
    fn visual_summary(scenes: &[StoryboardScene]) -> String {
        let motion = scenes
            .iter()
            .filter(|scene| scene.visual_kind == VisualKind::MotionClip)
            .count();
        let stills = scenes.len() - motion;
        match (motion, stills) {
            (0, stills) => format!("{stills} Still"),
            (motion, 0) => format!("{motion} Motion"),
            (motion, stills) => format!("{motion} Motion · {stills} Still"),
        }
    }

    fn downgrade(notice: &DowngradeNotice, budget: Usd) -> DowngradeView {
        let numbers: Vec<String> = notice.scenes.iter().map(u32::to_string).collect();
        let list = match numbers.as_slice() {
            [one] => format!("Scene {one}"),
            [first, second] => format!("Scene {first} dan {second}"),
            [rest @ .., last] => format!("Scene {}, dan {last}", rest.join(", ")),
            [] => String::new(),
        };
        DowngradeView {
            title: format!(
                "{} Scene di-Downgrade otomatis ke Animated Still",
                notice.scenes.len()
            ),
            description: format!(
                "Perkiraan awal {} melebihi Video Budget {budget}. {list} (paling tidak penting \
                 secara naratif) diturunkan. Anda bisa menukar pilihan di bawah.",
                notice.first_estimate
            ),
        }
    }

    fn breakdown(storyboard: &Storyboard) -> BudgetBreakdownView {
        let spent_on = |capabilities: &[Capability]| -> Cost {
            storyboard
                .spent_by
                .iter()
                .filter(|(capability, _)| capabilities.contains(capability))
                .map(|(_, cost)| *cost)
                .sum()
        };
        let motion = storyboard
            .scenes
            .iter()
            .filter(|scene| scene.visual_kind == VisualKind::MotionClip)
            .count();
        let stills = storyboard.scenes.len() - motion;
        let budget = Cost::from(storyboard.video_budget);
        let total = storyboard.spent + storyboard.estimated_cost;
        let whole = budget.max(total).micros().max(1) as f64;
        let parts = [
            (
                BudgetPart::Story,
                "Story".to_owned(),
                spent_on(&[Capability::Writing, Capability::Research]),
            ),
            (
                BudgetPart::Voices,
                "Suara".to_owned(),
                spent_on(&[Capability::Speech, Capability::Alignment]),
            ),
            (
                BudgetPart::MotionClips,
                format!("Motion Clip {motion}×"),
                Cost::from_micros(
                    storyboard.estimated_cost.micros() - storyboard.music_cost.micros(),
                ) + spent_on(&[Capability::Video]),
            ),
            (
                BudgetPart::StillsAndMusic,
                format!("Still {stills}× + musik"),
                storyboard.music_cost
                    + spent_on(&[
                        Capability::Image,
                        Capability::Music,
                        Capability::SoundEffects,
                    ]),
            ),
        ];
        BudgetBreakdownView {
            total: format!(
                "{} + {} terpakai = {total} / {budget}",
                storyboard.estimated_cost, storyboard.spent
            ),
            segments: parts
                .into_iter()
                .map(|(part, label, cost)| BudgetSegment {
                    label: format!("{label} {cost}"),
                    part,
                    percent: cost.micros() as f64 * 100.0 / whole,
                })
                .collect(),
        }
    }
    /// `0:58`
    fn clock(duration: std::time::Duration) -> String {
        let seconds = (duration.as_millis() + 500) / 1000;
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }

    /// `6.8s`
    fn seconds(duration: std::time::Duration) -> String {
        format!("{:.1}s", duration.as_secs_f64())
    }

    /// `Dolly in · tenang`
    fn camera_label(
        camera: studio::CameraMove,
        energy: Option<studio::coded_look::CameraEnergy>,
    ) -> String {
        use studio::CameraMove;
        use studio::coded_look::CameraEnergy;
        let name = match camera {
            CameraMove::Push => "Dolly in",
            CameraMove::Pull => "Dolly out",
            CameraMove::Orbit => "Orbit",
            CameraMove::Rise => "Naik",
            CameraMove::Drift => "Melayang",
            CameraMove::Still => "Diam",
        };
        match energy {
            Some(CameraEnergy::Tenang) => format!("{name} · tenang"),
            Some(CameraEnergy::Sedang) => format!("{name} · sedang"),
            Some(CameraEnergy::Dinamis) => format!("{name} · dinamis"),
            None => name.to_owned(),
        }
    }

    fn part_name(part: studio::KitPart) -> &'static str {
        use studio::KitPart;
        match part {
            KitPart::Particles => "particles",
            KitPart::Shapes => "shapes",
            KitPart::Rings => "rings",
            KitPart::Figure => "figure",
        }
    }

    fn brief(
        production: i64,
        scene: &StoryboardScene,
        energy: Option<studio::coded_look::CameraEnergy>,
    ) -> Option<BriefView> {
        let brief = scene.brief.as_ref()?;
        Some(BriefView {
            scene_id: scene.id.get(),
            number: scene.number,
            title: scene.title.clone(),
            duration: clock(scene.duration),
            audio_url: scene.audio.as_ref().map(|key| media_url(production, key)),
            line: scene.lines.join(" "),
            idea: brief.idea.clone(),
            blocks: brief.blocks.clone(),
            camera: camera_label(brief.camera, energy),
            parts: brief
                .parts
                .iter()
                .map(|part| part_name(*part).to_owned())
                .collect(),
        })
    }

    pub fn view(storyboard: Storyboard, production: &Production) -> StoryboardView {
        let id = storyboard.production.get();
        let budget = Cost::from(storyboard.video_budget);
        let left = Cost::from_micros(
            budget.micros() - storyboard.spent.micros() - storyboard.estimated_cost.micros(),
        );
        let still_price = storyboard.still_price;
        let available = storyboard.motion_clips_available;
        StoryboardView {
            id,
            idea: storyboard.idea.clone(),
            at_gate: storyboard.at_gate,
            pipeline: crate::productions::pipeline_strip(production),
            aspect_ratio: production.format.aspect_ratio.to_string(),
            characters: storyboard
                .characters
                .iter()
                .map(|reference| character(id, reference))
                .collect(),
            tiles: storyboard
                .scenes
                .iter()
                .map(|scene| {
                    let visual = visual(scene);
                    TileView {
                        scene_id: scene.id.get(),
                        number: scene.number,
                        visual,
                        kind: kind_label(visual).to_owned(),
                        cost: match visual {
                            TileVisual::MotionClip => scene.motion_clip_cost,
                            TileVisual::AnimatedStill | TileVisual::Downgraded => still_price,
                        }
                        .to_string(),
                        motion_cost: available.then(|| scene.motion_clip_cost.to_string()),
                        duration: seconds(scene.duration),
                        caption: scene.visual_description.clone(),
                        still_url: scene.still.as_ref().map(|key| media_url(id, key)),
                        audio_url: scene.audio.as_ref().map(|key| media_url(id, key)),
                        regenerating: scene.regenerating,
                        feedback: scene.feedback.clone(),
                        error: scene.regenerate_error.clone(),
                    }
                })
                .collect(),
            voice_track_url: storyboard
                .voice_track
                .as_ref()
                .map(|key| media_url(id, key)),
            voiced: clock(storyboard.voiced),
            visual_summary: visual_summary(&storyboard.scenes),
            estimated_cost: storyboard.estimated_cost.to_string(),
            budget_left: left.to_string(),
            over_budget: left.micros() < 0,
            still_price: still_price.to_string(),
            motion_clips_available: available,
            downgrade: storyboard
                .downgrade
                .as_ref()
                .map(|notice| downgrade(notice, storyboard.video_budget)),
            breakdown: breakdown(&storyboard),
            coded: storyboard.coded,
            look_name: storyboard.look_name.clone().unwrap_or_default(),
            briefs: storyboard
                .scenes
                .iter()
                .filter_map(|scene| brief(id, scene, storyboard.camera_energy))
                .collect(),
            briefs_rewriting: storyboard.briefs_rewriting,
            briefs_error: storyboard.briefs_error.clone(),
        }
    }
}
