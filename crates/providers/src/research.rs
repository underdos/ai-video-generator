//! Trend research: where researched Ideas come from (spec #1, US 23–27).
//!
//! Each [`TrendSource`] gathers what is trending now for a Niche: Claude
//! with web search ([`crate::claude::ClaudeWebSearch`]) and the YouTube Data
//! API ([`youtube::YouTubeTrends`]). Further sources plug in behind the same
//! trait. The writer then turns the gathered [`TrendSignal`]s into scored
//! Ideas ([`crate::writer::Writer::propose_ideas`]).

pub mod youtube;

use crate::{Billed, BoxFuture, ProviderError};

/// Gathers trend signals for a Niche.
pub trait TrendSource: Send + Sync + 'static {
    /// Which source this is.
    fn kind(&self) -> TrendSourceKind;

    /// What is trending now for `brief`, and how many pages or videos the
    /// source looked at.
    fn gather<'a>(
        &'a self,
        brief: &'a TrendBrief,
    ) -> BoxFuture<'a, Result<Billed<Trends>, ProviderError>>;
}

/// A trend source, as research progress lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TrendSourceKind {
    /// Claude reading news, forums, and social discussion on the web.
    WebSearch,
    /// The YouTube Data API: the Most Popular chart and keyword search.
    YouTube,
}

impl TrendSourceKind {
    pub const ALL: [TrendSourceKind; 2] = [TrendSourceKind::WebSearch, TrendSourceKind::YouTube];

    /// Stable identifier, used in the database.
    pub fn slug(self) -> &'static str {
        match self {
            TrendSourceKind::WebSearch => "web_search",
            TrendSourceKind::YouTube => "youtube",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.slug() == slug)
    }
}

/// What a trend source looks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrendBrief {
    /// The Niche's content direction.
    pub content_direction: String,
    /// ISO 639-1 code of the Niche's language (`id`, `en`).
    pub language: String,
    /// ISO 3166-1 alpha-2 code of the audience's country (`ID`, `US`).
    pub region: String,
    /// The Operator's guidance for this research run, if any.
    pub guidance: Option<String>,
    /// Topics the Niche never produces.
    pub avoid: Vec<String>,
    /// RFC 3339 time: only what appeared after it counts as trending now.
    pub since: String,
}

/// What a source found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Trends {
    pub signals: Vec<TrendSignal>,
    /// Pages or videos the source looked at.
    pub sources_read: u32,
}

/// Where a signal comes from, which picks its icon in Trend Evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SignalKind {
    /// A news article or other web page.
    Web,
    /// A video (YouTube, TikTok, ...).
    Video,
    /// A forum thread or social post.
    Discussion,
}

impl SignalKind {
    /// Stable identifier, used in the database and in prompts.
    pub fn slug(self) -> &'static str {
        match self {
            SignalKind::Web => "web",
            SignalKind::Video => "video",
            SignalKind::Discussion => "discussion",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        [SignalKind::Web, SignalKind::Video, SignalKind::Discussion]
            .into_iter()
            .find(|kind| kind.slug() == slug)
    }

    /// Guesses the kind of a page from its URL.
    pub fn of_url(url: &str) -> Self {
        let host = url
            .split("://")
            .nth(1)
            .unwrap_or(url)
            .split('/')
            .next()
            .unwrap_or_default()
            .to_lowercase();
        let host = host.strip_prefix("www.").unwrap_or(&host);
        let on = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
        if ["youtube.com", "youtu.be", "tiktok.com"]
            .into_iter()
            .any(on)
        {
            SignalKind::Video
        } else if [
            "reddit.com",
            "kaskus.co.id",
            "x.com",
            "twitter.com",
            "facebook.com",
            "instagram.com",
            "threads.net",
            "quora.com",
        ]
        .into_iter()
        .any(on)
        {
            SignalKind::Discussion
        } else {
            SignalKind::Web
        }
    }
}

/// One thing that shows a topic is trending.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrendSignal {
    pub kind: SignalKind,
    /// The headline, video title, or thread title.
    pub title: String,
    pub url: Option<String>,
    /// Why it counts: numbers, dates, what people say.
    pub note: String,
}

/// Everything the writer needs to propose Ideas from research.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdeaBrief {
    /// The Niche's content direction.
    pub content_direction: String,
    /// ISO 639-1 code of the Ideas' language.
    pub language: String,
    /// Topics the Niche never produces.
    pub avoid: Vec<String>,
    /// What the trend sources found.
    pub signals: Vec<TrendSignal>,
    /// The videos the Niche already made, one summary each, to judge
    /// Novelty against.
    pub past_videos: Vec<String>,
    /// Ideas the Operator rejected earlier in this Production; propose
    /// others.
    pub rejected: Vec<String>,
    /// The Operator's guidance for this research run, if any.
    pub guidance: Option<String>,
    /// How many Ideas to propose.
    pub count: u32,
}

/// One proposed Idea with its scores (0–100) and Trend Evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdeaDraft {
    /// The Idea in one line.
    pub title: String,
    /// The angle the Story takes, in a sentence or two.
    pub angle: String,
    /// Where the trend shows, e.g. `Trending · TikTok & YouTube`.
    pub source_label: String,
    /// How strongly it trends now.
    pub trend: u8,
    /// How well it fits the Niche's content direction.
    pub niche_fit: u8,
    /// How different it is from the Niche's past videos.
    pub novelty: u8,
    /// The sources that show it trends.
    pub evidence: Vec<Evidence>,
    /// Why it trends, in a sentence or two.
    pub reasoning: String,
}

/// One source of Trend Evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evidence {
    pub kind: SignalKind,
    /// `detik.com · Warga laporkan bus tanpa nomor polisi`
    pub text: String,
    pub url: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::SignalKind;

    #[test]
    fn tells_videos_and_discussions_from_web_pages_by_url() {
        assert_eq!(
            SignalKind::of_url("https://www.youtube.com/watch?v=x"),
            SignalKind::Video
        );
        assert_eq!(
            SignalKind::of_url("https://old.reddit.com/r/indonesia/1"),
            SignalKind::Discussion
        );
        assert_eq!(
            SignalKind::of_url("https://news.detik.com/berita/1"),
            SignalKind::Web
        );
    }
}
