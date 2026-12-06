//! Claude through the Operator's subscription: the Claude Code CLI run as
//! `claude -p` once per call (ADR-0007).
//!
//! Each call starts the CLI with a fresh, empty home and working directory,
//! a cleared environment that holds the subscription token as
//! `CLAUDE_CODE_OAUTH_TOKEN` (never `ANTHROPIC_API_KEY`, which would take
//! precedence and bill the API), no settings sources, no MCP servers, and
//! only the tools the call needs: `WebSearch` for trend research, `Read`
//! inside the call's own directory for Quality Check images, none
//! otherwise. `--bare` is not used: it ignores the OAuth token.
//!
//! The answer is the CLI's single JSON result (`--output-format json`).
//! The structured answer is its `structured_output` (asked for with
//! `--json-schema`); a result without one is a failure. The result's
//! `total_cost_usd` is what the call would have cost at API prices: the
//! call is charged $0 and that estimate is kept as information.
//!
//! A usage-limit result (`You've hit your session limit · resets 3pm
//! (UTC)`) becomes [`ProviderError::usage_limit`] with the reset time, so
//! the pipeline pauses until then. There is no fallback to the API key.
//!
//! Prompts, schemas, and parsing are the HTTP adapter's (`super`), so both
//! backends write the same Stories.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use time::{Date, Month, OffsetDateTime, Time};
use tokio::io::AsyncWriteExt;

use super::{
    ClaudeModels, ModelPrice, check_prompt, check_schema, content_rules, fit_prompt, ideas_prompt,
    ideas_schema, language_name, parse_check, parse_ideas, parse_publish_kit, parse_story,
    publish_kit_schema, story_prompt, story_schema, story_system,
};
use crate::quality::{QualityChecker, QualityRequest, Verdict};
use crate::research::{
    IdeaBrief, IdeaDraft, SignalKind, TrendBrief, TrendSignal, TrendSource, TrendSourceKind, Trends,
};
use crate::writer::{
    FitBrief, PublishKitBrief, PublishKitDraft, StoryBrief, StoryCheck, StoryCheckBrief,
    StoryDraft, Writer,
};
use crate::{Billed, BoxFuture, Cost, KeyStore, Media, Provider, ProviderError};

/// How long one call may take: a Story with thinking can take minutes.
const TIMEOUT: Duration = Duration::from_secs(600);
/// How long the token check on save may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(90);
/// The child's `PATH`: where the CLI and the tools it starts live.
const CHILD_PATH: &str = "/usr/local/bin:/usr/bin:/bin";
/// How long to wait when a usage-limit result names no reset time the
/// adapter can read.
const UNKNOWN_RESET_WAIT: time::Duration = time::Duration::hours(1);
/// Slack after the reset time before the call is made again.
const RESUME_SLACK: time::Duration = time::Duration::minutes(1);
/// Longest note kept per trend signal, in characters.
const NOTE_CHARS: usize = 300;

/// The time now, for reading reset times like `3pm`.
pub type Now = Arc<dyn Fn() -> OffsetDateTime + Send + Sync>;

/// What the CLI said about a subscription token (the check on save).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenCheck {
    /// Claude answered with the token.
    Valid,
    /// The token works, but the subscription's usage limit is reached until
    /// `resets_at`.
    LimitReached { resets_at: OffsetDateTime },
    /// Claude refused the token (`reason` as the CLI gave it).
    Rejected { reason: String },
    /// The CLI could not be run or Claude could not be reached, so the token
    /// is neither good nor bad yet.
    Unavailable { reason: String },
}

/// Checks a subscription token before it is saved.
pub trait TokenChecker: Send + Sync + 'static {
    fn check_token<'a>(&'a self, token: &'a str) -> BoxFuture<'a, TokenCheck>;
}

/// The tools one call may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tools {
    None,
    WebSearch,
    /// `Read`, only inside the call's working directory.
    ReadOwnFiles,
}

/// One call: model, effort, prompts, the answer's schema, the tools, and
/// files to put in the call's working directory.
struct Call<'a> {
    model: &'a str,
    effort: &'static str,
    system: &'a str,
    prompt: String,
    schema: Value,
    tools: Tools,
    files: Vec<(String, &'a [u8])>,
    timeout: Duration,
}

