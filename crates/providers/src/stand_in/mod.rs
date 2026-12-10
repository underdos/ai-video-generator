//! Stand-in providers: free, instant, and scriptable. Dry Runs use them, and
//! so do Studio tests (spec, Testing Decisions › Seam 1).
//!
//! Each stand-in carries a [`Script`]: by default every call succeeds and
//! costs nothing; a test can make the next calls fail (retryably or
//! fatally) or make each call report a cost. Clones share their script, so
//! a test keeps one clone and hands another to Studio.
//!
//! Output is placeholder but real: Stories sized to the Word Budget, WAV
//! voices with word timings at a steady pace, PNG stills, MP4 Motion Clips
//! (made with `ffmpeg`, with a tone on their own audio track that the
//! Compositor must discard), a WAV music bed, and WAV Sound Effects, so the
//! Compositor can assemble a playable Final Video from them.
//! Trend sources report a few placeholder signals (or the ones a test sets),
//! and the writer proposes Ideas from them, scoring Novelty by how many
//! words they share with the Niche's past videos.

mod encode;
mod quality;

pub use quality::{PASSED_SUMMARY, StandInQuality};

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::alignment::{Aligned, Aligner, AlignmentRequest, proportional};
use crate::image::{ImageGenerator, ImageRequest};
use crate::music::{MusicRequest, MusicSource};
use crate::research::{
    Evidence, IdeaBrief, IdeaDraft, SignalKind, TrendBrief, TrendSignal, TrendSource,
    TrendSourceKind, Trends,
};
use crate::sound_effects::{SoundEffectRequest, SoundEffects};
use crate::speech::{Speech, SpeechRequest, Voiced, WordTiming};
use crate::video::{VideoGenerator, VideoRequest};
use crate::writer::{
    FactualClaim, FitBrief, LineDraft, PublishKitBrief, PublishKitDraft, SceneBriefDraft,
    SceneBriefsBrief, SceneCode, SceneCodeBrief, SceneCodeFix, SceneDraft, SoundEffectDraft,
    StoryBrief, StoryCheck, StoryCheckBrief, StoryDraft, Writer,
};
use crate::{Billed, BoxFuture, Cost, Media, Provider, ProviderError, Tokens};

/// How a stand-in answers its next calls. Clones share one script.
#[derive(Debug, Clone, Default)]
pub struct Script(Arc<Mutex<ScriptState>>);

#[derive(Debug, Default)]
struct ScriptState {
    /// How the next calls go: `None` succeeds, `Some` fails.
    failures: VecDeque<Option<ProviderError>>,
    cost: Cost,
    calls: u32,
    /// Bills successful calls as this provider, with this estimate.
    billed_as: Option<(Provider, Option<Cost>)>,
    /// The tokens each successful call reports.
    tokens: Option<Tokens>,
}

impl Script {
    pub fn new() -> Self {
        Self::default()
    }

    /// The next `times` calls fail with `error`; later calls succeed again.
    pub fn fail_next(&self, times: u32, error: ProviderError) {
        let mut state = self.lock();
        for _ in 0..times {
            state.failures.push_back(Some(error.clone()));
        }
    }

    /// The next `times` calls succeed, before any failure queued after
    /// this. With [`Script::fail_next`], it makes a later call fail, e.g.
    /// the second Line's voice.
    pub fn pass_next(&self, times: u32) {
        let mut state = self.lock();
        for _ in 0..times {
            state.failures.push_back(None);
        }
    }

    /// Every successful call from now on reports `cost`.
    pub fn charge(&self, cost: Cost) {
        self.lock().cost = cost;
    }

    /// Every successful call from now on is billed as `provider` with
    /// `estimate`, e.g. the Claude subscription: `$0`, and what the call
    /// would have cost at API prices.
    pub fn bill_as(&self, provider: Provider, estimate: Option<Cost>) {
        self.lock().billed_as = Some((provider, estimate));
    }

    /// Every successful call from now on reports using `tokens`, as an
    /// LLM Custom server does.
    pub fn report_tokens(&self, tokens: Tokens) {
        self.lock().tokens = Some(tokens);
    }

    /// What a successful call reports now.
    pub fn cost(&self) -> Cost {
        self.lock().cost
    }

    /// How many calls were made so far, failed ones included.
    pub fn calls(&self) -> u32 {
        self.lock().calls
    }

    /// Counts a call and says how it goes: the cost to report, or the error.
    fn call(&self) -> Result<Cost, ProviderError> {
        let mut state = self.lock();
        state.calls += 1;
        match state.failures.pop_front().flatten() {
            Some(error) => Err(error),
            None => Ok(state.cost),
        }
    }

