//! The YouTube Data API v3 as a trend source: the country's Most Popular
//! chart and a keyword search for the Niche, newest and most viewed first.
//!
//! Three read-only calls per run (`videos?chart=mostPopular`, `search`,
//! and `videos?id=…` for the search results' view counts). They spend quota
//! units, not money, so a run costs nothing in the ledger.
//!
//! The key travels in the query string, so error messages never quote a
//! request URL.

use std::sync::Arc;
use std::time::Duration;

use reqwest::StatusCode;
use serde_json::Value;

use super::{SignalKind, TrendBrief, TrendSignal, TrendSource, TrendSourceKind, Trends};
use crate::keys::{ProviderEndpoints, reason, redact};
use crate::{Billed, BoxFuture, Cost, KeyStore, Provider, ProviderError};

/// Videos taken from the Most Popular chart.
const MOST_POPULAR: u32 = 25;
/// Videos taken from the keyword search.
const SEARCH_RESULTS: u32 = 15;
/// Longest keyword query, in characters.
const QUERY_CHARS: usize = 100;
const TIMEOUT: Duration = Duration::from_secs(30);

/// The real YouTube trend source.
#[derive(Clone)]
pub struct YouTubeTrends {
    client: reqwest::Client,
    base_url: String,
    keys: Arc<dyn KeyStore>,
}

impl std::fmt::Debug for YouTubeTrends {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("YouTubeTrends")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

/// One video as the API describes it.
struct Video {
    id: String,
    title: String,
    channel: String,
    views: Option<u64>,
}

impl YouTubeTrends {
    /// The YouTube Data API at `endpoints.youtube`, with the Operator's key
    /// from `keys`.
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_default();
        Self {
            client,
            base_url: endpoints.youtube.trim_end_matches('/').to_owned(),
            keys,
        }
    }

    async fn trends(&self, brief: &TrendBrief) -> Result<Billed<Trends>, ProviderError> {
        let key = self
            .keys
            .api_key(Provider::YouTube)
            .await?
            .ok_or_else(|| ProviderError::fatal("no YouTube API key is saved"))?;

        let max_popular = MOST_POPULAR.to_string();
        let popular = self
            .get(
                &key,
                "videos",
                &[
                    ("part", "snippet,statistics"),
                    ("chart", "mostPopular"),
                    ("regionCode", &brief.region),
                    ("maxResults", &max_popular),
                ],
            )
            .await?;
        let popular = videos(&popular);

        let query = keywords(brief);
        let max_search = SEARCH_RESULTS.to_string();
        let found = self
            .get(
                &key,
                "search",
                &[
                    ("part", "snippet"),
                    ("type", "video"),
                    ("order", "viewCount"),
                    ("q", &query),
                    ("regionCode", &brief.region),
                    ("relevanceLanguage", &brief.language),
                    ("publishedAfter", &brief.since),
                    ("maxResults", &max_search),
                ],
            )
            .await?;
        let mut found = search_results(&found);
        if !found.is_empty() {
            let ids = found
                .iter()
                .map(|video| video.id.as_str())
                .collect::<Vec<_>>()
                .join(",");
            let statistics = self
                .get(&key, "videos", &[("part", "statistics"), ("id", &ids)])
                .await?;
            for item in items(&statistics) {
                let id = item.get("id").and_then(Value::as_str).unwrap_or_default();
                if let Some(video) = found.iter_mut().find(|video| video.id == id) {
                    video.views = view_count(item);
                }
            }
        }

        let sources_read = u32::try_from(popular.len() + found.len()).unwrap_or(u32::MAX);
        let mut signals: Vec<TrendSignal> = found
            .into_iter()
            .map(|video| signal(video, &format!("pencarian \"{query}\"")))
            .collect();
        signals.extend(
            popular
                .into_iter()
                .map(|video| signal(video, &format!("Most Popular {}", brief.region))),
        );
        Ok(Billed {
            value: Trends {
                signals,
                sources_read,
            },
            provider: Provider::YouTube,
            cost: Cost::ZERO,
        })
    }

