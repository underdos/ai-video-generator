//! The prompts, JSON schemas and answer parsers every writer adapter
//! shares: Claude on the API ([`crate::claude::ClaudeWriter`]), Claude
//! through the subscription CLI ([`crate::claude::ClaudeCli`]), and LLM
//! Custom ([`crate::openai_compat::OpenAiCompatModel`]). Each adapter adds
//! only what depends on how it sends the request and reads the answer
//! (model, effort, transport), so every language model is asked the same
//! way and answers into the same plain types.

use serde_json::{Value, json};

use super::{
    FactualClaim, FitBrief, LineDraft, PublishKitBrief, PublishKitDraft, SceneBriefDraft,
    SceneBriefsBrief, SceneCode, SceneCodeBrief, SceneCodeFix, SceneDraft, SceneFeedback,
    SoundEffectDraft, StoryBrief, StoryCheck, StoryCheckBrief, StoryDraft, delivery_note,
};

/// One writing request: what to tell the model and the JSON schema its
/// answer must follow.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WritingPrompt {
    /// A short identifier of the schema, e.g. `story` (sent where the API
    /// names it, as OpenAI-compatible servers do).
    pub name: &'static str,
    pub system: String,
    pub prompt: String,
    pub schema: Value,
}

/// Writing (or revising) a Story.
pub(crate) fn story(brief: &StoryBrief) -> WritingPrompt {
    let beats: Vec<String> = brief.beats.iter().map(|beat| beat.name.clone()).collect();
    WritingPrompt {
        name: "story",
        system: story_system(),
        prompt: story_prompt(brief),
        schema: story_schema(&beats),
    }
}

/// The duration fit of a voiced Story, keeping its own beats.
pub(crate) fn fit(brief: &FitBrief) -> WritingPrompt {
    WritingPrompt {
        name: "story",
        system: story_system(),
        prompt: fit_prompt(brief),
        schema: story_schema(&fit_beats(brief)),
    }
}

/// The Story check against the Content Rules.
pub(crate) fn check(brief: &StoryCheckBrief) -> WritingPrompt {
    WritingPrompt {
        name: "story_check",
        system: CHECK_SYSTEM.to_owned(),
        prompt: check_prompt(brief),
        schema: check_schema(),
    }
}

/// The Publish Kit.
pub(crate) fn publish_kit(brief: &PublishKitBrief) -> WritingPrompt {
    WritingPrompt {
        name: "publish_kit",
        system: PUBLISH_KIT_SYSTEM.to_owned(),
        prompt: publish_kit_prompt(brief),
        schema: publish_kit_schema(),
    }
}

/// The Scene Briefs of a coded Production, all in one request.
pub(crate) fn scene_briefs(brief: &SceneBriefsBrief) -> WritingPrompt {
    WritingPrompt {
        name: "scene_briefs",
        system: SCENE_BRIEFS_SYSTEM.to_owned(),
        prompt: scene_briefs_prompt(brief),
        schema: scene_briefs_schema(brief),
    }
}

/// The code of one Coded Scene, from its Brief.
pub(crate) fn scene_code(brief: &SceneCodeBrief) -> WritingPrompt {
    WritingPrompt {
        name: "scene_code",
        system: scene_code_system(brief),
        prompt: scene_code_prompt(brief),
        schema: scene_code_schema(),
    }
}

/// A fix or a revision of a Coded Scene: the Brief, the current HTML, and
/// what must change.
pub(crate) fn scene_fix(fix: &SceneCodeFix) -> WritingPrompt {
    let change = match &fix.feedback {
        SceneFeedback::Defects(defects) => {
            let list: String = defects
                .iter()
                .map(|defect| format!("- {}\n", defect.trim()))
                .collect();
            format!(
                "The checks of this Scene failed. Fix every problem below and change nothing \
                 else:\n{list}"
            )
        }
        SceneFeedback::Instruction(instruction) => format!(
            "The Operator asks for this change. Make it and keep everything else as it is:\n{}\n",
            instruction.trim()
        ),
    };
    WritingPrompt {
        name: "scene_code",
        system: scene_code_system(&fix.brief),
        prompt: format!(
            "{brief}\n\n{change}\nThe Scene's current HTML:\n```html\n{html}\n```\n\n\
             Return the whole fixed file in `html`, not a patch, and say in `notes` what you \
             changed.",
            brief = scene_code_prompt(&fix.brief),
            html = fix.html,
        ),
        schema: scene_code_schema(),
    }
}

/// An answer that is JSON but not what the schema asks for: which kind of
/// answer (`Story`, `Story check`, `Publish Kit`). Each adapter words the
/// error its own way; it is always worth asking again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Malformed(pub &'static str);

