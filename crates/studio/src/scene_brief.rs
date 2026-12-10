//! The **Scene Brief** of a coded Production (GLOSSARY): the plan of one
//! Coded Scene, written at the Storyboard step and stored per Scene: the
//! visual idea, the on-screen words (blocks of at most 6 words), the camera
//! movement, and the Scene Kit parts it uses.
//!
//! A Dry Run's Briefs come from [`dry_run_briefs`], a stand-in built from
//! the Story with no Claude call. Otherwise Claude writes all of a
//! Production's Briefs in one call ([`briefs_request`] asks, [`from_drafts`]
//! reads the answer); the Operator edits the words of one Brief at the
//! Storyboard Gate ([`checked_words`]) or has all of them written again.

use providers::writer::{
    BriefAsset, BriefPart, BriefScene, SceneBriefDraft, SceneBriefsBrief, SceneCodeBrief,
};
use renderer::look::CodedLook;
pub use renderer::templates::{CameraMove, KitPart};
use renderer::templates::{Character, FigureKind, MAX_BLOCKS, MAX_WORDS, SceneFill};
use serde::{Deserialize, Serialize};

/// The plan of one Coded Scene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneBrief {
    /// What the Scene shows, in a sentence.
    pub idea: String,
    /// The on-screen words, one phrase per block, shown one after another.
    pub blocks: Vec<String>,
    pub camera: CameraMove,
    pub parts: Vec<KitPart>,
    /// The Character shown in symbolic form, when a Character is in the
    /// Scene (a coded Niche has no Character Reference).
    pub character: Option<Character>,
}

impl SceneBrief {
    /// The Brief with its words held to the Scene Kit's limits: blocks of
    /// at most 6 words, at most 6 blocks, none empty.
    #[must_use]
    pub fn normalized(self) -> Self {
        let blocks = self
            .blocks
            .iter()
            .map(|block| {
                block
                    .split_whitespace()
                    .take(MAX_WORDS)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|block| !block.is_empty())
            .take(MAX_BLOCKS)
            .collect();
        Self { blocks, ..self }
    }

    /// What a Scene Kit template needs to make the Scene `seconds` long.
    pub fn fill(&self, seconds: f64) -> SceneFill {
        SceneFill {
            blocks: self.blocks.clone(),
            camera: self.camera,
            parts: self.parts.clone(),
            duration: seconds,
            character: self.character.clone(),
        }
    }
}

/// Why the Operator's edit of a Brief was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BriefProblem {
    #[error("the visual idea is empty")]
    NoIdea,
    #[error("a Scene needs at least one block of on-screen words")]
    NoWords,
    #[error("a Scene shows at most {MAX_BLOCKS} blocks of words")]
    TooManyBlocks,
    #[error("a block has at most {MAX_WORDS} words")]
    BlockTooLong,
}

/// An edited Brief's idea and words, tidied (white space collapsed, empty
/// blocks dropped) and checked against the Scene Kit's limits: an idea, 1 to
/// [`MAX_BLOCKS`] blocks, each of at most [`MAX_WORDS`] words.
pub(crate) fn checked_words(
    idea: &str,
    blocks: &[String],
) -> Result<(String, Vec<String>), BriefProblem> {
    let idea = idea.split_whitespace().collect::<Vec<_>>().join(" ");
    if idea.is_empty() {
        return Err(BriefProblem::NoIdea);
    }
    let blocks: Vec<String> = blocks
        .iter()
        .map(|block| block.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|block| !block.is_empty())
        .collect();
    if blocks.is_empty() {
        return Err(BriefProblem::NoWords);
    }
    if blocks.len() > MAX_BLOCKS {
        return Err(BriefProblem::TooManyBlocks);
    }
    if blocks
        .iter()
        .any(|block| block.split_whitespace().count() > MAX_WORDS)
    {
        return Err(BriefProblem::BlockTooLong);
    }
    Ok((idea, blocks))
}