    fn bill<T>(
        &self,
        provider: Provider,
        value: impl FnOnce() -> T,
    ) -> Result<Billed<T>, ProviderError> {
        let cost = self.call()?;
        let (provider, estimate) = self.lock().billed_as.unwrap_or((provider, None));
        let tokens = self.lock().tokens;
        Ok(Billed {
            value: value(),
            provider,
            cost,
            estimate,
            tokens,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ScriptState> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Stands in for Claude: writes a placeholder Story that fills the Word
/// Budget and plays every Story Template beat, checks it, and writes a
/// Publish Kit from it.
///
/// A revision keeps the Story's shape and works the feedback into every
/// visual description, so a test can tell the revised Story apart. The
/// check reports each avoid-list topic the Story mentions as a Content Rule
/// violation, and the factual claims set with [`StandInWriter::claim`].
#[derive(Debug, Clone, Default)]
pub struct StandInWriter {
    script: Script,
    claims: Arc<Mutex<Vec<FactualClaim>>>,
    publish_kit_briefs: Arc<Mutex<Vec<PublishKitBrief>>>,
    story_briefs: Arc<Mutex<Vec<StoryBrief>>>,
    scene_briefs: Arc<Mutex<Vec<SceneBriefsBrief>>>,
    scene_codes: Arc<Mutex<SceneCodes>>,
    speakers: Arc<Mutex<Vec<Option<String>>>>,
    tasks: Arc<Mutex<Vec<&'static str>>>,
}

/// What the stand-in writer was asked for Coded Scenes, and the answers a
/// test scripted.
#[derive(Debug, Default)]
struct SceneCodes {
    written: Vec<SceneCodeBrief>,
    fixed: Vec<SceneCodeFix>,
    next_html: VecDeque<String>,
    next_fixes: VecDeque<String>,
}

impl StandInWriter {
    /// The writing tasks it was asked for, in order: `write_story`,
    /// `check_story`, `fit_story`, `write_publish_kit`, `propose_ideas`.
    pub fn tasks(&self) -> Vec<&'static str> {
        self.tasks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn asked(&self, task: &'static str) {
        self.tasks
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(task);
    }

    /// Every Story brief it was given (first Stories and revisions), in
    /// order.
    pub fn story_briefs(&self) -> Vec<StoryBrief> {
        self.story_briefs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Every Scene Briefs request it was given (the first writing and each
    /// rewrite), in order.
    pub fn scene_briefs_briefs(&self) -> Vec<SceneBriefsBrief> {
        self.scene_briefs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn scene_codes(&self) -> std::sync::MutexGuard<'_, SceneCodes> {
        self.scene_codes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The next Coded Scenes it writes are these HTML files, in order;
    /// after them it writes [`placeholder_scene_html`] again.
    pub fn write_scene_code_next(&self, html: impl IntoIterator<Item = String>) {
        self.scene_codes().next_html.extend(html);
    }

    /// The next fixes (and revisions) answer with these HTML files, in
    /// order; after them a fix returns the HTML it was given.
    pub fn fix_scene_code_next(&self, html: impl IntoIterator<Item = String>) {
        self.scene_codes().next_fixes.extend(html);
    }

    /// Every Scene code request it was given, oldest first.
    pub fn scene_code_briefs(&self) -> Vec<SceneCodeBrief> {
        self.scene_codes().written.clone()
    }

    /// Every fix or revision request it was given, oldest first.
    pub fn scene_code_fixes(&self) -> Vec<SceneCodeFix> {
        self.scene_codes().fixed.clone()
    }

    /// From now on, Stories attribute their Lines to `speakers` in turn
    /// (`None` is the Narrator), starting over after the last. Empty (the
    /// default): the Narrator speaks every Line.
    pub fn set_speakers(&self, speakers: Vec<Option<String>>) {
        *self
            .speakers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = speakers;
    }

    /// Every Publish Kit brief it was given, in order.
    pub fn publish_kit_briefs(&self) -> Vec<PublishKitBrief> {
        self.publish_kit_briefs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    /// From now on, every Story check finds `claims`.
    pub fn claim(&self, claims: Vec<FactualClaim>) {
        *self
            .claims
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = claims;
    }
}

impl Writer for StandInWriter {
    fn write_story<'a>(
        &'a self,
        brief: &'a StoryBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        self.asked("write_story");
        self.story_briefs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(brief.clone());
        let speakers = self
            .speakers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let result = self.script.bill(Provider::Anthropic, || {
            let mut story = placeholder_story(brief);
            let lines = story.scenes.iter_mut().flat_map(|scene| &mut scene.lines);
            for (line, speaker) in lines.zip(speakers.iter().cycle()) {
                line.character.clone_from(speaker);
            }
            story
        });
        Box::pin(std::future::ready(result))
    }

    fn fit_story<'a>(
        &'a self,
        brief: &'a FitBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        self.asked("fit_story");
        let result = self
            .script
            .bill(Provider::Anthropic, || fitted_story(brief));
        Box::pin(std::future::ready(result))
    }

    fn check_story<'a>(
        &'a self,
        brief: &'a StoryCheckBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryCheck>, ProviderError>> {
        self.asked("check_story");
        let claims = self
            .claims
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let result = self.script.bill(Provider::Anthropic, || {
            let text = story_text(&brief.story).to_lowercase();
            StoryCheck {
                rule_violations: brief
                    .avoid
                    .iter()
                    .filter(|topic| text.contains(&topic.to_lowercase()))
                    .map(|topic| format!("Menyebut topik avoid-list: {topic}"))
                    .collect(),
                factual_claims: claims,
            }
        });
        Box::pin(std::future::ready(result))
    }

    fn write_publish_kit<'a>(
        &'a self,
        brief: &'a PublishKitBrief,
    ) -> BoxFuture<'a, Result<Billed<PublishKitDraft>, ProviderError>> {
        self.asked("write_publish_kit");
        self.publish_kit_briefs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(brief.clone());
        let result = self.script.bill(Provider::Anthropic, || PublishKitDraft {
            title: brief.story_title.clone(),
            description: brief.transcript.chars().take(280).collect(),
            hashtags: vec!["shorts".into(), "dryrun".into()],
        });
        Box::pin(std::future::ready(result))
    }

    fn write_scene_briefs<'a>(
        &'a self,
        brief: &'a SceneBriefsBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<SceneBriefDraft>>, ProviderError>> {
        self.asked("write_scene_briefs");
        let version = {
            let mut asked = self
                .scene_briefs
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            asked.push(brief.clone());
            asked.len()
        };
        let result = self.script.bill(Provider::Anthropic, || {
            placeholder_scene_briefs(brief, version)
        });
        Box::pin(std::future::ready(result))
    }

    fn write_scene_code<'a>(
        &'a self,
        brief: &'a SceneCodeBrief,
    ) -> BoxFuture<'a, Result<Billed<SceneCode>, ProviderError>> {
        self.asked("write_scene_code");
        let result = self.script.bill(Provider::Anthropic, || {
            let mut codes = self.scene_codes();
            codes.written.push(brief.clone());
            let html = codes
                .next_html
                .pop_front()
                .unwrap_or_else(|| placeholder_scene_html(brief));
            SceneCode {
                html,
                notes: "stand-in".to_owned(),
            }
        });
        Box::pin(std::future::ready(result))
    }