pub(crate) fn language_name(code: &str) -> &str {
    match code {
        "id" => "Bahasa Indonesia",
        "en" => "English",
        other => other,
    }
}

/// The Content Rules every Story obeys, plus the Niche's avoid-list.
pub(crate) fn content_rules(avoid: &[String]) -> String {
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

pub(crate) fn parse_story(value: &Value) -> Result<StoryDraft, Malformed> {
    let malformed = || Malformed("Story");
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
                    .collect::<Result<_, Malformed>>()?,
                sound_effects: scene
                    .get("sound_effects")
                    .and_then(Value::as_array)
                    .map(|effects| effects.iter().filter_map(sound_effect).collect())
                    .unwrap_or_default(),
            })
        })
        .collect::<Result<_, Malformed>>()?;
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

/// The beats a fit keeps: the Story's own, in order, once each.
fn fit_beats(brief: &FitBrief) -> Vec<String> {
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
    beats
}

const CHECK_SYSTEM: &str = "You review short-video Stories for a channel's Content Rules. \
     Be strict about the rules and literal about what the Story says.";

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

pub(crate) fn parse_check(value: &Value) -> Result<StoryCheck, Malformed> {
    let malformed = || Malformed("Story check");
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
        .collect::<Result<_, Malformed>>()?;
    Ok(StoryCheck {
        rule_violations,
        factual_claims,
    })
}

const PUBLISH_KIT_SYSTEM: &str = "You write upload copy for short videos.";

fn publish_kit_prompt(brief: &PublishKitBrief) -> String {
    format!(
        "Write the upload copy for this short video, in {language}.\n\
         Idea: {idea}\nStory title: {title}\nWhat the Narrator says:\n{transcript}\n\n\
         Give a catchy title (at most 100 characters), a description of two or three \
         sentences, and 5 to 10 hashtags without the # sign.",
        language = language_name(&brief.language),
        idea = brief.idea,
        title = brief.story_title,
        transcript = brief.transcript,
    )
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

pub(crate) fn parse_publish_kit(value: &Value) -> Result<PublishKitDraft, Malformed> {
    let malformed = || Malformed("Publish Kit");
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

const SCENE_BRIEFS_SYSTEM: &str = "You plan the visuals of a short faceless video. Every Scene \
     is a Coded Scene: a 3D motion-graphics animation (Three.js) built from a fixed Scene Kit, \
     with big kinetic words on screen and a moving camera. It is never photographic or \
     realistic, and nobody lip-syncs. A Character appears only as a symbolic figure. For each \
     Scene you write a Scene Brief: the visual idea, the on-screen words, the camera movement \
     and the Scene Kit parts. Another step writes each Scene's code from your Brief alone, so \
     the Brief must be concrete. You plan the whole video at once: the Scenes follow each \
     other and should feel like one video.";

fn scene_briefs_schema(brief: &SceneBriefsBrief) -> Value {
    let names = |names: Vec<String>| {
        if names.is_empty() {
            json!({ "type": "string" })
        } else {
            json!({ "type": "string", "enum": names })
        }
    };
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["briefs"],
        "properties": {
            "briefs": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["idea", "blocks", "camera", "parts", "character"],
                    "properties": {
                        "idea": { "type": "string" },
                        "blocks": { "type": "array", "items": { "type": "string" } },
                        "camera": names(brief.cameras.clone()),
                        "parts": {
                            "type": "array",
                            "items": names(brief.parts.iter().map(|part| part.name.clone()).collect()),
                        },
                        "character": { "type": "string" },
                    },
                },
            },
        },
    })
}

