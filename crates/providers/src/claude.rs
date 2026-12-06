//! Claude as the writer: the real [`Writer`] adapter, on the Anthropic
//! Messages API (`POST /v1/messages`), and Claude with web search as a trend
//! source ([`ClaudeWebSearch`]). [`ClaudeCli`] does the same through the
//! Operator's subscription and the Claude Code CLI (ADR-0007);
//! [`ClaudeBackends`] picks one of the two per call.
//!
//! Each call asks for JSON that matches a schema (structured outputs), so
//! the answer parses straight into the writer's plain types. The Story is
//! written by the strongest model; the Story check and the Publish Kit use a
//! cheaper one ([`ClaudeModels`]). A request a safety classifier declines
//! is re-run on a fallback model by the API itself (`fallbacks: "default"`).
//!
//! Cost comes from the token usage Claude reports, priced per model
//! ([`ModelPrice`]); a call answered by a fallback model is priced as that
//! model when its price is known.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use crate::keys::{ProviderEndpoints, reason, redact};
use crate::research::{Evidence, IdeaBrief, IdeaDraft, SignalKind};
use crate::writer::{
    FactualClaim, FitBrief, LineDraft, PublishKitBrief, PublishKitDraft, SceneDraft,
    SoundEffectDraft, StoryBrief, StoryCheck, StoryCheckBrief, StoryDraft, Writer, delivery_note,
};
use crate::{Billed, BoxFuture, Cost, KeyStore, Provider, ProviderError};

mod backends;
mod cli;
mod quality;
mod web_search;

pub use backends::{ClaudeBackend, ClaudeBackends};
pub use cli::{ClaudeCli, Now, TokenCheck, TokenChecker, reset_time};
pub use quality::ClaudeQualityCheck;
pub use web_search::ClaudeWebSearch;

/// The API version this adapter speaks.
const API_VERSION: &str = "2026-10-21";
/// Lets the API re-run a declined request on a fallback model.
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";
/// Room for the model's thinking plus the answer, without streaming.
const MAX_TOKENS: u32 = 16_000;
/// A Story with thinking can take minutes.
const TIMEOUT: Duration = Duration::from_secs(300);

/// What one model costs, in US dollars per million tokens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelPrice {
    pub model: String,
    pub input: Cost,
    pub output: Cost,
    /// Writing to the prompt cache (5-minute entries).
    pub cache_write: Cost,
    pub cache_read: Cost,
}

impl ModelPrice {
    fn new(model: &str, input_cents: i64, output_cents: i64, cache_read_micros: i64) -> Self {
        let input = Cost::from_cents(input_cents);
        Self {
            model: model.to_owned(),
            input,
            output: Cost::from_cents(output_cents),
            // 1.25 × the input price.
            cache_write: Cost::from_micros(input.micros() * 5 / 4),
            cache_read: Cost::from_micros(cache_read_micros),
        }
    }

    /// Claude Opus 5.5.
    pub fn opus() -> Self {
        Self::new("claude-opus-5-5", 400, 2_000, 200_000)
    }

    /// Claude Sonnet 5.5.
    pub fn sonnet() -> Self {
        Self::new("claude-sonnet-5-5", 200, 1_000, 100_000)
    }

    /// The price of a model a request may fall back to.
    fn known(model: &str) -> Option<Self> {
        [
            Self::opus(),
            Self::sonnet(),
            Self::new("claude-opus-5", 500, 2_500, 500_000),
            Self::new("claude-opus-4-8", 500, 2_500, 500_000),
            Self::new("claude-sonnet-5", 200, 1_000, 200_000),
            Self::new("claude-haiku-5-5", 10, 50, 10_000),
        ]
        .into_iter()
        .find(|price| price.model == model)
    }

    /// What `usage` (the response's `usage` object) costs at this price.
    fn cost(&self, usage: &Value) -> Cost {
        let tokens = |field: &str| usage.get(field).and_then(Value::as_i64).unwrap_or(0);
        let per_million = |tokens: i64, price: Cost| {
            let micros = i128::from(tokens) * i128::from(price.micros()) / 1_000_000;
            Cost::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
        };
        per_million(tokens("input_tokens"), self.input)
            + per_million(tokens("output_tokens"), self.output)
            + per_million(tokens("cache_creation_input_tokens"), self.cache_write)
            + per_million(tokens("cache_read_input_tokens"), self.cache_read)
    }
}

