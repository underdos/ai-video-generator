//! Seam 2: trend research (spec #1, US 23–27) against a local mock HTTP
//! server serving recorded responses: Claude with web search, the YouTube
//! Data API, and Claude turning the signals into scored Ideas. Request
//! mapping, response parsing, cost reporting, and error classification.

use std::sync::Arc;

use providers::claude::{ClaudeWebSearch, ClaudeWriter};
use providers::keys::ProviderEndpoints;
use providers::research::youtube::YouTubeTrends;
use providers::research::{
    Evidence, IdeaBrief, SignalKind, TrendBrief, TrendSignal, TrendSource, TrendSourceKind,
};
use providers::writer::Writer;
use providers::{BoxFuture, Cost, KeyStore, Provider, ProviderError};
use wiremock::matchers::{body_partial_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const ANTHROPIC_KEY: &str =
    "sk-ant-api03-Qx7rT2vW9yZ1bC3dF5gH7jK9mN1pR3sT5vX7zA9cE1gI3kM5oQ7sU9wY1";
const YOUTUBE_KEY: &str = "AIzaSyD4f8Gh2Jk6Lm0Np4Qr8St2Uv6Wx0Yz4Ab8";

/// The Operator's saved keys; `None` for a provider without one.
struct Keys {
    anthropic: Option<&'static str>,
    youtube: Option<&'static str>,
}

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        let key = match provider {
            Provider::Anthropic => self.anthropic,
            Provider::YouTube => self.youtube,
            _ => None,
        };
        Box::pin(std::future::ready(Ok(key.map(str::to_owned))))
    }
}

fn keys() -> Arc<Keys> {
    Arc::new(Keys {
        anthropic: Some(ANTHROPIC_KEY),
        youtube: Some(YOUTUBE_KEY),
    })
}

fn no_keys() -> Arc<Keys> {
    Arc::new(Keys {
        anthropic: None,
        youtube: None,
    })
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

fn brief() -> TrendBrief {
    TrendBrief {
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        language: "id".into(),
        region: "ID".into(),
        guidance: None,
        avoid: vec!["politik".into()],
        since: "2026-11-25T06:00:00Z".into(),
    }
}

// --- Claude with web search ---------------------------------------------

#[tokio::test]
async fn web_search_reports_every_cited_page_as_a_trend_signal_and_counts_the_pages_read() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", ANTHROPIC_KEY))
        .and(body_partial_json(serde_json::json!({
            "model": "claude-sonnet-5-5",
            "tools": [{
                "type": "web_search_20260209",
                "name": "web_search",
                "user_location": { "type": "approximate", "country": "ID" },
            }],
        })))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/web_search_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let source = ClaudeWebSearch::new(&ProviderEndpoints::all_at(&server.uri()), keys());

    let billed = source.gather(&brief()).await.expect("trends");

    assert_eq!(source.kind(), TrendSourceKind::WebSearch);
    assert_eq!(billed.provider, Provider::Anthropic);
    let trends = billed.value;
    assert_eq!(
        trends.sources_read, 4,
        "distinct pages in the search results"
    );
    let signals: Vec<(SignalKind, &str, Option<&str>)> = trends
        .signals
        .iter()
        .map(|s| (s.kind, s.title.as_str(), s.url.as_deref()))
        .collect();
    assert_eq!(
        signals,
        vec![
            (
                SignalKind::Web,
                "Warga Laporkan Bus Tanpa Nomor Polisi Melintas Tengah Malam",
                Some(
                    "https://news.detik.com/berita/d-7712345/warga-laporkan-bus-tanpa-nomor-polisi"
                ),
            ),
            (
                SignalKind::Discussion,
                "Bus hantu jurusan Bekasi? : r/indonesia",
                Some("https://www.reddit.com/r/indonesia/comments/1abcde/bus_hantu_bekasi/"),
            ),
            (
                SignalKind::Web,
                "Petugas Kota Tua Dengar Gamelan Tengah Malam",
                Some("https://www.kompas.com/tren/read/2026/11/30/gamelan-kota-tua"),
            ),
        ]
    );
    assert_eq!(
        trends.signals[0].note,
        "Bus tanpa nomor polisi jurusan Bekasi dilaporkan warga melintas tengah malam"
    );
    // Sonnet 5.5: 12,000 in × $2/M + 900 out × $10/M, plus 2 searches × $0.01.
    assert_eq!(billed.cost, Cost::from_micros(24_000 + 9_000 + 20_000));
}