    fn fix_scene_code<'a>(
        &'a self,
        fix: &'a SceneCodeFix,
    ) -> BoxFuture<'a, Result<Billed<SceneCode>, ProviderError>> {
        self.asked("fix_scene_code");
        let result = self.script.bill(Provider::Anthropic, || {
            let mut codes = self.scene_codes();
            codes.fixed.push(fix.clone());
            let html = codes
                .next_fixes
                .pop_front()
                .unwrap_or_else(|| fix.html.clone());
            SceneCode {
                html,
                notes: "stand-in".to_owned(),
            }
        });
        Box::pin(std::future::ready(result))
    }

    fn propose_ideas<'a>(
        &'a self,
        brief: &'a IdeaBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<IdeaDraft>>, ProviderError>> {
        self.asked("propose_ideas");
        let result = self
            .script
            .bill(Provider::Anthropic, || placeholder_ideas(brief));
        Box::pin(std::future::ready(result))
    }
}

/// A Coded Scene that follows the contract without WebGL, so a test renders
/// it fast: the Brief's words fade in over the Scene's length.
pub fn placeholder_scene_html(brief: &SceneCodeBrief) -> String {
    let words: String = brief
        .blocks
        .iter()
        .map(|block| {
            let escaped = block
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            format!("<p>{escaped}</p>")
        })
        .collect();
    format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\"><style>\
         body{{margin:0;background:#101830;color:#fff;font:64px sans-serif}}\
         p{{margin:40px}}</style></head><body>{words}<script>\
         window.DURATION = {seconds};\
         window.seek = (t) => {{ document.body.style.opacity = String(Math.min(1, t / 0.7)); }};\
         </script></body></html>\n",
        seconds = brief.duration_seconds,
    )
}

/// A Brief per Scene: the Story's visual description as the idea (marked
/// with the `version` of the request from the second one on, so a rewrite
/// can be told from the first writing), the opening words of the Lines as
/// the on-screen blocks, and the camera moves and Scene Kit parts in turn.
fn placeholder_scene_briefs(brief: &SceneBriefsBrief, version: usize) -> Vec<SceneBriefDraft> {
    brief
        .scenes
        .iter()
        .enumerate()
        .map(|(index, scene)| {
            let words: Vec<&str> = scene
                .lines
                .iter()
                .flat_map(|(_, text)| text.split_whitespace())
                .collect();
            let mut blocks: Vec<String> = words
                .chunks(brief.max_words.clamp(1, 4))
                .take(brief.max_blocks.clamp(1, 3))
                .map(|chunk| chunk.join(" "))
                .collect();
            if blocks.is_empty() {
                blocks.push(format!("Scene {}", index + 1));
            }
            let idea = if version > 1 {
                format!("{} · versi {version}", scene.visual_description)
            } else {
                scene.visual_description.clone()
            };
            SceneBriefDraft {
                idea,
                blocks,
                camera: brief
                    .cameras
                    .get(index % brief.cameras.len().max(1))
                    .cloned()
                    .unwrap_or_default(),
                parts: brief
                    .parts
                    .get(index % brief.parts.len().max(1))
                    .map(|part| part.name.clone())
                    .into_iter()
                    .collect(),
                character: scene.lines.iter().find_map(|(speaker, _)| speaker.clone()),
            }
        })
        .collect()
}

/// `brief.count` Ideas, one per trend signal in turn (a second angle once
/// the signals run out), numbered on from the Ideas rejected before so a new
/// research run never repeats them. Trend strength falls with each Idea;
/// Novelty is how few of its words the Niche's past videos share.
fn placeholder_ideas(brief: &IdeaBrief) -> Vec<IdeaDraft> {
    let fallback = TrendSignal {
        kind: SignalKind::Web,
        title: brief.content_direction.trim().to_owned(),
        url: None,
        note: "Tidak ada sinyal tren".into(),
    };
    let signals: Vec<&TrendSignal> = if brief.signals.is_empty() {
        vec![&fallback]
    } else {
        brief.signals.iter().collect()
    };
    let guidance = brief
        .guidance
        .as_deref()
        .map(str::trim)
        .filter(|guidance| !guidance.is_empty())
        .map(|guidance| format!(" · {guidance}"))
        .unwrap_or_default();
    (0..brief.count as usize)
        .map(|i| {
            let n = i + brief.rejected.len();
            let signal = signals[n % signals.len()];
            let angle = n / signals.len();
            let title = if angle == 0 {
                format!("{}{guidance}", signal.title)
            } else {
                format!("{} (sudut {}){guidance}", signal.title, angle + 1)
            };
            let novelty = 100 - similarity(&title, &brief.past_videos);
            let evidence: Vec<Evidence> = (0..signals.len().min(3))
                .map(|k| signals[(n + k) % signals.len()])
                .map(|signal| Evidence {
                    kind: signal.kind,
                    text: format!("{} · {}", signal.title, signal.note),
                    url: signal.url.clone(),
                })
                .collect();
            let step = u8::try_from(i).unwrap_or(u8::MAX);
            IdeaDraft {
                angle: format!("Dari sudut pandang saksi pertama. {}", signal.note),
                source_label: match signal.kind {
                    SignalKind::Web => "Trending · Berita",
                    SignalKind::Video => "Trending · YouTube",
                    SignalKind::Discussion => "Trending · Forum",
                }
                .into(),
                trend: 95u8.saturating_sub(step.saturating_mul(4)).max(30),
                niche_fit: 70 + (step.saturating_mul(7) % 25),
                novelty,
                reasoning: format!("{} sumber membahasnya minggu ini.", evidence.len()),
                evidence,
                title,
            }
        })
        .collect()
}