/// Which model does what, and its price.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeModels {
    /// Writes and revises Stories: the strongest model.
    pub story: ModelPrice,
    /// Checks Stories against the Content Rules.
    pub check: ModelPrice,
    /// Writes Publish Kits.
    pub publish_kit: ModelPrice,
    /// Turns trend research into scored Ideas.
    pub ideas: ModelPrice,
}

impl Default for ClaudeModels {
    fn default() -> Self {
        Self {
            story: ModelPrice::opus(),
            check: ModelPrice::sonnet(),
            publish_kit: ModelPrice::sonnet(),
            ideas: ModelPrice::opus(),
        }
    }
}

/// The real writer, on Claude.
#[derive(Clone)]
pub struct ClaudeWriter {
    client: reqwest::Client,
    base_url: String,
    keys: Arc<dyn KeyStore>,
    models: ClaudeModels,
}

impl std::fmt::Debug for ClaudeWriter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaudeWriter")
            .field("base_url", &self.base_url)
            .field("models", &self.models)
            .finish_non_exhaustive()
    }
}

/// One request: which model, how hard to think, what to say, and the JSON
/// schema of the answer.
struct Ask<'a> {
    price: &'a ModelPrice,
    effort: &'static str,
    system: String,
    prompt: String,
    schema: Value,
}

impl ClaudeWriter {
    /// A writer on the Anthropic API at `endpoints.anthropic`, using the
    /// Operator's key from `keys`.
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_default();
        Self {
            client,
            base_url: endpoints.anthropic.trim_end_matches('/').to_owned(),
            keys,
            models: ClaudeModels::default(),
        }
    }

    /// Uses `models` instead of the default ones.
    pub fn with_models(mut self, models: ClaudeModels) -> Self {
        self.models = models;
        self
    }

    /// Sends `ask` and returns the answer's JSON and what it cost.
    async fn ask(&self, ask: Ask<'_>) -> Result<Billed<Value>, ProviderError> {
        let body = json!({
            "model": ask.price.model,
            "max_tokens": MAX_TOKENS,
            "system": ask.system,
            "messages": [{ "role": "user", "content": ask.prompt }],
            "output_config": {
                "effort": ask.effort,
                "format": { "type": "json_schema", "schema": ask.schema },
            },
            "fallbacks": "default",
        });
        let answer = post_messages(&self.client, &self.base_url, self.keys.as_ref(), &body).await?;
        let cost = token_cost(&answer, ask.price);
        check_stop_reason(&answer)?;
        let json_text = answer
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|block| block.get("type").and_then(Value::as_str) == Some("text"))
            .and_then(|block| block.get("text"))
            .and_then(Value::as_str)
            .ok_or_else(|| ProviderError::retryable("Claude's answer has no text"))?;
        let value = serde_json::from_str(json_text)
            .map_err(|_| ProviderError::retryable("Claude's answer is not valid JSON"))?;
        Ok(Billed {
            value,
            provider: Provider::Anthropic,
            cost,
            estimate: None,
        })
    }
}

/// Sends one Messages API request with the Operator's key and returns the
/// response body; an error status becomes a retryable or fatal error.
async fn post_messages(
    client: &reqwest::Client,
    base_url: &str,
    keys: &dyn KeyStore,
    body: &Value,
) -> Result<Value, ProviderError> {
    let key = keys
        .api_key(Provider::Anthropic)
        .await?
        .ok_or_else(|| ProviderError::fatal("no Anthropic API key is saved"))?;
    let response = client
        .post(format!("{base_url}/v1/messages"))
        .header("x-api-key", &key)
        .header("anthropic-version", API_VERSION)
        .header("anthropic-beta", FALLBACK_BETA)
        .json(body)
        .send()
        .await
        .map_err(|error| request_failed(&error))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    let answer: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !status.is_success() {
        let message = format!("Claude: {}", redact(&reason(status, &answer), &key));
        return Err(ProviderError::from_status(status, message));
    }
    Ok(answer)
}