#[tokio::test]
async fn web_search_continues_a_paused_turn_and_adds_up_its_cost() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/web_search_pause.json"),
        ))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/web_search_ok.json"),
        ))
        .mount(&server)
        .await;
    let source = ClaudeWebSearch::new(&ProviderEndpoints::all_at(&server.uri()), keys());

    let billed = source.gather(&brief()).await.expect("trends");

    let requests = server.received_requests().await.expect("recorded");
    assert_eq!(requests.len(), 2);
    let second: serde_json::Value = requests[1].body_json().expect("json");
    let messages = second["messages"].as_array().expect("messages");
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[1]["role"], "assistant");
    assert_eq!(
        messages[1]["content"][2]["type"], "web_search_tool_result",
        "the paused content goes back unchanged"
    );
    assert_eq!(billed.value.signals.len(), 3);
    // Paused: 3,000 in + 100 out + 1 search; then the finished turn.
    assert_eq!(
        billed.cost,
        Cost::from_micros(6_000 + 1_000 + 10_000 + 24_000 + 9_000 + 20_000)
    );
}

#[tokio::test]
async fn web_search_classifies_its_failures() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/web_search_rate_limited.json"),
        ))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(recorded(
            401,
            include_str!("recorded/anthropic/unauthorized.json"),
        ))
        .mount(&server)
        .await;
    let endpoints = ProviderEndpoints::all_at(&server.uri());
    let source = ClaudeWebSearch::new(&endpoints, keys());

    let rate_limited = source.gather(&brief()).await.expect_err("searches failed");
    assert!(rate_limited.retryable, "{rate_limited:?}");
    assert!(rate_limited.message.contains("too_many_requests"));

    let unauthorized = source.gather(&brief()).await.expect_err("bad key");
    assert!(!unauthorized.retryable);
    assert!(!unauthorized.message.contains(ANTHROPIC_KEY));

    let no_key = ClaudeWebSearch::new(&endpoints, no_keys())
        .gather(&brief())
        .await
        .expect_err("no key");
    assert!(!no_key.retryable);
}

// --- Claude proposing Ideas -----------------------------------------------

fn idea_brief() -> IdeaBrief {
    IdeaBrief {
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        language: "id".into(),
        avoid: vec!["politik".into()],
        signals: vec![TrendSignal {
            kind: SignalKind::Web,
            title: "Warga Laporkan Bus Tanpa Nomor Polisi".into(),
            url: Some("https://news.detik.com/berita/d-7712345".into()),
            note: "Dilaporkan tengah malam".into(),
        }],
        past_videos: vec!["Penunggu Jembatan Ancol".into()],
        rejected: vec!["Kuntilanak di CCTV minimarket".into()],
        guidance: Some("Lebih ke legenda kota".into()),
        count: 8,
    }
}

#[tokio::test]
async fn ideas_are_proposed_by_the_strongest_model_with_three_scores_and_trend_evidence() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", ANTHROPIC_KEY))
        .and(body_partial_json(serde_json::json!({
            "model": "claude-opus-5-5",
            "output_config": { "format": { "type": "json_schema" } },
        })))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/ideas_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let writer = ClaudeWriter::new(&ProviderEndpoints::all_at(&server.uri()), keys());

    let billed = writer.propose_ideas(&idea_brief()).await.expect("ideas");

    let requests = server.received_requests().await.expect("recorded");
    let body: serde_json::Value = requests[0].body_json().expect("json");
    let prompt = body["messages"][0]["content"].as_str().expect("prompt");
    for expected in [
        "Penunggu Jembatan Ancol",
        "Kuntilanak di CCTV minimarket",
        "Lebih ke legenda kota",
        "https://news.detik.com/berita/d-7712345",
    ] {
        assert!(prompt.contains(expected), "prompt lacks {expected:?}");
    }

    let ideas = billed.value;
    assert_eq!(ideas.len(), 2);
    let first = &ideas[0];
    assert_eq!(
        first.title,
        "Misteri bus hantu jurusan Bekasi yang viral minggu ini"
    );
    assert_eq!(first.source_label, "Trending · Berita & Reddit");
    assert_eq!((first.trend, first.niche_fit, first.novelty), (92, 88, 74));
    assert_eq!(first.evidence.len(), 3);
    assert_eq!(
        first.evidence[2],
        Evidence {
            kind: SignalKind::Video,
            text: "YouTube · 1,2 jt views dalam 3 hari".into(),
            url: None,
        }
    );
    assert_eq!(
        (ideas[1].trend, ideas[1].novelty),
        (100, 0),
        "scores outside 0–100 are clamped"
    );
    // Opus 5.5: 2,500 in × $4/M + 1,500 out × $20/M.
    assert_eq!(billed.cost, Cost::from_micros(10_000 + 30_000));
}

// --- YouTube Data API -----------------------------------------------------