/// How much of `title` the most similar of `others` repeats, 0–100: the
/// share of the shorter one's words (three letters or more) both share.
fn similarity(title: &str, others: &[String]) -> u8 {
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|word| word.chars().count() >= 3 && !word.chars().all(|c| c.is_ascii_digit()))
            .map(str::to_lowercase)
            .collect()
    };
    let mine = words(title);
    others
        .iter()
        .map(|other| {
            let theirs = words(other);
            let shorter = mine.len().min(theirs.len());
            if shorter == 0 {
                return 0;
            }
            let shared = mine.iter().filter(|word| theirs.contains(word)).count();
            u8::try_from(shared.min(shorter) * 100 / shorter).unwrap_or(100)
        })
        .max()
        .unwrap_or(0)
}

/// Stands in for a trend source: a few placeholder signals about the
/// Niche's content direction, or the ones a test sets. Clones share their
/// script, signals, and record of briefs.
#[derive(Debug, Clone)]
pub struct StandInTrends {
    kind: TrendSourceKind,
    script: Script,
    signals: Arc<Mutex<Option<Vec<TrendSignal>>>>,
    briefs: Arc<Mutex<Vec<TrendBrief>>>,
}

impl StandInTrends {
    pub fn new(kind: TrendSourceKind) -> Self {
        Self {
            kind,
            script: Script::default(),
            signals: Arc::default(),
            briefs: Arc::default(),
        }
    }

    /// Stands in for Claude with web search: four pages and threads.
    pub fn web_search() -> Self {
        Self::new(TrendSourceKind::WebSearch)
    }

    /// Stands in for the YouTube Data API: three videos.
    pub fn youtube() -> Self {
        Self::new(TrendSourceKind::YouTube)
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    /// From now on, every run finds `signals`.
    pub fn set_signals(&self, signals: Vec<TrendSignal>) {
        *self
            .signals
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(signals);
    }

    /// Every brief so far, oldest first, failed calls included.
    pub fn briefs(&self) -> Vec<TrendBrief> {
        self.briefs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn placeholder_signals(&self, brief: &TrendBrief) -> Vec<TrendSignal> {
        let topic: String = brief.content_direction.trim().chars().take(48).collect();
        let topic = topic.trim_end_matches('.');
        match self.kind {
            TrendSourceKind::WebSearch => (1..=4)
                .map(|n| TrendSignal {
                    kind: if n % 2 == 0 {
                        SignalKind::Discussion
                    } else {
                        SignalKind::Web
                    },
                    title: format!("{topic}: kisah viral nomor {n}"),
                    url: Some(format!("https://example.com/tren/{n}")),
                    note: format!("Dibahas {} kali minggu ini", n * 120),
                })
                .collect(),
            TrendSourceKind::YouTube => (1..=3)
                .map(|n| TrendSignal {
                    kind: SignalKind::Video,
                    title: format!("{topic}: video populer nomor {n}"),
                    url: Some(format!("https://www.youtube.com/watch?v=standin{n}")),
                    note: format!("{} rb views", n * 150),
                })
                .collect(),
        }
    }
}

impl TrendSource for StandInTrends {
    fn kind(&self) -> TrendSourceKind {
        self.kind
    }

    fn gather<'a>(
        &'a self,
        brief: &'a TrendBrief,
    ) -> BoxFuture<'a, Result<Billed<Trends>, ProviderError>> {
        self.briefs
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(brief.clone());
        let set = self
            .signals
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let provider = match self.kind {
            TrendSourceKind::WebSearch => Provider::Anthropic,
            TrendSourceKind::YouTube => Provider::YouTube,
        };
        let result = self.script.bill(provider, || {
            let signals = set.unwrap_or_else(|| self.placeholder_signals(brief));
            Trends {
                sources_read: u32::try_from(signals.len()).unwrap_or(u32::MAX),
                signals,
            }
        });
        Box::pin(std::future::ready(result))
    }
}

/// Every visual description and Line of `story`, one per line.
fn story_text(story: &StoryDraft) -> String {
    let mut text = story.title.clone();
    for scene in &story.scenes {
        text.push('\n');
        text.push_str(&scene.visual_description);
        for line in &scene.lines {
            text.push('\n');
            text.push_str(&line.text);
        }
    }
    text
}

/// Seconds of video per stand-in Scene.
const SECONDS_PER_SCENE: u32 = 8;

