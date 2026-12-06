//! Claude with web search as a trend source: Claude reads current news,
//! forums, and social discussion with the server-side web search tool and
//! reports what is trending, citing its sources.
//!
//! Web search answers always carry citations, which structured outputs do
//! not allow, so the answer is read as text: every cited passage becomes a
//! [`TrendSignal`] (the page's title and URL, the passage as its note), and
//! every distinct page in the search results counts as a source read.
//!
//! Cost is the tokens (priced like the writer's models) plus each search at
//! [`SEARCH_PRICE`], from `usage.server_tool_use.web_search_requests`.

use std::sync::Arc;

use serde_json::{Value, json};

use super::{
    ModelPrice, TIMEOUT, check_stop_reason, content_rules, language_name, post_messages, token_cost,
};
use crate::keys::ProviderEndpoints;
use crate::research::{SignalKind, TrendBrief, TrendSignal, TrendSource, TrendSourceKind, Trends};
use crate::{Billed, BoxFuture, Cost, KeyStore, Provider, ProviderError};

/// The web search tool version (with dynamic filtering).
const TOOL: &str = "web_search_20260209";
/// Most searches one research run may make.
const MAX_SEARCHES: u32 = 6;
/// What one search costs: $10 per 1,000.
pub const SEARCH_PRICE: Cost = Cost::from_micros(10_000);
/// How often a paused turn (`pause_turn`) is continued before giving up.
const MAX_CONTINUATIONS: usize = 4;
/// Room for the search loop's reasoning plus the report.
const MAX_TOKENS: u32 = 16_000;
/// Longest note kept per signal, in characters.
pub(super) const NOTE_CHARS: usize = 300;

/// The real web search trend source, on Claude.
#[derive(Clone)]
pub struct ClaudeWebSearch {
    client: reqwest::Client,
    base_url: String,
    keys: Arc<dyn KeyStore>,
    price: ModelPrice,
}

impl std::fmt::Debug for ClaudeWebSearch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaudeWebSearch")
            .field("base_url", &self.base_url)
            .field("price", &self.price)
            .finish_non_exhaustive()
    }
}

impl ClaudeWebSearch {
    /// Web search on the Anthropic API at `endpoints.anthropic` with the
    /// Operator's key from `keys`, on Claude Sonnet 5.5.
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_default();
        Self {
            client,
            base_url: endpoints.anthropic.trim_end_matches('/').to_owned(),
            keys,
            price: ModelPrice::sonnet(),
        }
    }

    /// Searches with the model `price` names instead.
    pub fn with_model(mut self, price: ModelPrice) -> Self {
        self.price = price;
        self
    }

    async fn search(&self, brief: &TrendBrief) -> Result<Billed<Trends>, ProviderError> {
        let mut messages = vec![json!({
            "role": "user",
            "content": research_prompt(
                brief,
                "For each, name it in one line and say why it trends now, with numbers and dates.",
            ),
        })];
        let system = research_system("Cite every claim.");
        let mut content: Vec<Value> = Vec::new();
        let mut cost = Cost::ZERO;
        for _ in 0..=MAX_CONTINUATIONS {
            let body = json!({
                "model": self.price.model,
                "max_tokens": MAX_TOKENS,
                "system": system,
                "messages": messages,
                "tools": [{
                    "type": TOOL,
                    "name": "web_search",
                    "max_uses": MAX_SEARCHES,
                    "user_location": { "type": "approximate", "country": brief.region },
                }],
                "output_config": { "effort": "medium" },
                "fallbacks": "default",
            });
            let answer =
                post_messages(&self.client, &self.base_url, self.keys.as_ref(), &body).await?;
            cost += token_cost(&answer, &self.price) + search_cost(&answer);
            check_stop_reason(&answer)?;
            let blocks = answer
                .get("content")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            content.extend(blocks.iter().cloned());
            if answer.get("stop_reason").and_then(Value::as_str) != Some("pause_turn") {
                let trends = read_trends(&content)?;
                return Ok(Billed::new(trends, Provider::Anthropic, cost));
            }
            // A paused turn continues when its content is sent back as is.
            if messages.len() == 1 {
                messages.push(json!({ "role": "assistant", "content": blocks }));
            } else if let Some(assistant) = messages.last_mut() {
                assistant["content"] = Value::Array(content.clone());
            }
        }
        Err(ProviderError::retryable(
            "Claude's web search did not finish its turn",
        ))
    }
}

