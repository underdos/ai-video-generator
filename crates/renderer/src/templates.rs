//! Fixed Scenes built only from the Scene Kit, filled from a Scene Brief's
//! fields. A Dry Run of a coded Niche uses them instead of Claude, and the
//! **Title Card** (a Scene that Claude could not make work) is one of them.
//!
//! [`scene_html`] returns a complete Coded Scene that imports `kit` and the
//! Production's `style` module through its import map; the caller writes the
//! style module ([`crate::look::style_module`]) next to it as `style.js`.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::look::CodedLook;

/// Camera movement named in a Scene Brief; matches the kit's `CAMERA_MOVES`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CameraMove {
    Orbit,
    Push,
    Pull,
    Rise,
    Drift,
    Still,
}

impl CameraMove {
    /// Every camera move, in the order the kit lists them.
    pub const ALL: [CameraMove; 6] = [
        CameraMove::Orbit,
        CameraMove::Push,
        CameraMove::Pull,
        CameraMove::Rise,
        CameraMove::Drift,
        CameraMove::Still,
    ];
}

/// A Scene Kit part a Scene Brief may name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KitPart {
    Particles,
    Shapes,
    Rings,
    Figure,
}

impl KitPart {
    /// Every part a Scene Brief may name.
    pub const ALL: [KitPart; 4] = [
        KitPart::Particles,
        KitPart::Shapes,
        KitPart::Rings,
        KitPart::Figure,
    ];
}

/// How a Character is drawn (symbolic; a coded Niche has no Character Reference).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FigureKind {
    Figure,
    Silhouette,
    Icon,
    Name,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    pub kind: FigureKind,
    pub name: String,
    /// `#rrggbb`; anything else falls back to the Look's primary colour.
    pub color: String,
}

/// The fields of a Scene Brief (and the Scene's length) a template needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneFill {
    /// On-screen words, one phrase per block, shown one after another. A
    /// block keeps its first 6 words; at most 6 blocks are shown.
    pub blocks: Vec<String>,
    pub camera: CameraMove,
    pub parts: Vec<KitPart>,
    /// Seconds: the Scene's audio length.
    pub duration: f64,
    pub character: Option<Character>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template {
    /// The key words on a moving background.
    TitleCard,
    /// A headline, then keywords one by one, among the named parts.
    Keywords,
    /// A symbolic Character with its name, and the words.
    Figure,
}

impl Template {
    pub const ALL: [Template; 3] = [Template::TitleCard, Template::Keywords, Template::Figure];

    /// The template that fits a Brief: a Character part with a Character gets
    /// the Figure; several blocks or named parts get Keywords; the rest a
    /// Title Card.
    pub fn pick(fill: &SceneFill) -> Template {
        if fill.parts.contains(&KitPart::Figure) && fill.character.is_some() {
            Template::Figure
        } else if fill.blocks.len() > 1 || !fill.parts.is_empty() {
            Template::Keywords
        } else {
            Template::TitleCard
        }
    }
}

/// The most words in one on-screen block.
pub const MAX_WORDS: usize = 6;
/// The most blocks a Scene shows.
pub const MAX_BLOCKS: usize = 6;

/// `template` filled with `fill`, in `look`, importing `./style.js`.
pub fn scene_html(template: Template, fill: &SceneFill, look: &CodedLook) -> String {
    scene_html_with_style(template, fill, look, "./style.js")
}

/// As [`scene_html`], with the style module at `style_url` (the Look sample
/// serves it from a URL of its own).
pub fn scene_html_with_style(
    template: Template,
    fill: &SceneFill,
    look: &CodedLook,
    style_url: &str,
) -> String {
    let blocks: Vec<String> = fill
        .blocks
        .iter()
        .map(|b| {
            b.split_whitespace()
                .take(MAX_WORDS)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|b| !b.is_empty())
        .take(MAX_BLOCKS)
        .collect();
    let character = fill.character.as_ref().map(|c| {
        let valid = c.color.len() == 7
            && c.color.starts_with('#')
            && c.color[1..].chars().all(|d| d.is_ascii_hexdigit());
        json!({
            "kind": c.kind,
            "name": c.name.split_whitespace().take(3).collect::<Vec<_>>().join(" "),
            "color": if valid { c.color.as_str() } else { look.palette.primary.as_str() },
        })
    });
    let data = json!({
        "blocks": blocks,
        "camera": fill.camera,
        "parts": fill.parts,
        "character": character,
    });
    let duration = if fill.duration.is_finite() && fill.duration > 0.0 {
        fill.duration
    } else {
        5.0
    };
    let body = match template {
        Template::TitleCard => TITLE_CARD,
        Template::Keywords => KEYWORDS.as_str(),
        Template::Figure => FIGURE.as_str(),
    };
    format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8">
<link rel="stylesheet" href="./vendor/fonts.css">
<script type="importmap">{{"imports": {{"three": "./vendor/three.module.min.js", "kit": "./kit/kit.js", "style": {style}}}}}</script>
<script src="./vendor/gsap.min.js"></script>
</head><body>
<script type="module">
import * as kit from 'kit';
import {{ look }} from 'style';
const fill = {data};
window.DURATION = {duration};
{body}
window.seek = (t) => s.seek(t);
</script></body></html>
"#,
        style = script_json(&json!(style_url)),
        data = script_json(&data),
    )
}

/// JSON that is safe inside a `<script>` element.
fn script_json(value: &serde_json::Value) -> String {
    value
        .to_string()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

const TITLE_CARD: &str = "\
const s = kit.titleCard(look, { duration: window.DURATION, words: fill.blocks, camera: fill.camera });";

/// Shared by the Keywords and Figure templates: the named parts, then the
/// words in sequence (a headline high on the frame, the rest below it).
const SEQUENCE: &str = "\
for (const part of fill.parts) {
  if (part === 'particles') s.particles();
  if (part === 'shapes') s.shapes();
  if (part === 'rings') s.rings();
}
const D = window.DURATION;
const [head, ...rest] = fill.blocks;
const headEnd = rest.length ? Math.max(1.2, D * 0.35) : D - 0.5;
if (head) s.text(head, { at: 0.4, until: headEnd, top: 0.12, reveal: 'words' });
const slot = (D - 0.5 - headEnd) / Math.max(1, rest.length);
rest.forEach((words, i) => {
  const at = headEnd - 0.2 + i * slot;
  s.text(words, { at, until: i === rest.length - 1 ? D - 0.5 : at + slot, top: 0.3, size: 0.075, reveal: i % 2 ? 'pop' : 'rise' });
});";

const KEYWORDS_SETUP: &str = "\
const s = kit.stage(look, { duration: window.DURATION });
s.move(fill.camera);
if (!fill.parts.length) fill.parts.push('shapes');";

const FIGURE_SETUP: &str = "\
const s = kit.stage(look, { duration: window.DURATION });
s.move(fill.camera);
if (fill.character) s.character({ kind: fill.character.kind, name: fill.character.name, color: fill.character.color });";

// `const` strings cannot be concatenated, so the templates are built once.
use std::sync::LazyLock;
static KEYWORDS: LazyLock<String> = LazyLock::new(|| format!("{KEYWORDS_SETUP}\n{SEQUENCE}"));
static FIGURE: LazyLock<String> = LazyLock::new(|| format!("{FIGURE_SETUP}\n{SEQUENCE}"));