fn placeholder_story(brief: &StoryBrief) -> StoryDraft {
    // At least one Scene per beat, so every beat is played.
    let fewest = u32::try_from(brief.beats.len()).unwrap_or(0).max(2);
    let scene_count = (brief.duration_seconds / SECONDS_PER_SCENE).clamp(fewest.min(12), 12);
    let lines_per_scene = if brief.duration_seconds >= 30 { 2 } else { 1 };
    let line_count = scene_count * lines_per_scene;
    let mut next_word = vocabulary(&brief.language).iter().cycle();
    let budget = brief.word_budget.max(line_count);
    let feedback = brief
        .revision
        .as_ref()
        .map(|revision| format!(" · {}", revision.feedback.trim()))
        .unwrap_or_default();
    let beats = &brief.beats;
    let scenes = (0..scene_count)
        .map(|scene| {
            // Spread the beats over the Scenes in order.
            let beat = (!beats.is_empty()).then(|| {
                beats[scene as usize * beats.len() / scene_count as usize]
                    .name
                    .clone()
            });
            SceneDraft {
                title: format!("Scene {}", scene + 1),
                beat,
                visual_description: format!("Scene {}: {}{feedback}", scene + 1, brief.idea),
                sound_effects: if brief.sound_effects {
                    placeholder_sound_effects(scene)
                } else {
                    Vec::new()
                },
                lines: (0..lines_per_scene)
                    .map(|line| {
                        let index = scene * lines_per_scene + line;
                        // Spread the budget evenly; earlier Lines take the remainder.
                        let words = budget / line_count + u32::from(index < budget % line_count);
                        let text = (0..words)
                            .filter_map(|_| next_word.next())
                            .copied()
                            .collect::<Vec<_>>()
                            .join(" ");
                        LineDraft {
                            character: None,
                            text,
                            delivery: Some(STAND_IN_DELIVERY.to_owned()),
                        }
                    })
                    .collect(),
            }
        })
        .collect();
    let title: String = brief.idea.chars().take(80).collect();
    StoryDraft {
        title: if brief.revision.is_some() {
            format!("{title} (revisi)")
        } else {
            title
        },
        mood: "misterius".into(),
        scenes,
    }
}

/// The delivery note the stand-in writer gives every Line it writes.
pub const STAND_IN_DELIVERY: &str = "Pelan dan tenang, jeda sebelum kata terakhir.";

/// The delivery note the stand-in writer gives a Line it changes to fit
/// the duration.
pub const STAND_IN_FITTED_DELIVERY: &str = "Lebih cepat, tanpa jeda.";

/// What the stand-in writer's Sound Effects sound like, in turn.
pub const STAND_IN_SOUND_EFFECTS: [&str; 3] = [
    "Langkah kaki di lorong",
    "Pintu besi berderit",
    "Notifikasi HP",
];

/// Every other Scene (the first, third, ...) calls for one Sound Effect,
/// 1.5 s long, with its first Line: the first Scene's lands on the Story's
/// second word (`itu` in Indonesian), the others as their Line starts.
fn placeholder_sound_effects(scene: u32) -> Vec<SoundEffectDraft> {
    if !scene.is_multiple_of(2) {
        return Vec::new();
    }
    let description = STAND_IN_SOUND_EFFECTS[(scene / 2) as usize % STAND_IN_SOUND_EFFECTS.len()];
    vec![SoundEffectDraft {
        description: description.to_owned(),
        line: 0,
        word: (scene == 0).then(|| SOUND_EFFECT_WORD.to_owned()),
        duration_ms: 1_500,
    }]
}

/// The word the stand-in writer's first Sound Effect lands on.
const SOUND_EFFECT_WORD: &str = "itu";

fn vocabulary(language: &str) -> &'static [&'static str] {
    match language {
        "en" => &[
            "the", "night", "was", "quiet", "until", "a", "voice", "called", "from", "the", "dark",
            "road",
        ],
        _ => &[
            "malam",
            "itu",
            "sunyi",
            "sampai",
            "terdengar",
            "suara",
            "memanggil",
            "dari",
            "ujung",
            "jalan",
            "yang",
            "gelap",
        ],
    }
}

/// The Story at about `brief.word_target` words, changing as few Lines as
/// possible: words come off the last Lines first (each keeps one), and new
/// words go onto the last Line.
fn fitted_story(brief: &FitBrief) -> StoryDraft {
    let mut story = brief.story.clone();
    let count = |text: &str| u32::try_from(text.split_whitespace().count()).unwrap_or(u32::MAX);
    let current: u32 = story
        .scenes
        .iter()
        .flat_map(|scene| &scene.lines)
        .map(|line| count(&line.text))
        .sum();
    let mut lines: Vec<&mut LineDraft> = story
        .scenes
        .iter_mut()
        .flat_map(|scene| scene.lines.iter_mut())
        .collect();
    if brief.word_target < current {
        let mut surplus = (current - brief.word_target) as usize;
        for line in lines.iter_mut().rev() {
            if surplus == 0 {
                break;
            }
            let words: Vec<&str> = line.text.split_whitespace().collect();
            let keep = words.len().saturating_sub(surplus).max(1);
            surplus -= words.len() - keep;
            if keep < words.len() {
                line.text = words[..keep].join(" ");
                line.delivery = Some(STAND_IN_FITTED_DELIVERY.to_owned());
            }
        }
    } else if brief.word_target > current
        && let Some(last) = lines.last_mut()
    {
        let extra = (brief.word_target - current) as usize;
        let more = vocabulary(&brief.language).iter().cycle().take(extra);
        let words: Vec<&str> = last.text.split_whitespace().chain(more.copied()).collect();
        last.text = words.join(" ");
        last.delivery = Some(STAND_IN_FITTED_DELIVERY.to_owned());
    }
    story
}

/// Stands in for ElevenLabs (or, [`StandInSpeech::azure`], Azure) speech: a quiet tone per word at a steady pace
/// (by default [`StandInSpeech::MS_PER_WORD`]), with matching word timings.
/// Clones share their script, pace, and record of what was spoken.
#[derive(Debug, Clone)]
pub struct StandInSpeech {
    script: Script,
    provider: Provider,
    ms_per_word: Arc<AtomicU32>,
    spoken: Arc<Mutex<Vec<SpeechRequest>>>,
}

impl Default for StandInSpeech {
    fn default() -> Self {
        Self {
            script: Script::default(),
            provider: Provider::ElevenLabs,
            ms_per_word: Arc::new(AtomicU32::new(Self::MS_PER_WORD)),
            spoken: Arc::default(),
        }
    }
}

impl StandInSpeech {
    /// 2.5 words per second, the Indonesian narration speed.
    pub const MS_PER_WORD: u32 = 400;

    pub fn new() -> Self {
        Self::default()
    }

