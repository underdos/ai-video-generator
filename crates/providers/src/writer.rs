//! Writing with a language model (Claude): the Story and the Publish Kit.
//!
//! The real adapter turns a brief into a prompt and parses the answer back
//! into these plain types; the pipeline never sees prompt wording.

use crate::{Billed, BoxFuture, ProviderError};

/// Writes Stories and Publish Kits.
pub trait Writer: Send + Sync + 'static {
    /// Writes a Story for one Idea.
    fn write_story<'a>(
        &'a self,
        brief: &'a StoryBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>>;

    /// Trims or extends a voiced Story to about `brief.word_target` words,
    /// so that it fits the Format's duration once voiced again (the
    /// duration-fit loop, ADR-0004). Scenes keep their order; Lines that
    /// need no change must come back word for word, because only changed
    /// Lines are voiced again.
    ///
    /// Writers that cannot do this refuse with a fatal error.
    fn fit_story<'a>(
        &'a self,
        brief: &'a FitBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        let _ = brief;
        Box::pin(std::future::ready(Err(ProviderError::fatal(
            "this writer cannot fit a Story to its duration",
        ))))
    }

    /// Writes the title, description, and hashtags of a Final Video.
    fn write_publish_kit<'a>(
        &'a self,
        brief: &'a PublishKitBrief,
    ) -> BoxFuture<'a, Result<Billed<PublishKitDraft>, ProviderError>>;
}

/// Everything the writer needs to write a Story.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryBrief {
    /// The Idea, as the Operator or research phrased it.
    pub idea: String,
    /// The Niche's content direction.
    pub content_direction: String,
    /// ISO 639-1 code of the Story's language (`id`, `en`).
    pub language: String,
    /// Target duration of the Format, in seconds.
    pub duration_seconds: u32,
    /// How many words the Story may have (the Word Budget).
    pub word_budget: u32,
    /// The Story Template's beats, in order: name and guidance.
    pub beats: Vec<BeatBrief>,
    /// Topics the Story must avoid (the Niche's avoid-list).
    pub avoid: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeatBrief {
    pub name: String,
    pub description: String,
    pub optional: bool,
}

/// A Story as the writer returned it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryDraft {
    pub title: String,
    /// One or two words for the Story's mood, which picks the music.
    pub mood: String,
    pub scenes: Vec<SceneDraft>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneDraft {
    /// What the Scene shows, as guidance for its still.
    pub visual_description: String,
    pub lines: Vec<LineDraft>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineDraft {
    /// `None` for the Narrator, else the Character's name.
    pub character: Option<String>,
    pub text: String,
}

/// A voiced Story that missed its target duration, and how many words it
/// should have instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FitBrief {
    /// The Story as it is now.
    pub story: StoryDraft,
    /// ISO 639-1 code of the Story's language.
    pub language: String,
    /// Target duration of the Format, in seconds.
    pub duration_seconds: u32,
    /// How long the Story is now, voiced, in milliseconds.
    pub voiced_ms: u32,
    /// How many words the Story should have to land on the target, at the
    /// pace it was voiced at.
    pub word_target: u32,
}

/// Everything the writer needs to write a Publish Kit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishKitBrief {
    pub idea: String,
    pub story_title: String,
    /// ISO 639-1 code.
    pub language: String,
    /// The Story's spoken text, in order.
    pub transcript: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishKitDraft {
    pub title: String,
    pub description: String,
    /// Without the leading `#`.
    pub hashtags: Vec<String>,
}