/// Why a call did not answer.
enum Failure {
    /// Claude refused the token.
    Auth(String),
    Other(ProviderError),
}

impl From<ProviderError> for Failure {
    fn from(error: ProviderError) -> Self {
        Failure::Other(error)
    }
}

impl From<Failure> for ProviderError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Auth(reason) => ProviderError::fatal(format!(
                "Claude rejected the subscription token ({reason}); paste a new one from \
                 `claude setup-token` in Settings → Claude"
            )),
            Failure::Other(error) => error,
        }
    }
}

/// The real writer, Quality Check, and web search trend source on the
/// Claude Code CLI with the Operator's subscription.
#[derive(Clone)]
pub struct ClaudeCli {
    program: PathBuf,
    keys: Arc<dyn KeyStore>,
    models: ClaudeModels,
    /// Quality Check and trend research.
    light_model: ModelPrice,
    now: Now,
}

impl std::fmt::Debug for ClaudeCli {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaudeCli")
            .field("program", &self.program)
            .field("models", &self.models)
            .finish_non_exhaustive()
    }
}

impl ClaudeCli {
    /// The CLI at `program` (e.g. `claude`, found on the child's `PATH`),
    /// with the subscription token from `keys`.
    pub fn new(program: impl Into<PathBuf>, keys: Arc<dyn KeyStore>) -> Self {
        Self {
            program: program.into(),
            keys,
            models: ClaudeModels::default(),
            light_model: ModelPrice::sonnet(),
            now: Arc::new(OffsetDateTime::now_utc),
        }
    }

    /// Uses `models` instead of the default ones.
    pub fn with_models(mut self, models: ClaudeModels) -> Self {
        self.models = models;
        self
    }

    /// Reads reset times against `now` instead of the system clock.
    pub fn with_now(mut self, now: Now) -> Self {
        self.now = now;
        self
    }

    /// Runs `call` with the saved token; `structured_output` and the
    /// estimate.
    async fn ask(&self, call: Call<'_>) -> Result<Billed<Value>, ProviderError> {
        let token = self
            .keys
            .api_key(Provider::ClaudeSubscription)
            .await?
            .filter(|token| !token.trim().is_empty())
            .ok_or_else(|| {
                ProviderError::fatal(
                    "no Claude subscription token is saved; paste one in Settings → Claude",
                )
            })?;
        Ok(self.run(&token, call).await?)
    }