    async fn get(
        &self,
        key: &str,
        resource: &str,
        query: &[(&str, &str)],
    ) -> Result<Value, ProviderError> {
        let response = self
            .client
            .get(format!("{}/youtube/v3/{resource}", self.base_url))
            .query(query)
            .query(&[("key", key)])
            .send()
            .await
            .map_err(|error| request_failed(&error))?;
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        let body: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(body);
        }
        if quota_used_up(status, &body) {
            return Err(ProviderError::fatal(
                "YouTube: today's API quota is used up",
            ));
        }
        let message = format!("YouTube: {}", redact(&reason(status, &body), key));
        Err(
            if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
                ProviderError::retryable(message)
            } else {
                ProviderError::fatal(message)
            },
        )
    }
}

impl TrendSource for YouTubeTrends {
    fn kind(&self) -> TrendSourceKind {
        TrendSourceKind::YouTube
    }

    fn gather<'a>(
        &'a self,
        brief: &'a TrendBrief,
    ) -> BoxFuture<'a, Result<Billed<Trends>, ProviderError>> {
        Box::pin(self.trends(brief))
    }
}

/// The search words: the Operator's guidance when given, else the Niche's
/// content direction.
fn keywords(brief: &TrendBrief) -> String {
    let source = brief
        .guidance
        .as_deref()
        .map(str::trim)
        .filter(|guidance| !guidance.is_empty())
        .unwrap_or(brief.content_direction.trim());
    source
        .chars()
        .take(QUERY_CHARS)
        .collect::<String>()
        .trim_end_matches('.')
        .trim()
        .to_owned()
}

fn items(body: &Value) -> impl Iterator<Item = &Value> {
    body.get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

fn snippet_text(item: &Value, field: &str) -> String {
    item.pointer(&format!("/snippet/{field}"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn view_count(item: &Value) -> Option<u64> {
    item.pointer("/statistics/viewCount")
        .and_then(Value::as_str)
        .and_then(|views| views.parse().ok())
}

/// The videos of a `videos` list response.
fn videos(body: &Value) -> Vec<Video> {
    items(body)
        .filter_map(|item| {
            Some(Video {
                id: item.get("id").and_then(Value::as_str)?.to_owned(),
                title: snippet_text(item, "title"),
                channel: snippet_text(item, "channelTitle"),
                views: view_count(item),
            })
        })
        .collect()
}

/// The videos of a `search` response, without view counts yet.
fn search_results(body: &Value) -> Vec<Video> {
    items(body)
        .filter_map(|item| {
            Some(Video {
                id: item
                    .pointer("/id/videoId")
                    .and_then(Value::as_str)?
                    .to_owned(),
                title: snippet_text(item, "title"),
                channel: snippet_text(item, "channelTitle"),
                views: None,
            })
        })
        .collect()
}

/// `1,2 jt views`, `640 rb views`, `950 views` (Indonesian style).
fn views_label(views: u64) -> String {
    if views >= 1_000_000 {
        let tenths = (views + 50_000) / 100_000;
        format!("{},{} jt views", tenths / 10, tenths % 10)
    } else if views >= 1_000 {
        format!("{} rb views", views / 1_000)
    } else {
        format!("{views} views")
    }
}

fn signal(video: Video, found_by: &str) -> TrendSignal {
    let mut note = video.channel;
    if let Some(views) = video.views {
        if !note.is_empty() {
            note.push_str(" · ");
        }
        note.push_str(&views_label(views));
    }
    if !note.is_empty() {
        note.push_str(" · ");
    }
    note.push_str(found_by);
    TrendSignal {
        kind: SignalKind::Video,
        title: video.title,
        url: Some(format!("https://www.youtube.com/watch?v={}", video.id)),
        note,
    }
}

fn quota_used_up(status: StatusCode, body: &Value) -> bool {
    status == StatusCode::FORBIDDEN
        && body
            .pointer("/error/errors")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|error| error.get("reason").and_then(Value::as_str))
            .any(|reason| matches!(reason, "quotaExceeded" | "dailyLimitExceeded"))
}

/// A failed request, described without its URL (it carries the key).
fn request_failed(error: &reqwest::Error) -> ProviderError {
    if error.is_timeout() {
        ProviderError::retryable("YouTube did not answer in time")
    } else if error.is_connect() {
        ProviderError::retryable("could not connect to YouTube")
    } else if error.is_builder() {
        ProviderError::fatal("the YouTube API key contains characters that are not allowed")
    } else {
        ProviderError::retryable("the request to YouTube failed")
    }
}
