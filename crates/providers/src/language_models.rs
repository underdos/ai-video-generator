//! Which language model does each task (spec #64, US 14–21; ADR-0008):
//! Claude, on the backend the Operator chose (ADR-0007), or the active LLM
//! Custom account, the Operator's own OpenAI-compatible server.
//!
//! [`LanguageModels`] is the one switch. A caller that has read the
//! Operator's choice for a [`LanguageTask`] (Studio does, once per call, to
//! decide its spending hold and concurrency slot) takes the adapter for it
//! with `on_model`, so the call goes where the hold was decided. A call made
//! on the router itself asks the [`KeyStore`] which model the Operator
//! chose at that moment, so a change in Settings reaches the next step.
//! Penulisan (Story writing,
//! Story check and fit, Publish Kit) follows [`LanguageTask::Writing`].
//! Riset (Ideas from trend research) always goes to Claude: it needs web
//! search. The Quality Check follows [`LanguageTask::Quality`]. Nothing
//! switches between Claude and LLM Custom automatically.
//!
//! A new task routed this way is a [`Routes`] field, one builder method,
//! and the trait impl that calls [`LanguageModels::route`] with its task.

use std::sync::Arc;

use crate::claude::ClaudeBackends;
use crate::openai_compat::OpenAiCompatModel;
use crate::quality::{QualityChecker, QualityRequest, Verdict};
use crate::research::{IdeaBrief, IdeaDraft};
use crate::stand_in::Unavailable;
use crate::writer::{
    FitBrief, PublishKitBrief, PublishKitDraft, SceneBriefDraft, SceneBriefsBrief, SceneCode,
    SceneCodeBrief, SceneCodeFix, StoryBrief, StoryCheck, StoryCheckBrief, StoryDraft, Writer,
};
use crate::{Billed, BoxFuture, KeyStore, Provider, ProviderError};

/// A language model the Operator can give a task to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LanguageModel {
    /// Claude, on the chosen Claude backend. The default.
    #[default]
    Claude,
    /// The active LLM Custom account.
    CustomLlm,
}

impl LanguageModel {
    pub const ALL: [LanguageModel; 2] = [LanguageModel::Claude, LanguageModel::CustomLlm];

    /// Stable identifier, used in the database and between UI and server.
    pub fn slug(self) -> &'static str {
        match self {
            LanguageModel::Claude => "claude",
            LanguageModel::CustomLlm => "custom_llm",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|model| model.slug() == slug)
    }

    /// The name the Operator reads.
    pub fn name(self) -> &'static str {
        match self {
            LanguageModel::Claude => "Claude",
            LanguageModel::CustomLlm => Provider::CustomLlm.name(),
        }
    }

    /// The provider a call on this model goes to: its concurrency slot and
    /// spending hold.
    pub fn provider(self) -> Provider {
        match self {
            LanguageModel::Claude => Provider::Anthropic,
            LanguageModel::CustomLlm => Provider::CustomLlm,
        }
    }
}

/// A task the Operator gives to Claude or to LLM Custom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LanguageTask {
    /// Penulisan: Story writing, Story check and fit, Publish Kit.
    Writing,
    /// Quality Check of Scene visuals: needs a model that reads images.
    Quality,
}

impl LanguageTask {
    pub const ALL: [LanguageTask; 2] = [LanguageTask::Writing, LanguageTask::Quality];

    /// The task's name in Settings.
    pub fn name(self) -> &'static str {
        match self {
            LanguageTask::Writing => "Penulisan",
            LanguageTask::Quality => "Quality Check",
        }
    }
}

/// One capability's adapter per language model.
pub struct Routes<T: ?Sized> {
    pub claude: Arc<T>,
    pub custom_llm: Arc<T>,
}

impl<T: ?Sized> Routes<T> {
    fn on(&self, model: LanguageModel) -> &Arc<T> {
        match model {
            LanguageModel::Claude => &self.claude,
            LanguageModel::CustomLlm => &self.custom_llm,
        }
    }
}

impl<T: ?Sized> Clone for Routes<T> {
    fn clone(&self) -> Self {
        Self {
            claude: self.claude.clone(),
            custom_llm: self.custom_llm.clone(),
        }
    }
}

/// The language-model capabilities, each sent to the model the Operator
/// chose for its task when the call is made.
#[derive(Clone)]
pub struct LanguageModels {
    keys: Arc<dyn KeyStore>,
    writer: Routes<dyn Writer>,
    quality: Routes<dyn QualityChecker>,
}

impl std::fmt::Debug for LanguageModels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LanguageModels { .. }")
    }
}