    async fn run(&self, token: &str, call: Call<'_>) -> Result<Billed<Value>, Failure> {
        let scratch = Scratch::create()?;
        for (name, bytes) in &call.files {
            std::fs::write(scratch.work.join(name), bytes).map_err(|error| {
                ProviderError::fatal(format!("could not write a file for Claude: {error}"))
            })?;
        }
        let schema = call.schema.to_string();
        let (tools, allowed) = match call.tools {
            Tools::None => ("", None),
            Tools::WebSearch => ("WebSearch", Some("WebSearch")),
            Tools::ReadOwnFiles => ("Read", Some("Read(./**)")),
        };
        let mut command = tokio::process::Command::new(&self.program);
        command
            .env_clear()
            .env("PATH", CHILD_PATH)
            .env("HOME", &scratch.home)
            .env("CLAUDE_CONFIG_DIR", scratch.home.join(".claude"))
            .env("TZ", "UTC")
            .env("LANG", "C.UTF-8")
            .env("DISABLE_AUTOUPDATER", "1")
            .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
            .env("CLAUDE_CODE_OAUTH_TOKEN", token)
            .current_dir(&scratch.work)
            .args(["-p", "--output-format", "json", "--no-session-persistence"])
            .args(["--model", call.model, "--effort", call.effort])
            .args(["--setting-sources", "", "--strict-mcp-config"])
            .args(["--disable-slash-commands", "--permission-mode", "dontAsk"])
            .args(["--system-prompt", call.system, "--json-schema", &schema])
            .args(["--tools", tools]);
        if let Some(allowed) = allowed {
            command.args(["--allowedTools", allowed]);
        }
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = command.spawn().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                ProviderError::fatal(format!(
                    "the Claude Code CLI is not installed ({} not found)",
                    self.program.display()
                ))
            } else {
                ProviderError::retryable(format!("could not start the Claude Code CLI: {error}"))
            }
        })?;
        if let Some(mut stdin) = child.stdin.take() {
            // The CLI reads the whole prompt before it answers. A CLI that
            // exits early closes the pipe; its result says why.
            let _ = stdin.write_all(call.prompt.as_bytes()).await;
            let _ = stdin.shutdown().await;
        }
        let output = tokio::time::timeout(call.timeout, child.wait_with_output())
            .await
            .map_err(|_| ProviderError::retryable("Claude (CLI) did not answer in time"))?
            .map_err(|error| {
                ProviderError::retryable(format!("the Claude Code CLI failed: {error}"))
            })?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let Some(result) = last_json(&stdout) else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr.trim().lines().last().unwrap_or("no output");
            return Err(ProviderError::retryable(format!(
                "the Claude Code CLI gave no JSON result ({}): {}",
                output.status,
                redact(detail, token)
            ))
            .into());
        };
        self.read_result(&result, token)
    }

    /// The structured answer and estimate of a CLI result, or why there is
    /// none.
    fn read_result(&self, result: &Value, token: &str) -> Result<Billed<Value>, Failure> {
        let text = redact(
            result
                .get("result")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim(),
            token,
        );
        let is_error = result.get("is_error").and_then(Value::as_bool) == Some(true)
            || result.get("subtype").and_then(Value::as_str) != Some("success");
        if is_error {
            return Err(self.failure(result, &text));
        }
        let estimate = result
            .get("total_cost_usd")
            .and_then(Value::as_f64)
            .map(usd);
        match result.get("structured_output") {
            Some(value) if !value.is_null() => Ok(Billed {
                value: value.clone(),
                provider: Provider::ClaudeSubscription,
                cost: Cost::ZERO,
                estimate,
            }),
            _ => Err(ProviderError::retryable(
                "Claude's answer has no structured_output (the CLI answered without the schema)",
            )
            .into()),
        }
    }

    fn failure(&self, result: &Value, text: &str) -> Failure {
        let field = |name: &str| result.get(name).and_then(Value::as_str).unwrap_or_default();
        let status = result.get("api_error_status").and_then(Value::as_u64);
        let api_error = field("api_error");
        let reason = if text.is_empty() {
            field("subtype").to_owned()
        } else {
            text.to_owned()
        };
        if is_usage_limit(api_error, text) {
            let now = (self.now)();
            let resets_at = reset_time(text, now).unwrap_or(now + UNKNOWN_RESET_WAIT);
            let resume = resets_at.max(now) + RESUME_SLACK;
            return Failure::Other(ProviderError::usage_limit(
                format!("Claude subscription usage limit reached: {reason}"),
                resume,
            ));
        }
        let auth = status == Some(401)
            || field("api_error_type") == "authentication_error"
            || matches!(api_error, "no_credential" | "token_revoked")
            || text.starts_with("Not logged in")
            || text.starts_with("Failed to authenticate");
        if auth {
            return Failure::Auth(reason);
        }
        let message = format!("Claude (CLI): {reason}");
        if field("stop_reason") == "refusal" {
            return Failure::Other(ProviderError::fatal(format!(
                "Claude declined to write this: {reason}"
            )));
        }
        match status {
            Some(429 | 408 | 500..=599) | None => Failure::Other(ProviderError::retryable(message)),
            Some(_) => Failure::Other(ProviderError::fatal(message)),
        }
    }

    /// Checks `token` with one minimal call.
    async fn check_now(&self, token: &str) -> TokenCheck {
        let call = Call {
            model: &self.light_model.model,
            effort: "low",
            system: "You answer with JSON only.",
            prompt: "Answer with ok set to true.".to_owned(),
            schema: json!({
                "type": "object",
                "properties": { "ok": { "type": "boolean" } },
                "required": ["ok"],
                "additionalProperties": false,
            }),
            tools: Tools::None,
            files: Vec::new(),
            timeout: CHECK_TIMEOUT,
        };
        match self.run(token, call).await {
            Ok(_) => TokenCheck::Valid,
            Err(Failure::Auth(reason)) => TokenCheck::Rejected { reason },
            Err(Failure::Other(error)) => match error.usage_limit_until {
                Some(resets_at) => TokenCheck::LimitReached { resets_at },
                None => TokenCheck::Unavailable {
                    reason: error.message,
                },
            },
        }
    }
}