fn scene_briefs_prompt(brief: &SceneBriefsBrief) -> String {
    let scenes: String = brief
        .scenes
        .iter()
        .enumerate()
        .map(|(index, scene)| {
            let lines: String = scene
                .lines
                .iter()
                .map(|(speaker, text)| {
                    format!("  - {}: {text}\n", speaker.as_deref().unwrap_or("Narrator"))
                })
                .collect();
            format!(
                "Scene {number}: {title} ({seconds:.1} seconds)\n  Story's visual description: {visual}\n\
                 {lines}",
                number = index + 1,
                title = scene.title,
                seconds = f64::from(scene.duration_ms) / 1000.0,
                visual = scene.visual_description,
            )
        })
        .collect();
    let parts: String = brief
        .parts
        .iter()
        .map(|part| format!("- {}: {}\n", part.name, part.description))
        .collect();
    let assets = if brief.assets.is_empty() {
        "(none)\n".to_owned()
    } else {
        brief
            .assets
            .iter()
            .map(|asset| format!("- {} ({}): {}\n", asset.name, asset.kind, asset.description))
            .collect()
    };
    format!(
        "Plan the Coded Scenes of this video. Idea: {idea}\nStory title: {title}\n\
         Language of every idea and on-screen word: {language}\n\n\
         The channel's Coded Look (every Scene uses it; do not restyle it):\n{look}\n\n\
         Content Rules:\n{rules}\n\
         Camera moves in the Scene Kit: {cameras}\n\
         Scene Kit parts you may name (name only these):\n{parts}\n\
         The channel's uploaded assets (use one only where it fits, by name):\n{assets}\n\
         The Story, Scene by Scene, with each Scene's length:\n{scenes}\n\
         Write exactly {count} Scene Briefs, one per Scene, in the same order. For each:\n\
         - idea: one or two concrete sentences on what the Scene shows and how it moves, so \
         that code can be written from it. Stay with motion graphics; no photographs, no \
         real people.\n\
         - blocks: the words shown on screen, one phrase per block, shown one after another \
         over the Scene. At most {max_blocks} blocks and at most {max_words} words per block; \
         short key phrases, not the whole Line. The words go in the upper part of the frame, \
         because Captions are burned in at the bottom.\n\
         - camera: one move from the list.\n\
         - parts: the Scene Kit parts the Scene uses, from the list; none is fine.\n\
         - character: the name of the Character the Scene shows as a symbolic figure, only \
         when a Character speaks in it; otherwise an empty string.\n\
         Make the Scenes flow into each other: open with a hook, vary the camera from Scene to \
         Scene, and let each Scene pick up where the last one ended. A Scene is a hard cut \
         from the next, so each one animates in and out by itself.",
        idea = brief.idea,
        title = brief.story_title,
        language = language_name(&brief.language),
        look = brief.look,
        rules = content_rules(&brief.avoid),
        cameras = brief.cameras.join(", "),
        count = brief.scenes.len(),
        max_blocks = brief.max_blocks,
        max_words = brief.max_words,
    )
}

/// The Briefs of an answer, checked against what the request offered: one
/// per Scene, each with an idea and 1 to `max_blocks` blocks of at most
/// `max_words` words, a camera move and parts the request listed.
pub(crate) fn parse_scene_briefs(
    value: &Value,
    brief: &SceneBriefsBrief,
) -> Result<Vec<SceneBriefDraft>, Malformed> {
    let malformed = || Malformed("Scene Briefs");
    let drafts = value
        .get("briefs")
        .and_then(Value::as_array)
        .ok_or_else(malformed)?
        .iter()
        .map(|draft| {
            let text = |field: &str| {
                draft
                    .get(field)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .ok_or_else(malformed)
            };
            let idea = text("idea")?;
            let blocks: Vec<String> = draft
                .get("blocks")
                .and_then(Value::as_array)
                .ok_or_else(malformed)?
                .iter()
                .map(|block| {
                    block
                        .as_str()
                        .map(|block| block.split_whitespace().collect::<Vec<_>>().join(" "))
                        .ok_or_else(malformed)
                })
                .collect::<Result<_, _>>()?;
            let camera = text("camera")?;
            let mut parts: Vec<String> = Vec::new();
            for part in draft
                .get("parts")
                .and_then(Value::as_array)
                .ok_or_else(malformed)?
            {
                let part = part.as_str().map(str::trim).ok_or_else(malformed)?;
                if !brief.parts.iter().any(|known| known.name == part) {
                    return Err(malformed());
                }
                if !parts.iter().any(|seen| seen == part) {
                    parts.push(part.to_owned());
                }
            }
            let words_fit = blocks.iter().all(|block| {
                !block.is_empty() && block.split_whitespace().count() <= brief.max_words
            });
            if idea.is_empty()
                || blocks.is_empty()
                || blocks.len() > brief.max_blocks
                || !words_fit
                || !brief.cameras.iter().any(|known| known == camera)
            {
                return Err(malformed());
            }
            Ok(SceneBriefDraft {
                idea: idea.to_owned(),
                blocks,
                camera: camera.to_owned(),
                parts,
                character: Some(text("character")?)
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned),
            })
        })
        .collect::<Result<Vec<_>, Malformed>>()?;
    if drafts.len() != brief.scenes.len() {
        return Err(malformed());
    }
    Ok(drafts)
}

fn scene_code_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["html", "notes"],
        "properties": {
            "html": { "type": "string" },
            "notes": { "type": "string" },
        },
    })
}