/// What the tokens of `answer` cost: priced as the model that answered when
/// its price is known (a fallback), else at `price`.
fn token_cost(answer: &Value, price: &ModelPrice) -> Cost {
    let model = answer.get("model").and_then(Value::as_str);
    let price = model
        .and_then(ModelPrice::known)
        .unwrap_or_else(|| price.clone());
    answer
        .get("usage")
        .map_or(Cost::ZERO, |usage| price.cost(usage))
}

/// A declined or cut-off answer is an error.
fn check_stop_reason(answer: &Value) -> Result<(), ProviderError> {
    match answer.get("stop_reason").and_then(Value::as_str) {
        Some("refusal") => {
            let why = answer
                .pointer("/stop_details/explanation")
                .and_then(Value::as_str)
                .unwrap_or("no reason given");
            Err(ProviderError::fatal(format!(
                "Claude declined to write this: {why}"
            )))
        }
        Some("max_tokens") => Err(ProviderError::retryable(
            "Claude's answer was cut off at the token limit",
        )),
        _ => Ok(()),
    }
}

fn request_failed(error: &reqwest::Error) -> ProviderError {
    if error.is_timeout() {
        ProviderError::retryable("Claude did not answer in time")
    } else if error.is_connect() {
        ProviderError::retryable("could not connect to Claude")
    } else if error.is_builder() {
        ProviderError::fatal("the Anthropic API key contains characters that are not allowed")
    } else {
        ProviderError::retryable("the request to Claude failed")
    }
}

fn language_name(code: &str) -> &str {
    match code {
        "id" => "Bahasa Indonesia",
        "en" => "English",
        other => other,
    }
}

/// The Content Rules every Story obeys, plus the Niche's avoid-list.
fn content_rules(avoid: &[String]) -> String {
    let mut rules = String::from(
        "- No identifiable real people (living or dead, public or private). Invent names.\n\
         - No copyrighted characters, brands, products, or trademarks.\n\
         - No factual claims about the real world unless the Trend Evidence backs them; \
         otherwise tell it as fiction or folklore.\n",
    );
    for topic in avoid.iter().filter(|topic| !topic.trim().is_empty()) {
        rules.push_str(&format!("- Never touch this topic: {}\n", topic.trim()));
    }
    rules
}