impl LanguageModels {
    /// A router that reads the Operator's choices from `keys`, with every
    /// capability unavailable until a builder method plugs it in.
    pub fn new(keys: Arc<dyn KeyStore>) -> Self {
        let unavailable = Arc::new(Unavailable);
        Self {
            keys,
            writer: Routes {
                claude: unavailable.clone(),
                custom_llm: unavailable.clone(),
            },
            quality: Routes {
                claude: unavailable.clone(),
                custom_llm: unavailable,
            },
        }
    }

    /// The real set: Claude on `claude` (which keeps the backend choice),
    /// LLM Custom on the OpenAI-compatible adapters, all with keys from
    /// `keys`.
    pub fn on_claude(keys: Arc<dyn KeyStore>, claude: ClaudeBackends) -> Self {
        let claude = Arc::new(claude);
        let custom = Arc::new(OpenAiCompatModel::new(keys.clone()));
        Self::new(keys)
            .writing(Routes {
                claude: claude.clone(),
                custom_llm: custom.clone(),
            })
            .quality(Routes {
                claude,
                custom_llm: custom,
            })
    }

    /// Penulisan goes to `writer`'s adapters; Riset to its Claude one.
    pub fn writing(mut self, writer: Routes<dyn Writer>) -> Self {
        self.writer = writer;
        self
    }

    /// The Quality Check goes to `quality`'s adapters.
    pub fn quality(mut self, quality: Routes<dyn QualityChecker>) -> Self {
        self.quality = quality;
        self
    }

    /// The adapter of `routes` for the model chosen for `task` now.
    async fn route<'r, T: ?Sized>(
        &self,
        task: LanguageTask,
        routes: &'r Routes<T>,
    ) -> Result<&'r Arc<T>, ProviderError> {
        Ok(routes.on(self.keys.language_model(task).await?))
    }
}

impl Writer for LanguageModels {
    fn write_story<'a>(
        &'a self,
        brief: &'a StoryBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        Box::pin(async move {
            let writer = self.route(LanguageTask::Writing, &self.writer).await?;
            writer.write_story(brief).await
        })
    }

    fn check_story<'a>(
        &'a self,
        brief: &'a StoryCheckBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryCheck>, ProviderError>> {
        Box::pin(async move {
            let writer = self.route(LanguageTask::Writing, &self.writer).await?;
            writer.check_story(brief).await
        })
    }

    fn fit_story<'a>(
        &'a self,
        brief: &'a FitBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        Box::pin(async move {
            let writer = self.route(LanguageTask::Writing, &self.writer).await?;
            writer.fit_story(brief).await
        })
    }

    fn write_publish_kit<'a>(
        &'a self,
        brief: &'a PublishKitBrief,
    ) -> BoxFuture<'a, Result<Billed<PublishKitDraft>, ProviderError>> {
        Box::pin(async move {
            let writer = self.route(LanguageTask::Writing, &self.writer).await?;
            writer.write_publish_kit(brief).await
        })
    }

    /// The Scene Briefs are writing (ADR-0008): Penulisan's model gets the
    /// same prompt.
    fn write_scene_briefs<'a>(
        &'a self,
        brief: &'a SceneBriefsBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<SceneBriefDraft>>, ProviderError>> {
        Box::pin(async move {
            let writer = self.route(LanguageTask::Writing, &self.writer).await?;
            writer.write_scene_briefs(brief).await
        })
    }

    /// Scene code: always Claude, whatever Penulisan uses (ADR-0008).
    fn write_scene_code<'a>(
        &'a self,
        brief: &'a SceneCodeBrief,
    ) -> BoxFuture<'a, Result<Billed<SceneCode>, ProviderError>> {
        self.writer.claude.write_scene_code(brief)
    }

    fn fix_scene_code<'a>(
        &'a self,
        fix: &'a SceneCodeFix,
    ) -> BoxFuture<'a, Result<Billed<SceneCode>, ProviderError>> {
        self.writer.claude.fix_scene_code(fix)
    }

    /// Riset: always Claude, whatever Penulisan uses.
    fn propose_ideas<'a>(
        &'a self,
        brief: &'a IdeaBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<IdeaDraft>>, ProviderError>> {
        self.writer.claude.propose_ideas(brief)
    }

    fn on_model(&self, model: LanguageModel) -> Option<Arc<dyn Writer>> {
        Some(self.writer.on(model).clone())
    }
}

impl QualityChecker for LanguageModels {
    fn check<'a>(
        &'a self,
        request: &'a QualityRequest,
    ) -> BoxFuture<'a, Result<Billed<Verdict>, ProviderError>> {
        Box::pin(async move {
            let checker = self.route(LanguageTask::Quality, &self.quality).await?;
            checker.check(request).await
        })
    }

    fn on_model(&self, model: LanguageModel) -> Option<Arc<dyn QualityChecker>> {
        Some(self.quality.on(model).clone())
    }
}
