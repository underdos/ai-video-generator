//! The one switch between Claude's two backends (US 6–8): every Claude job
//! (Ideas and trend research, Story writing, Story check and fit, Publish
//! Kit, the vision Quality Check) asks the [`KeyStore`] which backend the
//! Operator chose, then goes to the API-key adapters or to the subscription
//! CLI. There is no fallback from one to the other.

use std::sync::Arc;

use super::{ClaudeCli, ClaudeQualityCheck, ClaudeWebSearch, ClaudeWriter};
use crate::keys::ProviderEndpoints;
use crate::quality::{QualityChecker, QualityRequest, Verdict};
use crate::research::{IdeaBrief, IdeaDraft, TrendBrief, TrendSource, TrendSourceKind, Trends};
use crate::writer::{
    FitBrief, PublishKitBrief, PublishKitDraft, SceneBriefDraft, SceneBriefsBrief, SceneCode,
    SceneCodeBrief, SceneCodeFix, StoryBrief, StoryCheck, StoryCheckBrief, StoryDraft, Writer,
};
use crate::{Billed, BoxFuture, KeyStore, ProviderError};

/// How Claude is reached (Settings → Claude).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ClaudeBackend {
    /// The Operator's subscription, through the Claude Code CLI
    /// (ADR-0007). The default.
    #[default]
    Subscription,
    /// The Anthropic API with the Operator's API key, billed per token.
    ApiKey,
}

impl ClaudeBackend {
    pub const ALL: [ClaudeBackend; 2] = [ClaudeBackend::Subscription, ClaudeBackend::ApiKey];

    /// Stable identifier, used in the database and between UI and server.
    pub fn slug(self) -> &'static str {
        match self {
            ClaudeBackend::Subscription => "subscription",
            ClaudeBackend::ApiKey => "api_key",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|backend| backend.slug() == slug)
    }
}

/// Claude as writer, Quality Check, and web search trend source, on the
/// backend the Operator chose.
#[derive(Clone)]
pub struct ClaudeBackends {
    keys: Arc<dyn KeyStore>,
    writer: ClaudeWriter,
    quality: ClaudeQualityCheck,
    web_search: ClaudeWebSearch,
    cli: ClaudeCli,
}

impl std::fmt::Debug for ClaudeBackends {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaudeBackends")
            .field("cli", &self.cli)
            .finish_non_exhaustive()
    }
}

impl ClaudeBackends {
    /// The API-key adapters at `endpoints.anthropic` and the subscription
    /// adapter `cli`, both with keys from `keys`, which also holds the
    /// Operator's choice.
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>, cli: ClaudeCli) -> Self {
        Self {
            writer: ClaudeWriter::new(endpoints, keys.clone()),
            quality: ClaudeQualityCheck::new(endpoints, keys.clone()),
            web_search: ClaudeWebSearch::new(endpoints, keys.clone()),
            keys,
            cli,
        }
    }

    async fn backend(&self) -> Result<ClaudeBackend, ProviderError> {
        self.keys.claude_backend().await
    }
}

/// Runs `$method` on the adapter the chosen backend names.
macro_rules! switch {
    ($self:ident, $api:ident, $method:ident($($arg:expr),*)) => {
        Box::pin(async move {
            match $self.backend().await? {
                ClaudeBackend::ApiKey => $self.$api.$method($($arg),*).await,
                ClaudeBackend::Subscription => $self.cli.$method($($arg),*).await,
            }
        })
    };
}

impl Writer for ClaudeBackends {
    fn write_story<'a>(
        &'a self,
        brief: &'a StoryBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        switch!(self, writer, write_story(brief))
    }

    fn check_story<'a>(
        &'a self,
        brief: &'a StoryCheckBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryCheck>, ProviderError>> {
        switch!(self, writer, check_story(brief))
    }

    fn fit_story<'a>(
        &'a self,
        brief: &'a FitBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        switch!(self, writer, fit_story(brief))
    }

    fn write_publish_kit<'a>(
        &'a self,
        brief: &'a PublishKitBrief,
    ) -> BoxFuture<'a, Result<Billed<PublishKitDraft>, ProviderError>> {
        switch!(self, writer, write_publish_kit(brief))
    }

    fn write_scene_briefs<'a>(
        &'a self,
        brief: &'a SceneBriefsBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<SceneBriefDraft>>, ProviderError>> {
        switch!(self, writer, write_scene_briefs(brief))
    }

    fn write_scene_code<'a>(
        &'a self,
        brief: &'a SceneCodeBrief,
    ) -> BoxFuture<'a, Result<Billed<SceneCode>, ProviderError>> {
        switch!(self, writer, write_scene_code(brief))
    }

    fn fix_scene_code<'a>(
        &'a self,
        fix: &'a SceneCodeFix,
    ) -> BoxFuture<'a, Result<Billed<SceneCode>, ProviderError>> {
        switch!(self, writer, fix_scene_code(fix))
    }

    fn propose_ideas<'a>(
        &'a self,
        brief: &'a IdeaBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<IdeaDraft>>, ProviderError>> {
        switch!(self, writer, propose_ideas(brief))
    }
}

impl QualityChecker for ClaudeBackends {
    fn check<'a>(
        &'a self,
        request: &'a QualityRequest,
    ) -> BoxFuture<'a, Result<Billed<Verdict>, ProviderError>> {
        Box::pin(async move {
            match self.backend().await? {
                ClaudeBackend::ApiKey => self.quality.check(request).await,
                ClaudeBackend::Subscription => QualityChecker::check(&self.cli, request).await,
            }
        })
    }
}

impl TrendSource for ClaudeBackends {
    fn kind(&self) -> TrendSourceKind {
        TrendSourceKind::WebSearch
    }

    fn gather<'a>(
        &'a self,
        brief: &'a TrendBrief,
    ) -> BoxFuture<'a, Result<Billed<Trends>, ProviderError>> {
        switch!(self, web_search, gather(brief))
    }
}