fn story_json(story: &StoryDraft) -> Value {
    json!({
        "title": story.title,
        "mood": story.mood,
        "scenes": story.scenes.iter().map(|scene| json!({
            "beat": scene.beat,
            "title": scene.title,
            "visual_description": scene.visual_description,
            "lines": scene.lines.iter().map(|line| json!({
                "speaker": line.character.as_deref().unwrap_or_default(),
                "text": line.text,
                "delivery": line.delivery.as_deref().unwrap_or_default(),
            })).collect::<Vec<_>>(),
            "sound_effects": scene.sound_effects.iter().map(|effect| json!({
                "description": effect.description,
                "line": effect.line,
                "word": effect.word.as_deref().unwrap_or_default(),
                "seconds": f64::from(effect.duration_ms) / 1000.0,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

fn story_schema(beats: &[String]) -> Value {
    let beat = if beats.is_empty() {
        json!({ "type": "string" })
    } else {
        json!({ "type": "string", "enum": beats })
    };
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["title", "mood", "scenes"],
        "properties": {
            "title": { "type": "string" },
            "mood": { "type": "string" },
            "scenes": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["beat", "title", "visual_description", "lines", "sound_effects"],
                    "properties": {
                        "beat": beat,
                        "title": { "type": "string" },
                        "visual_description": { "type": "string" },
                        "lines": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["speaker", "text", "delivery"],
                                "properties": {
                                    "speaker": { "type": "string" },
                                    "text": { "type": "string" },
                                    "delivery": { "type": "string" },
                                },
                            },
                        },
                        "sound_effects": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["description", "line", "word", "seconds"],
                                "properties": {
                                    "description": { "type": "string" },
                                    "line": { "type": "integer" },
                                    "word": { "type": "string" },
                                    "seconds": { "type": "number" },
                                },
                            },
                        },
                    },
                },
            },
        },
    })
}

fn story_system() -> String {
    "You write Stories for short faceless videos: a Narrator, and sometimes Characters, \
     speak over a sequence of Scenes, each shown as one generated image. A Story is a list \
     of Scenes; each Scene has a visual description (what the image shows, concrete and \
     filmable, no text overlays) and the Lines spoken over it. Each Line has a speaker: an \
     empty string for the Narrator, else the Character's name, spelled the same in every \
     Line. Characters are voiced with their own voices but never lip-synced, so they need \
     no visible mouth movement. Hook the viewer within the first three seconds. Follow the \
     Story Template beats in order and tag each Scene with the beat it plays. Write every \
     Line to be read aloud: short sentences, no stage directions, no speaker names in the \
     text. Give every Line a delivery note: how to say it (tone, emphasis, pauses), at \
     most 120 characters, in the Story's language, as guidance for a human reading it \
     aloud; it is never spoken. Stay within the Word Budget: the spoken words of all Lines \
     together must land within 10% of it. Obey the Content Rules strictly."
        .to_owned()
}

fn story_prompt(brief: &StoryBrief) -> String {
    let beats: String = brief
        .beats
        .iter()
        .map(|beat| {
            let optional = if beat.optional { " (optional)" } else { "" };
            format!("- {}{optional}: {}\n", beat.name, beat.description)
        })
        .collect();
    let mut prompt = format!(
        "Idea: {idea}\n\
         Content direction of the channel: {direction}\n\
         Language of every Line, title, and visual description: {language}\n\
         Target duration: {duration} seconds\n\
         Word Budget: {budget} spoken words in total\n\n\
         Story Template beats, in order:\n{beats}\n\
         Content Rules:\n{rules}\n\
         {cast}\
         Give each Scene a title of a few words and a one- or two-word mood for the whole \
         Story (it picks the music).\n\n{sound_effects}",
        idea = brief.idea,
        direction = brief.content_direction,
        language = language_name(&brief.language),
        duration = brief.duration_seconds,
        budget = brief.word_budget,
        rules = content_rules(&brief.avoid),
        cast = cast_prompt(brief),
        sound_effects = sound_effects_prompt(brief.sound_effects),
    );
    if let Some(revision) = &brief.revision {
        prompt.push_str(&format!(
            "\n\nRevise this Story, which the Operator reviewed:\n{previous}\n\n\
             The Operator's feedback: {feedback}\n\
             Apply the feedback; keep what it does not ask to change. Keep the delivery \
             note of every Line you keep; write a fresh one for each Line you change or add. \
             The rules above still hold.",
            previous = story_json(&revision.previous),
            feedback = revision.feedback,
        ));
    }
    prompt
}

/// When and how to mark Sound Effect moments.
fn sound_effects_prompt(on: bool) -> &'static str {
    if on {
        "Sound Effects: where the Story calls for a short non-speech sound (a door creaks, \
         footsteps in a corridor, a phone buzzes), list it in that Scene's sound_effects: a \
         few words describing the sound, the Line it plays with (line: 0 for the Scene's \
         first Line), the word of that Line it lands on (copied exactly; empty for the \
         Line's start), and its length in seconds (0.5 to 10). Use them sparingly, at most \
         two per Scene and only where they add to the moment; most Scenes have none. Never \
         a music cue or speech."
    } else {
        "Sound Effects are off for this channel: leave every Scene's sound_effects empty."
    }
}

/// Who may speak: the Narrator, the Niche's Recurring Characters, and new
/// Characters the Story invents.
fn cast_prompt(brief: &StoryBrief) -> String {
    let mut cast = String::from(
        "Speakers: the Narrator tells the Story. Characters may speak Lines of dialogue \
         where it serves the Story; keep their number small (at most four).\n",
    );
    let recurring: Vec<_> = brief
        .characters
        .iter()
        .filter(|character| !character.name.trim().is_empty())
        .collect();
    if recurring.is_empty() {
        cast.push_str("Any Character is new to this Story: give each a short invented name.\n");
    } else {
        cast.push_str(
            "The channel's Recurring Characters, who may appear (use their names exactly):\n",
        );
        for character in recurring {
            cast.push_str(&format!(
                "- {}: {}",
                character.name.trim(),
                character.look.trim()
            ));
            if !character.role.trim().is_empty() {
                cast.push_str(&format!(" Role: {}", character.role.trim()));
            }
            cast.push('\n');
        }
        cast.push_str(
            "Any other Character is new to this Story: give it a short invented name that \
             differs from these.\n",
        );
    }
    cast
}

