//! The Quality Check's prompt, verdict schema and answer parser, shared by
//! every adapter: Claude on the API ([`crate::claude::ClaudeQualityCheck`]),
//! Claude through the subscription CLI ([`crate::claude::ClaudeCli`]), and
//! LLM Custom ([`crate::openai_compat::OpenAiCompatModel`]). Each adapter
//! adds only how it sends the images and reads the answer, so every
//! language model judges a visual the same way.

use serde_json::{Value, json};

use super::{QualityRequest, QualitySubject, Verdict};

/// The verdict schema's name, where the API names it (OpenAI-compatible
/// servers do).
pub(crate) const NAME: &str = "verdict";

pub(crate) const SYSTEM: &str = "You are the Quality Check of a faceless short-video studio. You judge one \
generated Scene visual: does it show what its visual description asks for, and is it free of \
visible defects? Defects are things a viewer would notice: malformed hands or fingers, extra or \
missing limbs, distorted or melted faces, garbled, mirrored, or nonsense text, broken anatomy, \
obvious artifacts, or (for a video) subjects morphing or flickering between frames. Style choices \
and small imperfections are not defects. Pass the visual unless it clearly fails. Write the \
summary and each defect in Bahasa Indonesia, short (a few words each), for the Operator.";

/// Where the model finds the images the prompt talks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Images {
    /// In the same message, before the text (the APIs).
    Above,
    /// In files listed before the text, for the model to read (the Claude
    /// CLI).
    Listed,
}

impl Images {
    fn word(self) -> &'static str {
        match self {
            Images::Above => "above",
            Images::Listed => "listed",
        }
    }
}

/// The text that follows the images.
pub(crate) fn prompt(request: &QualityRequest, images: Images) -> String {
    let at = images.word();
    let subject = match request.subject {
        QualitySubject::Still => {
            format!("The image {at} is the Scene's still; it is shown with a slow camera move.")
        }
        QualitySubject::MotionClip => format!(
            "The {} images {at} are frames of the Scene's Motion Clip, in playing order.",
            request.frames.len()
        ),
    };
    let style = request.style.trim();
    let style = if style.is_empty() {
        String::new()
    } else {
        format!("\nVisual style: {style}")
    };
    format!(
        "{subject}\n\nVisual description: {}{style}\n\nJudge it. `passed` is false when it \
         does not match the description or has a visible defect; list each in `defects`.",
        request.visual_description.trim()
    )
}

pub(crate) fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "passed": { "type": "boolean" },
            "summary": { "type": "string" },
            "defects": { "type": "array", "items": { "type": "string" } },
        },
        "required": ["passed", "summary", "defects"],
        "additionalProperties": false,
    })
}

/// An answer that is JSON but not a verdict (no `passed`). Each adapter
/// words the error its own way; it is always worth asking again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Malformed;

/// The verdict in an answer that follows [`schema`]. A failed verdict
/// always says why.
pub(crate) fn parse(value: &Value) -> Result<Verdict, Malformed> {
    let passed = value
        .get("passed")
        .and_then(Value::as_bool)
        .ok_or(Malformed)?;
    let summary = value
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned();
    let defects: Vec<String> = value
        .get("defects")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|defect| !defect.is_empty())
        .map(str::to_owned)
        .collect();
    let defects = if !passed && defects.is_empty() {
        vec![if summary.is_empty() {
            "tidak cocok dengan deskripsi".to_owned()
        } else {
            summary.clone()
        }]
    } else {
        defects
    };
    Ok(Verdict {
        passed,
        summary,
        defects,
    })
}
