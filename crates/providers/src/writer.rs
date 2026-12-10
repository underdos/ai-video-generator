//! Writing with a language model (Claude, or LLM Custom): the Story, its
//! automatic check, and the Publish Kit.
//!
//! The real adapters ([`crate::claude::ClaudeWriter`], and
//! [`crate::openai_compat::OpenAiCompatModel`] for LLM Custom) turn a brief
//! into a prompt and parse the answer back into these plain types, with the
//! prompts and schemas they share in `prompts`; the pipeline never sees
//! prompt wording.

use std::sync::Arc;

use crate::language_models::LanguageModel;
use crate::research::{IdeaBrief, IdeaDraft};
use crate::{Billed, BoxFuture, ProviderError};

pub(crate) mod prompts;

/// Writes Stories and Publish Kits.
pub trait Writer: Send + Sync + 'static {
    /// Writes a Story for one Idea, or revises one when the brief carries a
    /// [`StoryRevision`].
    fn write_story<'a>(
        &'a self,
        brief: &'a StoryBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>>;

    /// Re-checks a finished Story against the Content Rules and lists its
    /// factual claims, before the Story Gate.
    fn check_story<'a>(
        &'a self,
        brief: &'a StoryCheckBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryCheck>, ProviderError>>;

    /// Trims or extends a voiced Story to about `brief.word_target` words,
    /// so that it fits the Format's duration once voiced again (the
    /// duration-fit loop, ADR-0004). Scenes keep their order; Lines that
    /// need no change must come back word for word, because only changed
    /// Lines are voiced again.
    fn fit_story<'a>(
        &'a self,
        brief: &'a FitBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>>;

    /// Writes the title, description, and hashtags of a Final Video.
    fn write_publish_kit<'a>(
        &'a self,
        brief: &'a PublishKitBrief,
    ) -> BoxFuture<'a, Result<Billed<PublishKitDraft>, ProviderError>>;

    /// Turns trend research into `brief.count` Ideas, each scored for trend
    /// strength, Niche fit, and Novelty against the Niche's past videos,
    /// with its Trend Evidence.
    fn propose_ideas<'a>(
        &'a self,
        brief: &'a IdeaBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<IdeaDraft>>, ProviderError>>;

    /// Writes a Scene Brief for every Scene of a coded Production, all in
    /// one call so the Scenes flow into each other (spec #75). Returns one
    /// draft per Scene, in the Scenes' order; an answer with another number
    /// of drafts, a block of more than `brief.max_words` words, or a camera
    /// move or Scene Kit part the brief does not list is retryable.
    fn write_scene_briefs<'a>(
        &'a self,
        brief: &'a SceneBriefsBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<SceneBriefDraft>>, ProviderError>>;

    /// Writes one Coded Scene's HTML from its Scene Brief (spec #75,
    /// ADR-0009). Claude only: LLM Custom refuses it (ADR-0008). The answer
    /// has HTML in it, or the call is retryable.
    fn write_scene_code<'a>(
        &'a self,
        brief: &'a SceneCodeBrief,
    ) -> BoxFuture<'a, Result<Billed<SceneCode>, ProviderError>>;

    /// Fixes (a Quality Check verdict) or revises (the Operator's
    /// instruction) a Coded Scene: a stateless call that carries the
    /// current HTML, never a resumed session. Claude only.
    fn fix_scene_code<'a>(
        &'a self,
        fix: &'a SceneCodeFix,
    ) -> BoxFuture<'a, Result<Billed<SceneCode>, ProviderError>>;

    /// The adapter that writes on `model`, when this writer routes between
    /// language models ([`crate::language_models::LanguageModels`]): the
    /// caller that resolved the choice sends the call there. `None` for a
    /// writer that is one model.
    fn on_model(&self, model: LanguageModel) -> Option<Arc<dyn Writer>> {
        let _ = model;
        None
    }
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
    /// The Niche's Recurring Characters, whom the Story may cast by name
    /// next to the Narrator and any new Characters it invents.
    pub characters: Vec<CharacterBrief>,
    /// Whether the Niche has Sound Effects on: only then does the writer
    /// mark Sound Effect moments in the Scenes.
    pub sound_effects: bool,
    /// Set when the Operator asked for a revision of an earlier Story.
    pub revision: Option<StoryRevision>,
}