/// The Character a Line's `speaker` names; `None` for the Narrator.
fn character_named(value: Option<&str>) -> Option<String> {
    let name = value.map(str::trim).unwrap_or_default();
    let narrator = name.is_empty()
        || name.eq_ignore_ascii_case("narrator")
        || name.eq_ignore_ascii_case("narator");
    (!narrator).then(|| name.to_owned())
}

/// The duration-fit request (ADR-0004): the voiced Story missed its target
/// length, so it is trimmed or extended to a word count, touching as few
/// Lines as possible (each changed Line is voiced again).
fn fit_prompt(brief: &FitBrief) -> String {
    let words: usize = brief
        .story
        .scenes
        .iter()
        .flat_map(|scene| &scene.lines)
        .map(|line| line.text.split_whitespace().count())
        .sum();
    let direction = if (brief.word_target as usize) < words {
        "Trim"
    } else {
        "Extend"
    };
    format!(
        "This Story was voiced and runs {voiced:.1} seconds; the video must run \
         {target} seconds. {direction} it from {words} to about {word_target} spoken \
         words in total.\n\n{story}\n\n\
         Keep every Scene, in the same order, with the same beat, title, visual \
         description, and sound effects. Change as few Lines as possible; copy every Line you do not change \
         exactly, character for character, because only changed Lines are voiced again. \
         Every Line keeps its speaker; a new Line is spoken by someone already in the Story. \
         A Line you do not change keeps its delivery note; rewrite the note of a Line you \
         change where it no longer fits, and give each new Line one. \
         Keep the language ({language}), the hook, and the tone.",
        voiced = f64::from(brief.voiced_ms) / 1000.0,
        target = brief.duration_seconds,
        word_target = brief.word_target,
        story = story_json(&brief.story),
        language = language_name(&brief.language),
    )
}

fn parse_story(value: &Value) -> Result<StoryDraft, ProviderError> {
    let malformed = || ProviderError::retryable("Claude's Story does not match the schema");
    let text = |value: &Value, field: &str| {
        value
            .get(field)
            .and_then(Value::as_str)
            .map(|text| text.trim().to_owned())
    };
    let scenes = value
        .get("scenes")
        .and_then(Value::as_array)
        .ok_or_else(malformed)?
        .iter()
        .map(|scene| {
            Ok(SceneDraft {
                beat: text(scene, "beat").filter(|beat| !beat.is_empty()),
                title: text(scene, "title").unwrap_or_default(),
                visual_description: text(scene, "visual_description").ok_or_else(malformed)?,
                lines: scene
                    .get("lines")
                    .and_then(Value::as_array)
                    .ok_or_else(malformed)?
                    .iter()
                    .map(|line| {
                        Ok(LineDraft {
                            character: character_named(line.get("speaker").and_then(Value::as_str)),
                            text: text(line, "text").ok_or_else(malformed)?,
                            delivery: line
                                .get("delivery")
                                .and_then(Value::as_str)
                                .and_then(delivery_note),
                        })
                    })
                    .collect::<Result<_, ProviderError>>()?,
                sound_effects: scene
                    .get("sound_effects")
                    .and_then(Value::as_array)
                    .map(|effects| effects.iter().filter_map(sound_effect).collect())
                    .unwrap_or_default(),
            })
        })
        .collect::<Result<_, ProviderError>>()?;
    Ok(StoryDraft {
        title: text(value, "title").ok_or_else(malformed)?,
        mood: text(value, "mood").unwrap_or_default(),
        scenes,
    })
}

/// A Sound Effect the writer marked; one without a description or with
/// a negative Line is dropped. The length is kept between 0.5 and 10 s.
fn sound_effect(value: &Value) -> Option<SoundEffectDraft> {
    let description = value.get("description")?.as_str()?.trim();
    if description.is_empty() {
        return None;
    }
    let line = u32::try_from(value.get("line")?.as_i64()?).ok()?;
    let word = value
        .get("word")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .map(str::to_owned);
    let seconds = value
        .get("seconds")
        .and_then(Value::as_f64)
        .unwrap_or(2.0)
        .clamp(0.5, 10.0);
    Some(SoundEffectDraft {
        description: description.to_owned(),
        line,
        word,
        duration_ms: (seconds * 1000.0).round() as u32,
    })
}