impl TrendSource for ClaudeWebSearch {
    fn kind(&self) -> TrendSourceKind {
        TrendSourceKind::WebSearch
    }

    fn gather<'a>(
        &'a self,
        brief: &'a TrendBrief,
    ) -> BoxFuture<'a, Result<Billed<Trends>, ProviderError>> {
        Box::pin(self.search(brief))
    }
}

/// The research system text both Claude backends share; each adds how it
/// searches and cites (`how`).
pub(super) fn research_system(how: &str) -> String {
    format!(
        "You research trends for a faceless short-video channel. Search the web for what people \
         are talking about right now: news, forums, and social discussion. Report only what \
         your searches show, with the numbers that show it trends (views, comments, shares, \
         dates). {how}"
    )
}

/// The research prompt both Claude backends share; `report` says what to
/// give for each finding, which depends on how the backend reads the answer.
pub(super) fn research_prompt(brief: &TrendBrief, report: &str) -> String {
    let mut prompt = format!(
        "Find what is trending now (since {since}) for this channel.\n\
         Content direction: {direction}\n\
         Audience: {language} speakers in {region}; search in {language}.\n\n\
         Report 5 to 10 concrete trending stories or topics that fit the content direction. \
         {report}\n\n\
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

/// `usage.server_tool_use.web_search_requests` searches at [`SEARCH_PRICE`].
fn search_cost(answer: &Value) -> Cost {
    let searches = answer
        .pointer("/usage/server_tool_use/web_search_requests")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    SEARCH_PRICE * searches
}

/// The signals and sources of a finished search turn.
fn read_trends(content: &[Value]) -> Result<Trends, ProviderError> {
    let block_type = |block: &Value| block.get("type").and_then(Value::as_str).map(str::to_owned);

    let mut pages: Vec<(String, String)> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for result in content
        .iter()
        .filter(|block| block_type(block).as_deref() == Some("web_search_tool_result"))
    {
        match result.get("content") {
            Some(Value::Array(items)) => {
                for item in items {
                    let url = item.get("url").and_then(Value::as_str).unwrap_or_default();
                    let title = item
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if !url.is_empty() && !pages.iter().any(|(seen, _)| seen == url) {
                        pages.push((url.to_owned(), title.to_owned()));
                    }
                }
            }
            Some(error) => {
                let code = error
                    .get("error_code")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                errors.push(code.to_owned());
            }
            None => {}
        }
    }
    if pages.is_empty() && !errors.is_empty() {
        // Only rate limits and outages are worth another try.
        let message = format!("Claude's web search failed: {}", errors.join(", "));
        return Err(
            if errors
                .iter()
                .any(|code| matches!(code.as_str(), "too_many_requests" | "unavailable"))
            {
                ProviderError::retryable(message)
            } else {
                ProviderError::fatal(message)
            },
        );
    }

    let mut signals: Vec<TrendSignal> = Vec::new();
    for block in content
        .iter()
        .filter(|block| block_type(block).as_deref() == Some("text"))
    {
        let text = block
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        for citation in block
            .get("citations")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(url) = citation.get("url").and_then(Value::as_str) else {
                continue;
            };
            if signals
                .iter()
                .any(|signal| signal.url.as_deref() == Some(url))
            {
                continue;
            }
            let title = citation
                .get("title")
                .and_then(Value::as_str)
                .filter(|title| !title.trim().is_empty())
                .unwrap_or(url);
            let note = if text.is_empty() {
                citation
                    .get("cited_text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
            } else {
                text
            };
            signals.push(TrendSignal {
                kind: SignalKind::of_url(url),
                title: title.trim().to_owned(),
                url: Some(url.to_owned()),
                note: note
                    .chars()
                    .take(NOTE_CHARS)
                    .collect::<String>()
                    .trim()
                    .to_owned(),
            });
        }
    }
    Ok(Trends {
        signals,
        sources_read: u32::try_from(pages.len()).unwrap_or(u32::MAX),
    })
}