/// A Recurring Character the writer may cast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterBrief {
    /// The name its Lines must carry, exactly.
    pub name: String,
    /// How it looks.
    pub look: String,
    /// Its part in the channel's Stories; may be empty.
    pub role: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeatBrief {
    pub name: String,
    pub description: String,
    pub optional: bool,
}

/// A revision the Operator asked for at the Story Gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryRevision {
    /// The Story as it stands, the Operator's own edits included.
    pub previous: StoryDraft,
    /// What the Operator wants changed, in their words.
    pub feedback: String,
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
    /// The Story Template beat the Scene plays, by its name in the brief.
    pub beat: Option<String>,
    /// A few words naming the Scene, e.g. `Jembatan kosong`.
    pub title: String,
    /// What the Scene shows, as guidance for its still.
    pub visual_description: String,
    pub lines: Vec<LineDraft>,
    /// The Sound Effect moments the Scene calls for; often none.
    pub sound_effects: Vec<SoundEffectDraft>,
}

/// A Sound Effect moment the writer marked in a Scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoundEffectDraft {
    /// What it sounds like, a few words, e.g. `Pintu besi berderit`.
    pub description: String,
    /// The Line of the Scene it plays with (0 = the first).
    pub line: u32,
    /// The word of that Line it lands on; `None` plays it as the Line
    /// starts.
    pub word: Option<String>,
    /// How long it lasts, in milliseconds.
    pub duration_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineDraft {
    /// `None` for the Narrator, else the Character's name.
    pub character: Option<String>,
    pub text: String,
    /// How to say the Line (tone, emphasis, pauses), in the Story's
    /// language and at most [`DELIVERY_NOTE_MAX_CHARS`] characters. It
    /// guides the Operator when recording; speech never reads it.
    pub delivery: Option<String>,
}

/// How long a delivery note may run, in characters.
pub const DELIVERY_NOTE_MAX_CHARS: usize = 120;

/// `note` as a delivery note: whitespace collapsed, `None` when empty, and
/// cut at a word with `…` when longer than [`DELIVERY_NOTE_MAX_CHARS`].
pub fn delivery_note(note: &str) -> Option<String> {
    let note = note.split_whitespace().collect::<Vec<_>>().join(" ");
    if note.is_empty() {
        return None;
    }
    if note.chars().count() <= DELIVERY_NOTE_MAX_CHARS {
        return Some(note);
    }
    // Room for the ellipsis.
    let head: String = note.chars().take(DELIVERY_NOTE_MAX_CHARS - 1).collect();
    let cut = match head.rfind(' ') {
        Some(space) if space > 0 => &head[..space],
        _ => head.as_str(),
    };
    let cut = cut.trim_end_matches(|c: char| c.is_ascii_punctuation() || c.is_whitespace());
    Some(format!("{cut}…"))
}

/// A finished Story to check before the Story Gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryCheckBrief {
    /// ISO 639-1 code of the Story's language.
    pub language: String,
    pub story: StoryDraft,
    /// The Niche's avoid-list, on top of the fixed Content Rules.
    pub avoid: Vec<String>,
    /// Trend Evidence that may back factual claims (none for a manual Idea).
    pub evidence: Vec<String>,
}