    /// Stands in for Azure Speech: the same voices, billed to Azure.
    pub fn azure() -> Self {
        Self {
            provider: Provider::AzureSpeech,
            ..Self::default()
        }
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    /// From now on, speak each word in `ms` milliseconds (at least 100),
    /// e.g. slower than the Word Budget assumes.
    pub fn set_ms_per_word(&self, ms: u32) {
        self.ms_per_word.store(ms.max(100), Ordering::Relaxed);
    }

    /// Every Line voiced so far, in order (failed calls excluded).
    pub fn spoken(&self) -> Vec<SpeechRequest> {
        self.spoken
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

const SAMPLE_RATE: u32 = 22_050;

impl Speech for StandInSpeech {
    fn speak<'a>(
        &'a self,
        request: &'a SpeechRequest,
    ) -> BoxFuture<'a, Result<Billed<Voiced>, ProviderError>> {
        let pace = self.ms_per_word.load(Ordering::Relaxed);
        let result = self.script.bill(self.provider, || {
            self.spoken
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(request.clone());
            let words: Vec<&str> = request.text.split_whitespace().collect();
            let timings: Vec<WordTiming> = words
                .iter()
                .zip(0u32..)
                .map(|(word, i)| WordTiming {
                    word: (*word).to_owned(),
                    start_ms: i * pace,
                    end_ms: i * pace + pace - 40,
                })
                .collect();
            let duration_ms = u32::try_from(words.len().max(1))
                .unwrap_or(u32::MAX)
                .saturating_mul(pace);
            let word_samples = (SAMPLE_RATE * (pace - 40) / 1000) as usize;
            let gap_samples = (SAMPLE_RATE * 40 / 1000) as usize;
            let mut samples = Vec::new();
            for _ in 0..words.len().max(1) {
                samples.extend(encode::tone(330.0, 0.08, word_samples, SAMPLE_RATE));
                samples.extend(std::iter::repeat_n(0, gap_samples));
            }
            Voiced {
                audio: Media {
                    bytes: encode::wav(&samples, SAMPLE_RATE),
                    extension: "wav",
                },
                duration_ms,
                words: timings,
            }
        });
        Box::pin(std::future::ready(result))
    }
}

/// Stands in for fal.ai images: a dark red gradient PNG at a quarter of the
/// requested size, tinted by the prompt so Scenes differ. It quotes the
/// cost its script reports, and keeps every request it was sent.
#[derive(Debug, Clone, Default)]
pub struct StandInImages {
    script: Script,
    requests: Arc<Mutex<Vec<ImageRequest>>>,
}

impl StandInImages {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    /// Every request so far, oldest first, failed ones included.
    pub fn requests(&self) -> Vec<ImageRequest> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl ImageGenerator for StandInImages {
    fn generate<'a>(
        &'a self,
        request: &'a ImageRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.clone());
        let result = self.script.bill(Provider::Fal, || {
            let width = (request.width / 4).max(16);
            let height = (request.height / 4).max(16);
            let tint = request.prompt.bytes().fold(0u32, |hash, byte| {
                hash.wrapping_mul(31).wrapping_add(u32::from(byte))
            });
            let green = (tint % 40) as u8;
            let blue = ((tint / 40) % 40) as u8;
            Media {
                bytes: encode::png(width, height, |_, y| {
                    let shade = 1.0 - y as f32 / height as f32;
                    [
                        (40.0 + 140.0 * shade) as u8,
                        (f32::from(green) * shade) as u8,
                        (f32::from(blue) * shade) as u8,
                    ]
                }),
                extension: "png",
            }
        });
        Box::pin(std::future::ready(result))
    }

    fn quote(&self, _request: &ImageRequest) -> Cost {
        self.script.cost()
    }
}

/// Stands in for fal.ai video: an MP4 clip of the first frame it is given,
/// its colours slowly shifting, at a quarter of the requested size and
/// 24 fps, with a 1 kHz tone on its own audio track (which the Compositor
/// must discard). Like a real model it
/// makes clips of whole seconds, at most [`StandInVideo::longest_clip`]
/// long (5 s unless set), so the Compositor trims and joins them. Each
/// clip costs and quotes what its script reports, whatever its length.
/// Needs `ffmpeg` on `PATH`.
#[derive(Debug, Clone)]
pub struct StandInVideo {
    script: Script,
    requests: Arc<Mutex<Vec<VideoRequest>>>,
    longest: Arc<Mutex<Duration>>,
}

impl Default for StandInVideo {
    fn default() -> Self {
        Self {
            script: Script::new(),
            requests: Arc::default(),
            longest: Arc::new(Mutex::new(Duration::from_secs(5))),
        }
    }
}

impl StandInVideo {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    /// Clips are at most `longest` long from now on.
    pub fn set_longest_clip(&self, longest: Duration) {
        *self
            .longest
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = longest;
    }

