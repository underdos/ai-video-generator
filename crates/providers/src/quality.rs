//! Vision Quality Check (Claude): judges whether a generated Scene visual
//! matches its visual description and is free of visible defects (broken
//! hands, garbled text, melted faces), US 74.
//!
//! A still is judged as it is; a Motion Clip by frames sampled from it.
//! The verdict's summary and defects are written for the Operator, in
//! Bahasa Indonesia.
//!
//! `claude::ClaudeQualityCheck` and, on LLM Custom,
//! `openai_compat::OpenAiCompatModel` are the real adapters, asking with
//! the same [`prompts`]; `stand_in::StandInQuality` is the scriptable
//! stand-in.

pub(crate) mod prompts;

use std::sync::Arc;

use crate::language_models::LanguageModel;
use crate::{Billed, BoxFuture, Media, ProviderError};

/// Quality Checks generated Scene visuals.
pub trait QualityChecker: Send + Sync + 'static {
    fn check<'a>(
        &'a self,
        request: &'a QualityRequest,
    ) -> BoxFuture<'a, Result<Billed<Verdict>, ProviderError>>;

    /// The adapter that judges on `model`, when this checker routes between
    /// language models, like [`crate::writer::Writer::on_model`].
    fn on_model(&self, model: LanguageModel) -> Option<Arc<dyn QualityChecker>> {
        let _ = model;
        None
    }
}

/// Which kind of Scene visual is judged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QualitySubject {
    /// A still, shown with slow camera motion (an Animated Still).
    Still,
    /// A Motion Clip, judged by frames sampled from it in playing order.
    MotionClip,
    /// A Coded Scene (spec #75), judged by 3 frames sampled from its
    /// animation at 25, 50 and 75 %, in playing order.
    CodedScene {
        /// What went wrong in the page while it was sampled (uncaught
        /// exceptions and `console.error`s), each once.
        page_errors: Vec<String>,
        /// What the lint found in its HTML. Any finding fails the Scene.
        lint: Vec<String>,
    },
}

/// One visual to judge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QualityRequest {
    pub subject: QualitySubject,
    /// What the Scene should show (a Coded Scene's Brief).
    pub visual_description: String,
    /// The Niche's visual style; may be empty.
    pub style: String,
    /// The still, or frames of the Motion Clip in playing order.
    pub frames: Vec<Media>,
}

impl QualityRequest {
    /// This request, refused when it has no frame: nothing to Quality
    /// Check.
    pub(crate) fn with_frames(&self) -> Result<&Self, ProviderError> {
        if self.frames.is_empty() {
            return Err(ProviderError::fatal("nothing to Quality Check: no image"));
        }
        Ok(self)
    }
}

/// What the Quality Check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    /// The visual matches its description and has no visible defect.
    pub passed: bool,
    /// One short line for the Operator, e.g. `Cocok dengan deskripsi ·
    /// tanpa cacat`.
    pub summary: String,
    /// Each visible defect or mismatch, short, e.g. `tangan cacat`; empty
    /// when it passed.
    pub defects: Vec<String>,
}