impl TokenChecker for ClaudeCli {
    fn check_token<'a>(&'a self, token: &'a str) -> BoxFuture<'a, TokenCheck> {
        Box::pin(self.check_now(token.trim()))
    }
}

/// The last line of `stdout` that parses as a JSON object: the result.
fn last_json(stdout: &str) -> Option<Value> {
    if let Ok(value @ Value::Object(_)) = serde_json::from_str::<Value>(stdout.trim()) {
        return Some(value);
    }
    stdout
        .lines()
        .rev()
        .filter_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .find(Value::is_object)
}

fn usd(amount: f64) -> Cost {
    Cost::from_micros((amount * 1_000_000.0).round() as i64)
}

fn redact(text: &str, token: &str) -> String {
    if token.len() >= 8 {
        text.replace(token, "[token]")
    } else {
        text.to_owned()
    }
}

/// Whether a failed result is the subscription's usage limit.
fn is_usage_limit(api_error: &str, text: &str) -> bool {
    api_error == "usage_limit_reached"
        || text.starts_with("You've hit your")
        || text.starts_with("You\u{2019}ve hit your")
        || text.to_lowercase().contains("usage limit reached")
}

/// When the limit in a usage-limit message resets, read against `now`:
///
/// - `You've hit your session limit · resets 3pm (UTC)` and `… resets
///   3:30pm (UTC)`: the next such time (a time that passed less than an
///   hour ago counts as today);
/// - `… resets Dec 9, 3pm (UTC)` and `… resets Dec 9, 2027, 3pm (UTC)`;
/// - the older `Claude AI usage limit reached|1765897200` (Unix seconds).
///
/// The CLI writes times in its time zone, which the adapter sets to UTC;
/// a time in any other zone is not read.
pub fn reset_time(text: &str, now: OffsetDateTime) -> Option<OffsetDateTime> {
    if let Some((_, seconds)) = text.rsplit_once('|')
        && let Ok(seconds) = seconds.trim().parse::<i64>()
    {
        return OffsetDateTime::from_unix_timestamp(seconds).ok();
    }
    let rest = &text[text.find("resets ")? + "resets ".len()..];
    let rest = rest.split(" \u{b7} ").next().unwrap_or(rest).trim();
    let rest = rest.strip_prefix("at ").unwrap_or(rest);
    let (when, zone) = match rest.rsplit_once('(') {
        Some((when, zone)) => (when.trim(), zone.trim_end_matches(')').trim()),
        None => (rest, "UTC"),
    };
    if !matches!(zone, "UTC" | "Etc/UTC" | "GMT" | "Etc/GMT") {
        return None;
    }
    let parts: Vec<&str> = when.split(',').map(str::trim).collect();
    let now = now.to_offset(time::UtcOffset::UTC);
    match parts.as_slice() {
        [clock] => {
            let at = clock_time(clock)?;
            let today = now.date().with_time(at).assume_utc();
            Some(if today > now - time::Duration::hours(1) {
                today
            } else {
                today + time::Duration::days(1)
            })
        }
        [day, clock] => {
            let (month, day) = month_day(day)?;
            let at = clock_time(clock)?;
            let this_year = Date::from_calendar_date(now.year(), month, day)
                .ok()?
                .with_time(at)
                .assume_utc();
            Some(if this_year > now - time::Duration::days(1) {
                this_year
            } else {
                Date::from_calendar_date(now.year() + 1, month, day)
                    .ok()?
                    .with_time(at)
                    .assume_utc()
            })
        }
        [day, year, clock] => {
            let (month, day) = month_day(day)?;
            let year: i32 = year.parse().ok()?;
            Some(
                Date::from_calendar_date(year, month, day)
                    .ok()?
                    .with_time(clock_time(clock)?)
                    .assume_utc(),
            )
        }
        _ => None,
    }
}