/// What the check found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StoryCheck {
    /// Each breach of a Content Rule, described for the Operator. Empty when
    /// the Story obeys them all.
    pub rule_violations: Vec<String>,
    /// Statements the Story presents as real-world fact.
    pub factual_claims: Vec<FactualClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactualClaim {
    pub claim: String,
    /// Whether the Trend Evidence backs it.
    pub supported: bool,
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

/// Everything the writer needs to plan the Coded Scenes of a Production:
/// its Story, the Coded Look, the Niche's assets, and what the Scene Kit
/// offers (so the plan names only parts that exist).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneBriefsBrief {
    /// The Production's Idea.
    pub idea: String,
    pub story_title: String,
    /// ISO 639-1 code of the Story's language, which the on-screen words
    /// are written in.
    pub language: String,
    /// The Niche's avoid-list.
    pub avoid: Vec<String>,
    /// In Story order.
    pub scenes: Vec<BriefScene>,
    /// The Niche's Coded Look in words: palette, font, background style and
    /// camera energy.
    pub look: String,
    /// The Niche's uploaded assets, which a Brief may use.
    pub assets: Vec<BriefAsset>,
    /// The camera moves the Scene Kit has, by name.
    pub cameras: Vec<String>,
    /// The Scene Kit parts a Brief may name.
    pub parts: Vec<BriefPart>,
    /// The most blocks of on-screen words a Scene shows.
    pub max_blocks: usize,
    /// The most words in one block.
    pub max_words: usize,
}

/// A Scene of the Story, as the Brief writer reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BriefScene {
    /// A few words naming the Scene.
    pub title: String,
    /// What the Story says the Scene shows.
    pub visual_description: String,
    /// How long the Scene lasts: its voiced length.
    pub duration_ms: u32,
    /// `(speaker, text)` of each Line; the speaker is `None` for the
    /// Narrator.
    pub lines: Vec<(Option<String>, String)>,
}

/// A Scene Kit part and what it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BriefPart {
    pub name: String,
    pub description: String,
}

/// An asset of the Niche (logo, image, 3D model) with the Operator's
/// description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BriefAsset {
    pub name: String,
    /// `logo`, `image`, `model`.
    pub kind: String,
    pub description: String,
}

/// A Scene Brief as the writer returned it, checked against the brief's
/// limits: every name is one the brief listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneBriefDraft {
    /// What the Scene shows and how it moves.
    pub idea: String,
    /// The on-screen words, one phrase per block.
    pub blocks: Vec<String>,
    /// One of the brief's camera moves.
    pub camera: String,
    /// Names of the brief's Scene Kit parts.
    pub parts: Vec<String>,
    /// The Character shown in symbolic form, by name, when the Scene has
    /// one.
    pub character: Option<String>,
}

/// Everything Claude needs to write one Coded Scene.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneCodeBrief {
    /// What the Scene shows and how it moves.
    pub idea: String,
    /// The on-screen words, one phrase per block.
    pub blocks: Vec<String>,
    /// One camera move of the Scene Kit.
    pub camera: String,
    /// Names of the Scene Kit parts the Brief uses.
    pub parts: Vec<String>,
    /// The Character shown in symbolic form, by name.
    pub character: Option<String>,
    /// ISO 639-1 code of the on-screen words' language.
    pub language: String,
    /// The Scene's length: its voiced length, exactly (ADR-0004).
    pub duration_seconds: f64,
    /// The Format's frame size.
    pub width: u32,
    pub height: u32,
    /// The Niche's Coded Look in words.
    pub look: String,
    /// The Production's style module (JS text) every Scene imports.
    pub style_module: String,
    /// The Scene Kit's API reference.
    pub kit_reference: String,
    /// The Niche's uploaded assets the Scene may use.
    pub assets: Vec<BriefAsset>,
}

/// The HTML of a Coded Scene, and Claude's note on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneCode {
    pub html: String,
    pub notes: String,
}

/// What a Coded Scene needs changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneFeedback {
    /// Why the Scene failed its check, one problem per entry (the Quality
    /// Check's verdict, page errors, lint findings).
    Defects(Vec<String>),
    /// The Operator's instruction for a revision.
    Instruction(String),
}

/// A Coded Scene to fix or revise.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneCodeFix {
    pub brief: SceneCodeBrief,
    /// The Scene as it is now.
    pub html: String,
    pub feedback: SceneFeedback,
}