async fn youtube_server() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/youtube/v3/videos"))
        .and(query_param("chart", "mostPopular"))
        .and(query_param("regionCode", "ID"))
        .and(query_param("key", YOUTUBE_KEY))
        .respond_with(recorded(
            200,
            include_str!("recorded/youtube/most_popular_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/youtube/v3/search"))
        .and(query_param("q", "Kisah horor dan urban legend Indonesia"))
        .and(query_param("type", "video"))
        .and(query_param("regionCode", "ID"))
        .and(query_param("relevanceLanguage", "id"))
        .and(query_param("publishedAfter", "2026-11-25T06:00:00Z"))
        .and(query_param("key", YOUTUBE_KEY))
        .respond_with(recorded(
            200,
            include_str!("recorded/youtube/search_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/youtube/v3/videos"))
        .and(query_param("id", "sRcH0000001,sRcH0000002"))
        .and(query_param("part", "statistics"))
        .respond_with(recorded(
            200,
            include_str!("recorded/youtube/statistics_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn youtube_reports_keyword_search_and_most_popular_videos_with_their_views_for_free() {
    let server = youtube_server().await;
    let source = YouTubeTrends::new(&ProviderEndpoints::all_at(&server.uri()), keys());

    let billed = source.gather(&brief()).await.expect("trends");

    assert_eq!(source.kind(), TrendSourceKind::YouTube);
    assert_eq!(billed.provider, Provider::YouTube);
    assert_eq!(billed.cost, Cost::ZERO);
    let trends = billed.value;
    assert_eq!(trends.sources_read, 4);
    let signals: Vec<(&str, &str, &str)> = trends
        .signals
        .iter()
        .map(|s| {
            (
                s.title.as_str(),
                s.url.as_deref().unwrap_or(""),
                s.note.as_str(),
            )
        })
        .collect();
    assert_eq!(
        signals,
        vec![
            (
                "Kuntilanak di CCTV Minimarket Depok",
                "https://www.youtube.com/watch?v=sRcH0000001",
                "Horor Nusantara · 2,1 jt views · pencarian \"Kisah horor dan urban legend Indonesia\"",
            ),
            (
                "Pintu ke-13 di Kos Jogja",
                "https://www.youtube.com/watch?v=sRcH0000002",
                "Cerita Kos · 640 rb views · pencarian \"Kisah horor dan urban legend Indonesia\"",
            ),
            (
                "Bus Hantu Bekasi Terekam Kamera Warga",
                "https://www.youtube.com/watch?v=mP0pUl4rVd1",
                "Kisah Malam · 1,2 jt views · Most Popular ID",
            ),
            (
                "Highlight Timnas U-23 vs Vietnam",
                "https://www.youtube.com/watch?v=mP0pUl4rVd2",
                "Sepakbola ID · 2,7 jt views · Most Popular ID",
            ),
        ]
    );
    assert!(
        trends
            .signals
            .iter()
            .all(|signal| signal.kind == SignalKind::Video)
    );
}

#[tokio::test]
async fn youtube_searches_for_the_operators_guidance_when_given() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/youtube/v3/videos"))
        .respond_with(recorded(200, r#"{"items": []}"#))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/youtube/v3/search"))
        .and(query_param("q", "legenda kota Jakarta"))
        .respond_with(recorded(200, r#"{"items": []}"#))
        .expect(1)
        .mount(&server)
        .await;
    let source = YouTubeTrends::new(&ProviderEndpoints::all_at(&server.uri()), keys());
    let brief = TrendBrief {
        guidance: Some(" legenda kota Jakarta ".into()),
        ..brief()
    };

    let trends = source.gather(&brief).await.expect("trends").value;

    assert!(trends.signals.is_empty());
    assert_eq!(trends.sources_read, 0);
}

#[tokio::test]
async fn youtube_failures_are_classified_and_never_quote_the_key() {
    let cases = [
        (
            403,
            include_str!("recorded/youtube/quota_exceeded.json"),
            false,
        ),
        (
            400,
            include_str!("recorded/youtube/key_invalid.json"),
            false,
        ),
        (
            403,
            include_str!("recorded/youtube/api_not_enabled.json"),
            false,
        ),
        (
            503,
            r#"{"error": {"code": 503, "message": "Backend Error"}}"#,
            true,
        ),
    ];
    for (status, body, retryable) in cases {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(recorded(status, body))
            .mount(&server)
            .await;
        let source = YouTubeTrends::new(&ProviderEndpoints::all_at(&server.uri()), keys());

        let error = source.gather(&brief()).await.expect_err("fails");

        assert_eq!(error.retryable, retryable, "{status}: {error:?}");
        assert!(!error.message.contains(YOUTUBE_KEY), "{error:?}");
    }

    let no_key = YouTubeTrends::new(&ProviderEndpoints::all_at("http://127.0.0.1:9"), no_keys())
        .gather(&brief())
        .await
        .expect_err("no key");
    assert!(!no_key.retryable);
    assert!(no_key.message.contains("no YouTube API key"));
}