/// `3pm`, `3:30pm`, `12am`.
fn clock_time(text: &str) -> Option<Time> {
    let text = text.trim().to_lowercase();
    let (number, pm) = if let Some(number) = text.strip_suffix("pm") {
        (number, true)
    } else {
        (text.strip_suffix("am")?, false)
    };
    let (hour, minute) = match number.trim().split_once(':') {
        Some((hour, minute)) => (hour.parse::<u8>().ok()?, minute.parse::<u8>().ok()?),
        None => (number.trim().parse::<u8>().ok()?, 0),
    };
    if !(1..=12).contains(&hour) {
        return None;
    }
    let hour = match (hour, pm) {
        (12, false) => 0,
        (12, true) => 12,
        (hour, true) => hour + 12,
        (hour, false) => hour,
    };
    Time::from_hms(hour, minute, 0).ok()
}

/// `Dec 9`.
fn month_day(text: &str) -> Option<(Month, u8)> {
    let (month, day) = text.trim().split_once(' ')?;
    let month = match month.to_lowercase().get(..3)? {
        "jan" => Month::January,
        "feb" => Month::February,
        "mar" => Month::March,
        "apr" => Month::April,
        "may" => Month::May,
        "jun" => Month::June,
        "jul" => Month::July,
        "aug" => Month::August,
        "sep" => Month::September,
        "oct" => Month::October,
        "nov" => Month::November,
        "dec" => Month::December,
        _ => return None,
    };
    Some((month, day.trim().parse().ok()?))
}

/// A per-call home and working directory, removed when dropped.
struct Scratch {
    root: PathBuf,
    home: PathBuf,
    work: PathBuf,
}

impl Scratch {
    fn create() -> Result<Self, ProviderError> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "ai-video-claude-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            OffsetDateTime::now_utc().unix_timestamp_nanos()
        ));
        let home = root.join("home");
        let work = root.join("work");
        let created = std::fs::create_dir_all(home.join(".claude"))
            .and_then(|()| std::fs::create_dir_all(&work));
        if let Err(error) = created {
            let _ = std::fs::remove_dir_all(&root);
            return Err(ProviderError::retryable(format!(
                "could not make a directory for the Claude Code CLI: {error}"
            )));
        }
        Ok(Self { root, home, work })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Writer for ClaudeCli {
    fn write_story<'a>(
        &'a self,
        brief: &'a StoryBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        Box::pin(async move {
            let beats: Vec<String> = brief.beats.iter().map(|beat| beat.name.clone()).collect();
            let system = story_system();
            let billed = self
                .ask(Call {
                    model: &self.models.story.model,
                    effort: "high",
                    system: &system,
                    prompt: story_prompt(brief),
                    schema: story_schema(&beats),
                    tools: Tools::None,
                    files: Vec::new(),
                    timeout: TIMEOUT,
                })
                .await?;
            let story = parse_story(&billed.value)?;
            Ok(billed.map(|_| story))
        })
    }

    fn check_story<'a>(
        &'a self,
        brief: &'a StoryCheckBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryCheck>, ProviderError>> {
        Box::pin(async move {
            let billed = self
                .ask(Call {
                    model: &self.models.check.model,
                    effort: "medium",
                    system: "You review short-video Stories for a channel's Content Rules. \
                             Be strict about the rules and literal about what the Story says.",
                    prompt: check_prompt(brief),
                    schema: check_schema(),
                    tools: Tools::None,
                    files: Vec::new(),
                    timeout: TIMEOUT,
                })
                .await?;
            let check = parse_check(&billed.value)?;
            Ok(billed.map(|_| check))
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
            let system = story_system();
            let billed = self
                .ask(Call {
                    model: &self.models.story.model,
                    effort: "medium",
                    system: &system,
                    prompt: fit_prompt(brief),
                    schema: story_schema(&beats),
                    tools: Tools::None,
                    files: Vec::new(),
                    timeout: TIMEOUT,
                })
                .await?;
            let story = parse_story(&billed.value)?;
            Ok(billed.map(|_| story))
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
                .ask(Call {
                    model: &self.models.publish_kit.model,
                    effort: "low",
                    system: "You write upload copy for short videos.",
                    prompt,
                    schema: publish_kit_schema(),
                    tools: Tools::None,
                    files: Vec::new(),
                    timeout: TIMEOUT,
                })
                .await?;
            let kit = parse_publish_kit(&billed.value)?;
            Ok(billed.map(|_| kit))
        })
    }

    fn propose_ideas<'a>(
        &'a self,
        brief: &'a IdeaBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<IdeaDraft>>, ProviderError>> {
        Box::pin(async move {
            let billed = self
                .ask(Call {
                    model: &self.models.ideas.model,
                    effort: "medium",
                    system: "You are the research editor of a faceless short-video channel. You \
                             turn trend research into video Ideas and score them honestly: a \
                             weak trend or a repeat of a past video gets a low score.",
                    prompt: ideas_prompt(brief),
                    schema: ideas_schema(),
                    tools: Tools::None,
                    files: Vec::new(),
                    timeout: TIMEOUT,
                })
                .await?;
            let ideas = parse_ideas(&billed.value)?;
            Ok(billed.map(|_| ideas))
        })
    }
}