    /// Every request so far, oldest first, failed ones included.
    pub fn requests(&self) -> Vec<VideoRequest> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn longest(&self) -> Duration {
        *self
            .longest
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    async fn make(&self, request: &VideoRequest) -> Result<Billed<Media>, ProviderError> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.clone());
        let cost = self.script.call()?;
        let longest = self.longest().as_secs().max(1);
        let seconds = request
            .duration
            .as_secs_f64()
            .ceil()
            .clamp(1.0, longest as f64);
        // Even sizes, as H.264 wants them.
        let width = (request.width / 4).max(16) & !1;
        let height = (request.height / 4).max(16) & !1;
        static CLIPS: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            "stand-in-clip-{}-{}",
            std::process::id(),
            CLIPS.fetch_add(1, Ordering::Relaxed)
        );
        let frame = std::env::temp_dir().join(format!("{name}.{}", request.image.extension));
        let file = std::env::temp_dir().join(format!("{name}.mp4"));
        tokio::fs::write(&frame, &request.image.bytes)
            .await
            .map_err(|error| ProviderError::fatal(format!("stand-in video: {error}")))?;
        let output = tokio::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-hide_banner",
                "-loglevel",
                "error",
                "-loop",
                "1",
                "-framerate",
            ])
            .args(["24", "-t", &seconds.to_string(), "-i"])
            .arg(&frame)
            .args(["-f", "lavfi", "-i"])
            .arg(format!("sine=f=1000:d={seconds}"))
            .args(["-vf"])
            .arg(format!(
                "scale={width}:{height}:force_original_aspect_ratio=increase,\
                 crop={width}:{height},hue=h=20*t,format=yuv420p"
            ))
            .args([
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
            ])
            .arg(&file)
            .kill_on_drop(true)
            .output()
            .await
            .map_err(|error| ProviderError::fatal(format!("stand-in video: {error}")));
        let _ = tokio::fs::remove_file(&frame).await;
        let output = output?;
        if !output.status.success() {
            let _ = tokio::fs::remove_file(&file).await;
            return Err(ProviderError::fatal(format!(
                "stand-in video: ffmpeg failed: {}",
                String::from_utf8_lossy(&output.stderr)
            )));
        }
        let bytes = tokio::fs::read(&file)
            .await
            .map_err(|error| ProviderError::fatal(format!("stand-in video: {error}")))?;
        let _ = tokio::fs::remove_file(&file).await;
        Ok(Billed::new(
            Media {
                bytes,
                extension: "mp4",
            },
            Provider::Fal,
            cost,
        ))
    }
}

impl VideoGenerator for StandInVideo {
    fn generate<'a>(
        &'a self,
        request: &'a VideoRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        Box::pin(self.make(request))
    }

    fn quote(&self, _model: &str, _duration: Duration) -> Cost {
        self.script.cost()
    }

    fn longest_clip(&self, _model: &str) -> Duration {
        self.longest()
    }
}

/// Stands in for Background Music: a soft two-tone drone as long as asked.
/// It keeps every request it was sent.
#[derive(Debug, Clone, Default)]
pub struct StandInMusic {
    script: Script,
    requests: Arc<Mutex<Vec<MusicRequest>>>,
}

impl StandInMusic {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    /// Every request so far, oldest first, failed ones included.
    pub fn requests(&self) -> Vec<MusicRequest> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl MusicSource for StandInMusic {
    fn music<'a>(
        &'a self,
        request: &'a MusicRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.clone());
        let result = self.script.bill(Provider::ElevenLabs, || {
            let samples =
                (u64::from(SAMPLE_RATE) * u64::from(request.duration_ms.max(1000)) / 1000) as usize;
            let low = encode::tone(110.0, 0.05, samples, SAMPLE_RATE);
            let high = encode::tone(164.8, 0.04, samples, SAMPLE_RATE);
            let mixed: Vec<i16> = low
                .iter()
                .zip(&high)
                .map(|(a, b)| a.saturating_add(*b))
                .collect();
            Media {
                bytes: encode::wav(&mixed, SAMPLE_RATE),
                extension: "wav",
            }
        });
        Box::pin(std::future::ready(result))
    }

    fn quote(&self, _request: &MusicRequest) -> Cost {
        self.script.cost()
    }
}

/// Stands in for ElevenLabs sound effects: a 2.5 kHz tone as long as
/// asked. It keeps every request it was sent.
#[derive(Debug, Clone, Default)]
pub struct StandInSoundEffects {
    script: Script,
    requests: Arc<Mutex<Vec<SoundEffectRequest>>>,
}

impl StandInSoundEffects {
    /// The pitch of every stand-in Sound Effect, in Hz.
    pub const FREQUENCY: f32 = 2_500.0;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    /// Every request so far, oldest first, failed ones included.
    pub fn requests(&self) -> Vec<SoundEffectRequest> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl SoundEffects for StandInSoundEffects {
    fn sound_effect<'a>(
        &'a self,
        request: &'a SoundEffectRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.clone());
        let result = self.script.bill(Provider::ElevenLabs, || {
            let samples =
                (u64::from(SAMPLE_RATE) * u64::from(request.duration_ms.max(100)) / 1000) as usize;
            Media {
                bytes: encode::wav(
                    &encode::tone(Self::FREQUENCY, 0.3, samples, SAMPLE_RATE),
                    SAMPLE_RATE,
                ),
                extension: "wav",
            }
        });
        Box::pin(std::future::ready(result))
    }
}

/// How [`StandInAligner`] answers a request.
type Answer = Arc<dyn Fn(&AlignmentRequest) -> Aligned + Send + Sync>;

/// Stands in for ElevenLabs Forced Alignment: by default the words are
/// spread over the take by their length ([`proportional`]) and trusted. A
/// test can set its own answer with [`StandInAligner::answer_with`]. It
/// keeps every request it was sent.
#[derive(Clone, Default)]
pub struct StandInAligner {
    script: Script,
    requests: Arc<Mutex<Vec<AlignmentRequest>>>,
    answer: Arc<Mutex<Option<Answer>>>,
}

impl StandInAligner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    /// Answers every later request with `answer`.
    pub fn answer_with(
        &self,
        answer: impl Fn(&AlignmentRequest) -> Aligned + Send + Sync + 'static,
    ) {
        *self
            .answer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(answer));
    }

    /// Every request so far, oldest first, failed ones included.
    pub fn requests(&self) -> Vec<AlignmentRequest> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl std::fmt::Debug for StandInAligner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StandInAligner")
            .field("script", &self.script)
            .finish_non_exhaustive()
    }
}