fn check_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["rule_violations", "factual_claims"],
        "properties": {
            "rule_violations": { "type": "array", "items": { "type": "string" } },
            "factual_claims": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["claim", "supported"],
                    "properties": {
                        "claim": { "type": "string" },
                        "supported": { "type": "boolean" },
                    },
                },
            },
        },
    })
}

fn check_prompt(brief: &StoryCheckBrief) -> String {
    let evidence = if brief.evidence.is_empty() {
        "(none: the Idea came from the Operator, not from research)".to_owned()
    } else {
        brief
            .evidence
            .iter()
            .map(|item| format!("- {item}\n"))
            .collect()
    };
    format!(
        "Check this Story against the Content Rules.\n\nContent Rules:\n{rules}\n\
         Trend Evidence:\n{evidence}\n\nStory:\n{story}\n\n\
         List every breach of a Content Rule, each as one short sentence in {language} that \
         names the Scene and what breaks the rule; an empty list when there is none. Then \
         list every statement the Story presents as real-world fact (not fiction or \
         folklore), each marked supported only when the Trend Evidence backs it.",
        rules = content_rules(&brief.avoid),
        story = story_json(&brief.story),
        language = language_name(&brief.language),
    )
}

fn parse_check(value: &Value) -> Result<StoryCheck, ProviderError> {
    let malformed = || ProviderError::retryable("Claude's Story check does not match the schema");
    let rule_violations = value
        .get("rule_violations")
        .and_then(Value::as_array)
        .ok_or_else(malformed)?
        .iter()
        .filter_map(Value::as_str)
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .collect();
    let factual_claims = value
        .get("factual_claims")
        .and_then(Value::as_array)
        .ok_or_else(malformed)?
        .iter()
        .map(|claim| {
            Ok(FactualClaim {
                claim: claim
                    .get("claim")
                    .and_then(Value::as_str)
                    .ok_or_else(malformed)?
                    .trim()
                    .to_owned(),
                supported: claim
                    .get("supported")
                    .and_then(Value::as_bool)
                    .ok_or_else(malformed)?,
            })
        })
        .collect::<Result<_, ProviderError>>()?;
    Ok(StoryCheck {
        rule_violations,
        factual_claims,
    })
}

fn publish_kit_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["title", "description", "hashtags"],
        "properties": {
            "title": { "type": "string" },
            "description": { "type": "string" },
            "hashtags": { "type": "array", "items": { "type": "string" } },
        },
    })
}

fn parse_publish_kit(value: &Value) -> Result<PublishKitDraft, ProviderError> {
    let malformed = || ProviderError::retryable("Claude's Publish Kit does not match the schema");
    let text = |field: &str| {
        value
            .get(field)
            .and_then(Value::as_str)
            .map(|text| text.trim().to_owned())
            .ok_or_else(malformed)
    };
    Ok(PublishKitDraft {
        title: text("title")?,
        description: text("description")?,
        hashtags: value
            .get("hashtags")
            .and_then(Value::as_array)
            .ok_or_else(malformed)?
            .iter()
            .filter_map(Value::as_str)
            .map(|tag| tag.trim().trim_start_matches('#').to_owned())
            .filter(|tag| !tag.is_empty())
            .collect(),
    })
}

fn ideas_schema() -> Value {
    let score = json!({ "type": "integer" });
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["ideas"],
        "properties": {
            "ideas": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": [
                        "title", "angle", "source_label", "trend", "niche_fit", "novelty",
                        "evidence", "reasoning",
                    ],
                    "properties": {
                        "title": { "type": "string" },
                        "angle": { "type": "string" },
                        "source_label": { "type": "string" },
                        "trend": score,
                        "niche_fit": score,
                        "novelty": score,
                        "evidence": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["kind", "text", "url"],
                                "properties": {
                                    "kind": { "type": "string", "enum": ["web", "video", "discussion"] },
                                    "text": { "type": "string" },
                                    "url": { "type": ["string", "null"] },
                                },
                            },
                        },
                        "reasoning": { "type": "string" },
                    },
                },
            },
        },
    })
}

