//! The **Scene Brief** of a coded Production (GLOSSARY): the plan of one
//! Coded Scene, written at the Storyboard step and stored per Scene: the
//! visual idea, the on-screen words (blocks of at most 6 words), the camera
//! movement, and the Scene Kit parts it uses.
//!
//! Today's Briefs come from [`dry_run_briefs`], a stand-in built from the
//! Story, with no Claude call. The Claude call that writes them (ticket
//! #80) returns the same [`SceneBrief`]s.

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

/// What the stand-in reads of a Scene of the Story.
pub(crate) struct StoryScene {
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