impl QualityChecker for ClaudeCli {
    fn check<'a>(
        &'a self,
        request: &'a QualityRequest,
    ) -> BoxFuture<'a, Result<Billed<Verdict>, ProviderError>> {
        Box::pin(async move {
            if request.frames.is_empty() {
                return Err(ProviderError::fatal("nothing to Quality Check: no image"));
            }
            let files: Vec<(String, &[u8])> = request
                .frames
                .iter()
                .enumerate()
                .map(|(index, frame)| (frame_name(index, frame), frame.bytes.as_slice()))
                .collect();
            let list: String = files
                .iter()
                .map(|(name, _)| format!("- ./{name}\n"))
                .collect();
            let prompt = format!(
                "Read each of these image files with the Read tool, in this order:\n{list}\n{}",
                super::quality::prompt(request).replace("above", "listed")
            );
            let billed = self
                .ask(Call {
                    model: &self.light_model.model,
                    effort: "low",
                    system: super::quality::SYSTEM,
                    prompt,
                    schema: super::quality::schema(),
                    tools: Tools::ReadOwnFiles,
                    files,
                    timeout: TIMEOUT,
                })
                .await?;
            let verdict = super::quality::parse(&billed.value)?;
            Ok(billed.map(|_| verdict))
        })
    }
}

/// `frame-1.png`: where frame `index` is written for the CLI to read.
fn frame_name(index: usize, frame: &Media) -> String {
    let extension = match frame.extension {
        "jpeg" => "jpg",
        "jpg" | "png" | "webp" | "gif" => frame.extension,
        _ => "png",
    };
    format!("frame-{}.{extension}", index + 1)
}

impl TrendSource for ClaudeCli {
    fn kind(&self) -> TrendSourceKind {
        TrendSourceKind::WebSearch
    }

    fn gather<'a>(
        &'a self,
        brief: &'a TrendBrief,
    ) -> BoxFuture<'a, Result<Billed<Trends>, ProviderError>> {
        Box::pin(async move {
            let billed = self
                .ask(Call {
                    model: &self.light_model.model,
                    effort: "medium",
                    system: RESEARCH_SYSTEM,
                    prompt: research_prompt(brief),
                    schema: research_schema(),
                    tools: Tools::WebSearch,
                    files: Vec::new(),
                    timeout: TIMEOUT,
                })
                .await?;
            let trends = parse_trends(&billed.value)?;
            Ok(billed.map(|_| trends))
        })
    }
}

const RESEARCH_SYSTEM: &str = "You research trends for a faceless short-video channel. Search \
     the web with the WebSearch tool for what people are talking about right now: news, \
     forums, and social discussion. Report only what your searches show, with the numbers that \
     show it trends (views, comments, shares, dates), and give the URL of the page each finding \
     comes from.";

fn research_prompt(brief: &TrendBrief) -> String {
    let mut prompt = format!(
        "Find what is trending now (since {since}) for this channel.\n\
         Content direction: {direction}\n\
         Audience: {language} speakers in {region}; search in {language}.\n\n\
         Report 5 to 10 concrete trending stories or topics that fit the content direction. \
         For each give the title of the page it comes from, the page's URL, and a note of one \
         or two sentences on why it trends now, with numbers and dates. Also count every \
         distinct page your searches returned as sources_read.\n\n\
         Content Rules the topics must allow:\n{rules}",
        since = brief.since,
        direction = brief.content_direction,
        language = language_name(&brief.language),
        region = brief.region,
        rules = content_rules(&brief.avoid),
    );
    if let Some(guidance) = brief.guidance.as_deref().filter(|g| !g.trim().is_empty()) {
        prompt.push_str(&format!(
            "\nThe Operator's guidance for this research: {}",
            guidance.trim()
        ));
    }
    prompt
}