/// A part of the Scene Kit in words, for the Brief writer.
fn describe(part: KitPart) -> &'static str {
    match part {
        KitPart::Particles => "a field of drifting particles in the Look's colours",
        KitPart::Shapes => "floating low-poly shapes that rotate slowly",
        KitPart::Rings => "glowing rings that pulse and expand",
        KitPart::Figure => "a symbolic low-poly figure of a Character, with the name above it",
    }
}

fn slug<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The Look in words, for the Brief writer: colours, font, background style
/// and camera energy.
pub(crate) fn look_description(look: &CodedLook) -> String {
    let palette = &look.palette;
    format!(
        "- palette: background {}, primary {}, accent {}, text {}\n- font: {}\n- background: {}\n\
         - camera energy: {}",
        palette.background,
        palette.primary,
        palette.accent,
        palette.text,
        slug(&look.font),
        slug(&look.background),
        slug(&look.energy),
    )
}

/// What the Brief writer is asked: the Story as it stands (every Scene with
/// its voiced length), the Look, the Niche's assets, and what the Scene Kit
/// offers.
pub(crate) fn briefs_request(
    idea: &str,
    story_title: &str,
    language: &str,
    avoid: &[String],
    scenes: &[StoryScene],
    look: &CodedLook,
    assets: Vec<BriefAsset>,
) -> SceneBriefsBrief {
    SceneBriefsBrief {
        idea: idea.to_owned(),
        story_title: story_title.to_owned(),
        language: language.to_owned(),
        avoid: avoid.to_vec(),
        scenes: scenes
            .iter()
            .map(|scene| BriefScene {
                title: scene.title.clone(),
                visual_description: scene.visual_description.clone(),
                duration_ms: scene.duration_ms,
                lines: scene.lines.clone(),
            })
            .collect(),
        look: look_description(look),
        assets,
        cameras: CameraMove::ALL.iter().map(slug).collect(),
        parts: KitPart::ALL
            .iter()
            .map(|part| BriefPart {
                name: slug(part),
                description: describe(*part).to_owned(),
            })
            .collect(),
        max_blocks: MAX_BLOCKS,
        max_words: MAX_WORDS,
    }
}

/// What Claude is asked to write one Coded Scene from `brief`: the Scene's
/// length (its voiced length), the Format's frame size, the Look, the
/// style module every Scene of the Production imports, the Scene Kit's
/// API reference, and the Niche's assets.
pub(crate) fn code_request(
    brief: &SceneBrief,
    seconds: f64,
    size: (u32, u32),
    language: &str,
    look: &CodedLook,
    assets: Vec<BriefAsset>,
) -> SceneCodeBrief {
    SceneCodeBrief {
        idea: brief.idea.clone(),
        blocks: brief.blocks.clone(),
        camera: slug(&brief.camera),
        parts: brief.parts.iter().map(slug).collect(),
        character: brief.character.as_ref().map(|c| c.name.clone()),
        language: language.to_owned(),
        duration_seconds: seconds,
        width: size.0,
        height: size.1,
        look: look_description(look),
        style_module: renderer::look::style_module(look),
        kit_reference: renderer::kit::API_REFERENCE.to_owned(),
        assets,
    }
}

/// What the Quality Check is told the Scene should show: the Brief's idea,
/// its words and its camera move.
pub(crate) fn quality_description(brief: &SceneBrief) -> String {
    format!(
        "{}\nOn-screen words, one after another: {}\nCamera move: {}",
        brief.idea.trim(),
        brief.blocks.join(" / "),
        slug(&brief.camera),
    )
}

/// The Briefs of the writer's answer: its names read as the kit's camera
/// moves and parts, and a Character it named drawn as a figure in the
/// Look's primary colour.
pub(crate) fn from_drafts(drafts: &[SceneBriefDraft], look: &CodedLook) -> Vec<SceneBrief> {
    fn read<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
        serde_json::from_value(serde_json::Value::String(name.to_owned())).ok()
    }
    drafts
        .iter()
        .map(|draft| {
            SceneBrief {
                idea: draft.idea.clone(),
                blocks: draft.blocks.clone(),
                camera: read(&draft.camera).unwrap_or(CameraMove::Still),
                parts: draft.parts.iter().filter_map(|part| read(part)).collect(),
                character: draft.character.as_ref().map(|name| Character {
                    kind: FigureKind::Figure,
                    name: name.clone(),
                    color: look.palette.primary.clone(),
                }),
            }
            .normalized()
        })
        .collect()
}