/// The scene contract (ADR-0009) and the Scene Kit's reference: the same
/// for every Scene of a Production.
fn scene_code_system(brief: &SceneCodeBrief) -> String {
    format!(
        "You write ONE self-contained HTML file: a Coded Scene of a short faceless video, \
         animated with Three.js and GSAP. A headless browser with no network renders it frame \
         by frame, so the file follows this contract exactly.\n\n\
         THE SCENE CONTRACT\n\
         - Load only what the Scene Kit skeleton below loads: `three`, `kit` and `style` through \
         the import map, GSAP from `./vendor/gsap.min.js`, and the fonts from \
         `./vendor/fonts.css`. Imports come only from `./vendor/`, `./kit/` and `./style.js`. \
         No other URL of any kind, no CDN, no remote image, no font but the Look's.\n\
         - Niche assets (logo, images, `.glb` models) are the files named in the request. Load \
         one only by the exact path `./assets/<name>` (for example `./assets/logo.png`); name \
         only assets from that list, because the renderer serves a Scene just the assets it \
         names and aborts any other request. Use an asset only where it fits the Brief.\n\
         - Set `window.DURATION` to the Scene's length in seconds, exactly as given, and define \
         `window.seek = (t) => ...` where `t` is in seconds from 0 to DURATION. `seek(t)` is a \
         pure function of `t`: it positions every object, the camera and a paused GSAP timeline \
         (`tl.time(t)`), then renders. Never use `requestAnimationFrame`, `setTimeout`, \
         `setInterval`, `Date.now`, `new Date`, `performance.now` or `Math.random` (use \
         `kit.rng`).\n\
         - On-screen words are HTML elements (`s.text` does this), never drawn in the canvas, at \
         most 6 words a block, and always above the bottom 28% of the frame: Captions are burned \
         in there later. Never put words or anything important in the bottom 28%.\n\
         - The Scene animates in over the first 0.7 s and out over the last 0.5 s by itself \
         (the kit does it for you); the next Scene follows with a hard cut.\n\
         - Keep under 60k triangles, with no shadows and no post-processing: it is rendered \
         in software. Keep shapes inside the frame; nothing may be cut off by the frame edge, \
         and text must not overlap other text or shapes.\n\
         - Use the Look from the `style` module (palette, font, background, energy); never \
         hard-code colours or fonts. Stay with motion graphics: no photographs, no real people; \
         Characters are symbolic figures only.\n\
         - Compose the Scene from the Scene Kit, and add code of your own only for what it \
         lacks.\n\n\
         Return only the JSON requested: the whole file in `html`, and one short sentence in \
         `notes`.\n\n\
         THE SCENE KIT\n\n{kit}",
        kit = brief.kit_reference.trim(),
    )
}

fn scene_code_prompt(brief: &SceneCodeBrief) -> String {
    let blocks: String = brief
        .blocks
        .iter()
        .map(|block| format!("- \"{block}\"\n"))
        .collect();
    let parts = if brief.parts.is_empty() {
        "(none named)".to_owned()
    } else {
        brief.parts.join(", ")
    };
    let character = brief.character.as_deref().map_or_else(
        || "(none)".to_owned(),
        |name| format!("{name}, shown as a symbolic figure"),
    );
    let assets = if brief.assets.is_empty() {
        "(none)\n".to_owned()
    } else {
        brief
            .assets
            .iter()
            .map(|asset| format!("- {} ({}): {}\n", asset.name, asset.kind, asset.description))
            .collect()
    };
    format!(
        "Write the Coded Scene for this Scene Brief.\n\n\
         Scene length: {seconds:.1} seconds (use exactly {seconds} for `window.DURATION`).\n\
         Frame: {width}x{height} px.\n\
         Language of the on-screen words: {language}.\n\n\
         Visual idea: {idea}\n\
         On-screen words, one block after another over the Scene:\n{blocks}\
         Camera move: {camera}\n\
         Scene Kit parts: {parts}\n\
         Character: {character}\n\n\
         The channel's Coded Look: {look}\n\n\
         The style module the Scene imports as `style` (./style.js, generated; do not \
         copy it):\n```js\n{style}\n```\n\n\
         The channel's assets you may use, as `./assets/<name>`:\n{assets}",
        seconds = brief.duration_seconds,
        width = brief.width,
        height = brief.height,
        language = language_name(&brief.language),
        idea = brief.idea.trim(),
        camera = brief.camera,
        look = brief.look,
        style = brief.style_module.trim(),
    )
}

/// The Coded Scene in an answer that follows [`scene_code_schema`]: it has
/// HTML.
pub(crate) fn parse_scene_code(value: &Value) -> Result<SceneCode, Malformed> {
    let html = value
        .get("html")
        .and_then(Value::as_str)
        .filter(|html| !html.trim().is_empty())
        .ok_or(Malformed("Scene code"))?;
    Ok(SceneCode {
        html: html.to_owned(),
        notes: value
            .get("notes")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned(),
    })
}