fn research_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["signals", "sources_read"],
        "properties": {
            "signals": {
                "type": "array",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["title", "url", "note"],
                    "properties": {
                        "title": { "type": "string" },
                        "url": { "type": "string" },
                        "note": { "type": "string" },
                    },
                },
            },
            "sources_read": { "type": "integer" },
        },
    })
}

fn parse_trends(value: &Value) -> Result<Trends, ProviderError> {
    let signals = value
        .get("signals")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            ProviderError::retryable("Claude's trend report does not match the schema")
        })?;
    let mut found: Vec<TrendSignal> = Vec::new();
    for signal in signals {
        let text = |field: &str| {
            signal
                .get(field)
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default()
        };
        let url = text("url");
        if url.is_empty() || found.iter().any(|seen| seen.url.as_deref() == Some(url)) {
            continue;
        }
        let title = if text("title").is_empty() {
            url
        } else {
            text("title")
        };
        found.push(TrendSignal {
            kind: SignalKind::of_url(url),
            title: title.to_owned(),
            url: Some(url.to_owned()),
            note: text("note")
                .chars()
                .take(NOTE_CHARS)
                .collect::<String>()
                .trim()
                .to_owned(),
        });
    }
    let reported = value
        .get("sources_read")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0);
    let sources_read = reported.max(u32::try_from(found.len()).unwrap_or(u32::MAX));
    Ok(Trends {
        signals: found,
        sources_read,
    })
}

impl ClaudeCli {
    /// The program this adapter runs.
    pub fn program(&self) -> &Path {
        &self.program
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> OffsetDateTime {
        let number = |range: std::ops::Range<usize>| text[range].parse::<i64>().unwrap();
        let date = time::Date::from_calendar_date(
            number(0..4) as i32,
            time::Month::try_from(number(5..7) as u8).unwrap(),
            number(8..10) as u8,
        )
        .unwrap();
        date.with_hms(
            number(11..13) as u8,
            number(14..16) as u8,
            number(17..19) as u8,
        )
        .unwrap()
        .assume_utc()
    }

    #[test]
    fn reads_a_reset_time_of_day() {
        let now = at("2026-12-06T10:20:00Z");
        let message = "You've hit your session limit \u{b7} resets 3pm (UTC)";
        assert_eq!(reset_time(message, now), Some(at("2026-12-06T15:00:00Z")));
        let message = "You've hit your session limit \u{b7} resets 3:30am (UTC)";
        assert_eq!(reset_time(message, now), Some(at("2026-12-07T03:30:00Z")));
    }

    #[test]
    fn a_reset_that_just_passed_is_today() {
        let now = at("2026-12-06T15:00:20Z");
        let message = "You've hit your session limit \u{b7} resets 3pm (UTC)";
        assert_eq!(reset_time(message, now), Some(at("2026-12-06T15:00:00Z")));
    }

    #[test]
    fn reads_a_reset_date() {
        let now = at("2026-12-06T10:20:00Z");
        let weekly = "You've hit your weekly limit \u{b7} resets Dec 9, 3pm (UTC)";
        assert_eq!(reset_time(weekly, now), Some(at("2026-12-09T15:00:00Z")));
        let next_year = "You've hit your weekly limit \u{b7} resets Jan 2, 2027, 12am (UTC)";
        assert_eq!(reset_time(next_year, now), Some(at("2027-01-02T00:00:00Z")));
    }

    #[test]
    fn reads_the_older_epoch_form() {
        let now = at("2026-12-06T10:20:00Z");
        assert_eq!(
            reset_time("Claude AI usage limit reached|1765036800", now),
            OffsetDateTime::from_unix_timestamp(1_765_036_800).ok()
        );
    }

    #[test]
    fn leaves_other_time_zones_and_nonsense_unread() {
        let now = at("2026-12-06T10:20:00Z");
        assert_eq!(
            reset_time(
                "You've hit your session limit \u{b7} resets 3pm (Asia/Jakarta)",
                now
            ),
            None
        );
        assert_eq!(
            reset_time("You've hit your monthly spend limit.", now),
            None
        );
    }
}