impl Aligner for StandInAligner {
    fn align<'a>(
        &'a self,
        request: &'a AlignmentRequest,
    ) -> BoxFuture<'a, Result<Billed<Aligned>, ProviderError>> {
        self.requests
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(request.clone());
        let answer = self
            .answer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let result = self.script.bill(Provider::ElevenLabs, || match answer {
            Some(answer) => answer(request),
            None => Aligned {
                words: proportional(&request.text, request.duration_ms),
                confident: true,
            },
        });
        Box::pin(std::future::ready(result))
    }
}

/// A capability whose real adapter is not plugged in: every call fails
/// fatally, so a Production says so instead of silently using stand-ins.
#[derive(Debug, Clone, Copy, Default)]
pub struct Unavailable;

fn unavailable<T>(capability: &str) -> BoxFuture<'static, Result<Billed<T>, ProviderError>>
where
    T: Send + 'static,
{
    let error = ProviderError::fatal(format!(
        "no real {capability} provider is available yet; use a Dry Run"
    ));
    Box::pin(std::future::ready(Err(error)))
}

impl Writer for Unavailable {
    fn write_story<'a>(
        &'a self,
        _brief: &'a StoryBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        unavailable("writer")
    }

    fn fit_story<'a>(
        &'a self,
        _brief: &'a FitBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        unavailable("writer")
    }

    fn check_story<'a>(
        &'a self,
        _brief: &'a StoryCheckBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryCheck>, ProviderError>> {
        unavailable("writer")
    }

    fn write_publish_kit<'a>(
        &'a self,
        _brief: &'a PublishKitBrief,
    ) -> BoxFuture<'a, Result<Billed<PublishKitDraft>, ProviderError>> {
        unavailable("writer")
    }

    fn write_scene_briefs<'a>(
        &'a self,
        _brief: &'a SceneBriefsBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<SceneBriefDraft>>, ProviderError>> {
        unavailable("writer")
    }

    fn write_scene_code<'a>(
        &'a self,
        _brief: &'a SceneCodeBrief,
    ) -> BoxFuture<'a, Result<Billed<SceneCode>, ProviderError>> {
        unavailable("writer")
    }

    fn fix_scene_code<'a>(
        &'a self,
        _fix: &'a SceneCodeFix,
    ) -> BoxFuture<'a, Result<Billed<SceneCode>, ProviderError>> {
        unavailable("writer")
    }

    fn propose_ideas<'a>(
        &'a self,
        _brief: &'a IdeaBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<IdeaDraft>>, ProviderError>> {
        unavailable("writer")
    }
}

impl Aligner for Unavailable {
    fn align<'a>(
        &'a self,
        _request: &'a AlignmentRequest,
    ) -> BoxFuture<'a, Result<Billed<Aligned>, ProviderError>> {
        unavailable("aligner")
    }
}

impl Speech for Unavailable {
    fn speak<'a>(
        &'a self,
        _request: &'a SpeechRequest,
    ) -> BoxFuture<'a, Result<Billed<Voiced>, ProviderError>> {
        unavailable("speech")
    }
}

impl ImageGenerator for Unavailable {
    fn generate<'a>(
        &'a self,
        _request: &'a ImageRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        unavailable("image")
    }

    fn quote(&self, _request: &ImageRequest) -> Cost {
        Cost::ZERO
    }
}

impl VideoGenerator for Unavailable {
    fn generate<'a>(
        &'a self,
        _request: &'a VideoRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        unavailable("video")
    }

    fn quote(&self, _model: &str, _duration: Duration) -> Cost {
        Cost::ZERO
    }

    fn longest_clip(&self, _model: &str) -> Duration {
        Duration::from_secs(5)
    }
}

impl MusicSource for Unavailable {
    fn music<'a>(
        &'a self,
        _request: &'a MusicRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        unavailable("music")
    }

    fn quote(&self, _request: &MusicRequest) -> Cost {
        Cost::ZERO
    }
}

impl SoundEffects for Unavailable {
    fn sound_effect<'a>(
        &'a self,
        _request: &'a SoundEffectRequest,
    ) -> BoxFuture<'a, Result<Billed<Media>, ProviderError>> {
        unavailable("sound effects")
    }
}

/// Stands in for the Claude Code CLI's token check: answers as scripted
/// ([`crate::claude::TokenCheck::Valid`] until told otherwise) and records
/// the tokens it was asked about. Clones share state.
#[derive(Clone)]
pub struct StandInTokenChecker(Arc<Mutex<(crate::claude::TokenCheck, Vec<String>)>>);

impl Default for StandInTokenChecker {
    fn default() -> Self {
        Self(Arc::new(Mutex::new((
            crate::claude::TokenCheck::Valid,
            Vec::new(),
        ))))
    }
}

impl StandInTokenChecker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every check from now on answers `answer`.
    pub fn answer(&self, answer: crate::claude::TokenCheck) {
        self.lock().0 = answer;
    }

    /// The tokens checked so far, in order.
    pub fn checked(&self) -> Vec<String> {
        self.lock().1.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, (crate::claude::TokenCheck, Vec<String>)> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl crate::claude::TokenChecker for StandInTokenChecker {
    fn check_token<'a>(&'a self, token: &'a str) -> BoxFuture<'a, crate::claude::TokenCheck> {
        let mut state = self.lock();
        state.1.push(token.to_owned());
        let answer = state.0.clone();
        Box::pin(std::future::ready(answer))
    }
}

/// No Claude Code CLI to check a token with (Studio's default until the app
/// plugs in the real one).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoTokenChecker;

impl crate::claude::TokenChecker for NoTokenChecker {
    fn check_token<'a>(&'a self, _token: &'a str) -> BoxFuture<'a, crate::claude::TokenCheck> {
        Box::pin(std::future::ready(crate::claude::TokenCheck::Unavailable {
            reason: "the Claude Code CLI is not configured".into(),
        }))
    }
}