fn ideas_prompt(brief: &IdeaBrief) -> String {
    let signals: String = brief
        .signals
        .iter()
        .map(|signal| {
            format!(
                "- [{kind}] {title} — {note}{url}\n",
                kind = signal.kind.slug(),
                title = signal.title,
                note = signal.note,
                url = signal
                    .url
                    .as_deref()
                    .map(|url| format!(" ({url})"))
                    .unwrap_or_default(),
            )
        })
        .collect();
    let list = |items: &[String], empty: &str| -> String {
        if items.is_empty() {
            format!("{empty}\n")
        } else {
            items.iter().map(|item| format!("- {item}\n")).collect()
        }
    };
    let mut prompt = format!(
        "Propose {count} video Ideas for a faceless short-video channel, from this trend \
         research.\n\nContent direction of the channel: {direction}\n\
         Language of every title, angle, label, and reasoning: {language}\n\n\
         Trend signals found today:\n{signals}\n\
         Videos the channel already made (judge Novelty against these):\n{past}\n\
         Ideas the Operator already rejected (propose different ones):\n{rejected}\n\
         Content Rules:\n{rules}\n\
         For each Idea give a one-line title, an angle of one or two sentences, a short \
         label of where it trends (e.g. \"Trending · TikTok & YouTube\"), and three scores \
         from 0 to 100: trend (how strongly it trends now, by the signals), niche_fit (how \
         well it fits the content direction), novelty (100 = nothing like the channel's past \
         videos, 0 = a repeat). Back each Idea with up to three of the signals above as \
         Trend Evidence (kind, a short text naming the source and the number that shows \
         the trend, and its URL or null), and say in one or two sentences why it trends.",
        count = brief.count,
        direction = brief.content_direction,
        language = language_name(&brief.language),
        past = list(&brief.past_videos, "(none yet)"),
        rejected = list(&brief.rejected, "(none)"),
        rules = content_rules(&brief.avoid),
    );
    if let Some(guidance) = brief.guidance.as_deref().filter(|g| !g.trim().is_empty()) {
        prompt.push_str(&format!(
            "\n\nThe Operator's guidance for this research: {}",
            guidance.trim()
        ));
    }
    prompt
}

fn parse_ideas(value: &Value) -> Result<Vec<IdeaDraft>, ProviderError> {
    let malformed = || ProviderError::retryable("Claude's Ideas do not match the schema");
    let text = |value: &Value, field: &str| {
        value
            .get(field)
            .and_then(Value::as_str)
            .map(|text| text.trim().to_owned())
            .ok_or_else(malformed)
    };
    let score = |value: &Value, field: &str| {
        value
            .get(field)
            .and_then(Value::as_i64)
            .map(|score| u8::try_from(score.clamp(0, 100)).unwrap_or(0))
            .ok_or_else(malformed)
    };
    value
        .get("ideas")
        .and_then(Value::as_array)
        .ok_or_else(malformed)?
        .iter()
        .map(|idea| {
            Ok(IdeaDraft {
                title: text(idea, "title")?,
                angle: text(idea, "angle")?,
                source_label: text(idea, "source_label")?,
                trend: score(idea, "trend")?,
                niche_fit: score(idea, "niche_fit")?,
                novelty: score(idea, "novelty")?,
                evidence: idea
                    .get("evidence")
                    .and_then(Value::as_array)
                    .ok_or_else(malformed)?
                    .iter()
                    .map(|item| {
                        let url = item
                            .get("url")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|url| !url.is_empty())
                            .map(str::to_owned);
                        let kind = item
                            .get("kind")
                            .and_then(Value::as_str)
                            .and_then(SignalKind::from_slug)
                            .or_else(|| url.as_deref().map(SignalKind::of_url))
                            .unwrap_or(SignalKind::Web);
                        Ok(Evidence {
                            kind,
                            text: text(item, "text")?,
                            url,
                        })
                    })
                    .collect::<Result<_, ProviderError>>()?,
                reasoning: text(idea, "reasoning")?,
            })
        })
        .collect::<Result<Vec<IdeaDraft>, ProviderError>>()
        .map(|ideas| {
            ideas
                .into_iter()
                .filter(|idea| !idea.title.is_empty())
                .collect()
        })
}