/// What the Brief writers read of a Scene of the Story.
#[derive(Debug, Clone)]
pub(crate) struct StoryScene {
    pub title: String,
    /// The Scene's voiced length.
    pub duration_ms: u32,
    pub visual_description: String,
    /// Each Line's `(speaker, text)`; the speaker is `None` for the
    /// Narrator.
    pub lines: Vec<(Option<String>, String)>,
}

const CAMERAS: [CameraMove; 5] = [
    CameraMove::Push,
    CameraMove::Orbit,
    CameraMove::Rise,
    CameraMove::Drift,
    CameraMove::Pull,
];

/// Words per on-screen block in the stand-in's Briefs.
const BLOCK_WORDS: usize = 4;
/// Blocks per Scene in the stand-in's Briefs.
const BLOCKS: usize = 3;

/// A Brief per Scene, built from the Story without Claude: the visual
/// description as the idea, the opening words of the Scene's Lines as the
/// on-screen blocks, camera moves in turn, and the Scene Kit parts in turn
/// (a Scene with a Character in it shows that Character).
pub(crate) fn dry_run_briefs(scenes: &[StoryScene], look: &CodedLook) -> Vec<SceneBrief> {
    scenes
        .iter()
        .enumerate()
        .map(|(index, scene)| {
            let words: Vec<&str> = scene
                .lines
                .iter()
                .flat_map(|(_, text)| text.split_whitespace())
                .collect();
            let mut blocks: Vec<String> = words
                .chunks(BLOCK_WORDS)
                .take(BLOCKS)
                .map(|chunk| chunk.join(" "))
                .collect();
            if blocks.is_empty() {
                blocks.push(format!("Scene {}", index + 1));
            }
            let speaker = scene
                .lines
                .iter()
                .find_map(|(speaker, _)| speaker.as_ref())
                .filter(|name| !name.trim().is_empty());
            let (parts, character) = match speaker {
                Some(name) => (
                    vec![KitPart::Figure, KitPart::Particles],
                    Some(Character {
                        kind: FigureKind::Figure,
                        name: name.clone(),
                        color: look.palette.primary.clone(),
                    }),
                ),
                None => (
                    match index % 3 {
                        0 => Vec::new(),
                        1 => vec![KitPart::Particles, KitPart::Shapes],
                        _ => vec![KitPart::Rings],
                    },
                    None,
                ),
            };
            SceneBrief {
                idea: scene.visual_description.clone(),
                blocks,
                camera: CAMERAS[index % CAMERAS.len()],
                parts,
                character,
            }
            .normalized()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look() -> CodedLook {
        crate::niche_style::default_coded_look()
    }

    fn scene(lines: &[(Option<&str>, &str)]) -> StoryScene {
        StoryScene {
            title: "Jembatan".into(),
            duration_ms: 9_000,
            visual_description: "Jembatan di malam hari".into(),
            lines: lines
                .iter()
                .map(|(speaker, text)| (speaker.map(str::to_owned), (*text).to_owned()))
                .collect(),
        }
    }

    #[test]
    fn the_stand_in_cuts_the_lines_into_short_blocks() {
        let scenes = [scene(&[(
            None,
            "Setiap malam jam sembilan sopir ojol itu menerima order dari jembatan yang sama \
             tanpa pernah bertemu penumpangnya sama sekali",
        )])];

        let briefs = dry_run_briefs(&scenes, &look());

        assert_eq!(briefs.len(), 1);
        assert_eq!(briefs[0].idea, "Jembatan di malam hari");
        assert_eq!(briefs[0].blocks.len(), 3);
        assert!(
            briefs[0]
                .blocks
                .iter()
                .all(|block| block.split_whitespace().count() <= 4)
        );
        assert_eq!(briefs[0].character, None);
    }

    #[test]
    fn a_scene_with_a_speaking_character_shows_that_character() {
        let scenes = [scene(&[
            (None, "Dia berhenti."),
            (Some("Budi"), "Siapa di sana?"),
        ])];

        let briefs = dry_run_briefs(&scenes, &look());

        assert_eq!(briefs[0].parts, [KitPart::Figure, KitPart::Particles]);
        let character = briefs[0].character.as_ref().expect("a Character");
        assert_eq!(character.name, "Budi");
        assert_eq!(character.color, look().palette.primary);
    }

    #[test]
    fn scenes_vary_their_camera_and_parts_and_a_silent_scene_still_has_words() {
        let scenes: Vec<StoryScene> = (0..4).map(|_| scene(&[])).collect();

        let briefs = dry_run_briefs(&scenes, &look());

        assert_eq!(briefs[0].blocks, ["Scene 1"]);
        assert_ne!(briefs[0].camera, briefs[1].camera);
        assert_ne!(briefs[0].parts, briefs[1].parts);
        assert_ne!(briefs[1].parts, briefs[2].parts);
    }

    #[test]
    fn the_writers_answer_becomes_briefs_in_the_kits_terms() {
        let draft = SceneBriefDraft {
            idea: "Kristal muncul".into(),
            blocks: vec!["SATU DUA".into()],
            camera: "orbit".into(),
            parts: vec!["rings".into(), "figure".into()],
            character: Some("Budi".into()),
        };

        let briefs = from_drafts(&[draft], &look());

        assert_eq!(briefs[0].camera, CameraMove::Orbit);
        assert_eq!(briefs[0].parts, [KitPart::Rings, KitPart::Figure]);
        let character = briefs[0].character.as_ref().expect("a Character");
        assert_eq!(character.name, "Budi");
        assert_eq!(character.color, look().palette.primary);
    }

    #[test]
    fn the_request_lists_what_the_kit_offers_and_the_looks_colours() {
        let scenes = [scene(&[(None, "Dia berhenti.")])];

        let request = briefs_request("Idea", "Judul", "id", &[], &scenes, &look(), Vec::new());

        assert_eq!(request.cameras.len(), CameraMove::ALL.len());
        assert!(request.cameras.contains(&"orbit".to_owned()));
        let parts: Vec<&str> = request
            .parts
            .iter()
            .map(|part| part.name.as_str())
            .collect();
        assert_eq!(parts, ["particles", "shapes", "rings", "figure"]);
        assert!(
            request.look.contains(&look().palette.primary),
            "{}",
            request.look
        );
        assert_eq!(request.scenes[0].duration_ms, 9_000);
    }

    #[test]
    fn edited_words_are_tidied_and_held_to_the_kits_limits() {
        let blocks = ["  satu   dua ".to_owned(), String::new()];
        assert_eq!(
            checked_words(" Ide  baru ", &blocks),
            Ok(("Ide baru".to_owned(), vec!["satu dua".to_owned()]))
        );
        assert_eq!(checked_words(" ", &blocks), Err(BriefProblem::NoIdea));
        assert_eq!(checked_words("Ide", &[]), Err(BriefProblem::NoWords));
        assert_eq!(
            checked_words("Ide", &["a b c d e f g".to_owned()]),
            Err(BriefProblem::BlockTooLong)
        );
        assert_eq!(
            checked_words("Ide", &vec!["a".to_owned(); 7]),
            Err(BriefProblem::TooManyBlocks)
        );
    }

    #[test]
    fn normalizing_holds_words_to_the_kits_limits() {
        let brief = SceneBrief {
            idea: String::new(),
            blocks: vec![
                "satu dua tiga empat lima enam tujuh delapan".into(),
                "  ".into(),
                "a".into(),
                "b".into(),
                "c".into(),
                "d".into(),
                "e".into(),
                "f".into(),
            ],
            camera: CameraMove::Still,
            parts: Vec::new(),
            character: None,
        }
        .normalized();

        assert_eq!(brief.blocks.len(), 6);
        assert_eq!(brief.blocks[0], "satu dua tiga empat lima enam");
    }
}