impl Writer for ClaudeWriter {
    fn write_story<'a>(
        &'a self,
        brief: &'a StoryBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        Box::pin(async move {
            let beats: Vec<String> = brief.beats.iter().map(|beat| beat.name.clone()).collect();
            let billed = self
                .ask(Ask {
                    price: &self.models.story,
                    effort: "high",
                    system: story_system(),
                    prompt: story_prompt(brief),
                    schema: story_schema(&beats),
                })
                .await?;
            Ok(Billed {
                value: parse_story(&billed.value)?,
                provider: billed.provider,
                cost: billed.cost,
                estimate: None,
            })
        })
    }

    fn check_story<'a>(
        &'a self,
        brief: &'a StoryCheckBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryCheck>, ProviderError>> {
        Box::pin(async move {
            let billed = self
                .ask(Ask {
                    price: &self.models.check,
                    effort: "medium",
                    system: "You review short-video Stories for a channel's Content Rules. \
                             Be strict about the rules and literal about what the Story says."
                        .to_owned(),
                    prompt: check_prompt(brief),
                    schema: check_schema(),
                })
                .await?;
            Ok(Billed {
                value: parse_check(&billed.value)?,
                provider: billed.provider,
                cost: billed.cost,
                estimate: None,
            })
        })
    }

    fn fit_story<'a>(
        &'a self,
        brief: &'a FitBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        Box::pin(async move {
            let mut beats: Vec<String> = Vec::new();
            for beat in brief
                .story
                .scenes
                .iter()
                .filter_map(|scene| scene.beat.clone())
            {
                if !beats.contains(&beat) {
                    beats.push(beat);
                }
            }
            let billed = self
                .ask(Ask {
                    price: &self.models.story,
                    effort: "medium",
                    system: story_system(),
                    prompt: fit_prompt(brief),
                    schema: story_schema(&beats),
                })
                .await?;
            Ok(Billed {
                value: parse_story(&billed.value)?,
                provider: billed.provider,
                cost: billed.cost,
                estimate: None,
            })
        })
    }

    fn write_publish_kit<'a>(
        &'a self,
        brief: &'a PublishKitBrief,
    ) -> BoxFuture<'a, Result<Billed<PublishKitDraft>, ProviderError>> {
        Box::pin(async move {
            let prompt = format!(
                "Write the upload copy for this short video, in {language}.\n\
                 Idea: {idea}\nStory title: {title}\nWhat the Narrator says:\n{transcript}\n\n\
                 Give a catchy title (at most 100 characters), a description of two or three \
                 sentences, and 5 to 10 hashtags without the # sign.",
                language = language_name(&brief.language),
                idea = brief.idea,
                title = brief.story_title,
                transcript = brief.transcript,
            );
            let billed = self
                .ask(Ask {
                    price: &self.models.publish_kit,
                    effort: "low",
                    system: "You write upload copy for short videos.".to_owned(),
                    prompt,
                    schema: publish_kit_schema(),
                })
                .await?;
            Ok(Billed {
                value: parse_publish_kit(&billed.value)?,
                provider: billed.provider,
                cost: billed.cost,
                estimate: None,
            })
        })
    }

    fn propose_ideas<'a>(
        &'a self,
        brief: &'a IdeaBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<IdeaDraft>>, ProviderError>> {
        Box::pin(async move {
            let billed = self
                .ask(Ask {
                    price: &self.models.ideas,
                    effort: "medium",
                    system: "You are the research editor of a faceless short-video channel. You \
                             turn trend research into video Ideas and score them honestly: a \
                             weak trend or a repeat of a past video gets a low score."
                        .to_owned(),
                    prompt: ideas_prompt(brief),
                    schema: ideas_schema(),
                })
                .await?;
            Ok(Billed {
                value: parse_ideas(&billed.value)?,
                provider: billed.provider,
                cost: billed.cost,
                estimate: None,
            })
        })
    }
}
