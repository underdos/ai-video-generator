//! Studio: the application core.
//!
//! The single command/query interface used by the web UI, the Telegram bot,
//! the Schedule ticker, and tests. It hides orchestration, queueing, and
//! provider calls. The Production pipeline (a persisted state machine per
//! Production) lives here as the `pipeline` module.

mod api_keys;
mod assets;
mod budget_pause;
mod cast;
mod character_references;
mod claude_settings;
mod clock;
mod coded_gate;
mod coded_revision;
mod coded_scenes;
mod custom_llm;
mod dashboard;
mod final_video;
mod idea_backlog;
mod idea_gate;
mod model_choices;
mod music_library;
mod narrator_voices;
mod niche_assets;
mod niche_music;
mod niche_style;
mod niches;
mod operator_access;
mod out_of_credit;
mod pipeline;
mod productions;
mod provider_slots;
mod quality_check;
mod recording_gate;
mod recurring_characters;
mod render_status;
mod reopen;
mod retry;
mod review_gates;
mod scene_brief;
mod schedules;
mod secrets;
mod sound_effects;
mod spending;
mod story_gate;
mod storyboard_gate;
mod telegram;
mod voicing;
mod worker;

use std::sync::Arc;

use db::PgPool;

pub use api_keys::{
    ACCOUNT_LABEL_MAX_CHARS, ApiKey, ApiKeyState, ApiKeyStatus, MAIN_ACCOUNT_LABEL,
    ProviderAccount, ProviderAccountError, ProviderAccountId, ProviderAccountList,
    QUOTA_WARNING_PERCENT, SaveApiKeyError,
};
pub use assets::{AssetKind, AssetStore};
pub use budget_pause::{BudgetDecision, BudgetDecisionError, BudgetPause};
pub use cast::{AZURE_CHARACTER_VOICES, CHARACTER_VOICES, CastMember, CastRole};
pub use character_references::{NewCharacterId, ReferenceKind, StoryboardCharacter};
pub use claude_settings::{
    ClaudeAccount, ClaudeSettings, ClaudeTokenStatus, LanguageModelError, wib_clock,
};
pub use clock::{Clock, ManualClock, SystemClock};
pub use coded_gate::{
    CodedGateScene, CodedScenesGate, CodedScenesGateError, SCENE_PREVIEW_LIFETIME,
    ScenePreviewFile, ScenePreviewRefusal,
};
pub use coded_revision::{
    CodedRevision, CodedRevisionKind, CodedRevisionOutcome, CodedSceneChangeError,
};
pub use coded_scenes::{CodedSceneReport, CodedSceneState};
pub use compositor::Compositor;
pub use custom_llm::CustomLlmFields;
pub use dashboard::{PRODUCTION_UPDATES, ProductionStats, ProductionSummary, ProductionUpdates};
pub use final_video::{
    CostBreakdown, DEFAULT_WORKING_FILES_RETENTION, DeliveredFile, FinalVideo, PublishKit,
    StepCost, ThumbnailError, ThumbnailOption,
};
pub use idea_backlog::{BacklogError, BacklogIdea, EXPIRED_BACKLOG_SHOWN_FOR};
pub use idea_gate::{
    IdeaEdit, IdeaGate, IdeaGateError, IdeaGateState, IdeaId, ResearchStage, ResearchStageKind,
    ResearchedIdea, StageState,
};
pub use ledger::{Charge, Entry as SpendingEntry};
pub use model_choices::{ModelChoice, ModelChoices, ModelGroup};
pub use music_library::{MoodTracks, MusicLibrary, MusicLibraryProblem, TRACK_EXTENSIONS};
pub use narrator_voices::{NarratorVoicesError, VoiceGroup, VoiceGroupState};
pub use niche_assets::{
    AssetDeletion, MAX_ASSET_DESCRIPTION_CHARS, MAX_NICHE_ASSET_BYTES, NicheAsset, NicheAssetError,
    NicheAssetId, NicheAssetKind, NicheAssetUpload,
};
pub use niche_music::{
    Ducking, LatestMusic, MAX_DUCKING_DB, MIN_DUCKING_DB, MusicMode, MusicOrigin, MusicSettings,
    generated_music_cost,
};
pub use niche_style::{
    CHARACTER_STILLS_PER_VIDEO, CaptionStyle, CodedEstimate, DEFAULT_QUALITY_CHECK_ATTEMPTS,
    ESTIMATE_CLIP, IMAGE_MODELS, ImageModel, NarratorVoice, NicheStyle, NicheStyleProblem,
    QUALITY_CHECK_ATTEMPTS, QualityCheckSettings, STILLS_PER_VIDEO, SaveNicheStyleError,
    VIDEO_MODELS, VideoModel, VisualSource, VisualStyle, default_coded_look,
};
pub use niches::{
    AspectRatio, DEFAULT_NOVELTY_THRESHOLD, Format, Language, MAX_DURATION_SECONDS, MAX_NOVELTY,
    MIN_DURATION_SECONDS, Niche, NicheId, NicheProblem, NicheSettings, ParseUsdError,
    SaveNicheError, StoryBeat, UnsupportedAspectRatio, Usd, default_story_template,
};
pub use operator_access::{
    ChangePasswordError, CreatePasswordError, LOCKOUT, MAX_FAILED_SIGN_INS, MIN_PASSWORD_LENGTH,
    PasswordChanged, PasswordReset, SESSION_LIFETIME, SessionToken, SetupState, SignInError,
};
pub use out_of_credit::OutOfCredit;
pub use pipeline::SLOW_RENDER_RATIO;
pub use pipeline::{AI_LABEL_REMINDER, Gate, MAX_RUNNING_PRODUCTIONS, Step};
pub use productions::{
    Activity, Production, ProductionId, ProductionProblem, ProductionStatus, StartProduction,
    StartProductionError, StartResearch, StepProgress, StepState,
};
pub use provider_slots::ProviderConcurrency;
pub use providers::ProviderError;
pub use providers::claude::{ClaudeBackend, TokenCheck, TokenChecker};
pub use providers::keys::ActiveAccount;
pub use providers::keys::Provider;
pub use providers::language_models::{LanguageModel, LanguageTask};
pub use providers::media_model::{MediaProvider, ModelId};
pub use providers::research::{Evidence, SignalKind, TrendSourceKind};
pub use providers::telegram::{
    Chat as TelegramChat, Message as TelegramMessage, Update as TelegramUpdate,
    UpdateEvent as TelegramEvent,
};
pub use providers::voices::{Voice, VoiceId, VoiceProvider};
pub use providers::{Capability, Cost, Providers};
pub use quality_check::{
    QualityCheckReport, QualityDecision, QualityDecisionError, QualityPause, QualityStatus,
    SceneQuality,
};
pub use queue::RetryPolicy;
pub use recording_gate::{MAX_TAKE_BYTES, RecordingGate, RecordingGateError, RecordingLine, Take};
pub use recurring_characters::{
    CharacterError, CharacterId, CharacterProblem, CharacterReference, CharacterSettings,
    CharacterUsage, CharacterVoice, MAX_CHARACTER_NAME, MAX_REFERENCE_UPLOAD_BYTES,
    RecurringCharacter, ReferenceSource,
};
pub use render_status::{RenderSceneState, RenderSceneStatus, RenderStatus};
/// The Coded Look and its presets (`renderer::look`).
pub use renderer::look as coded_look;
pub use reopen::{
    LineChange, ReopenChanges, ReopenError, ReopenEstimate, ReopenLine, ReopenMusic, ReopenOptions,
    ReopenScene, SceneChange,
};
pub use retry::RetryProductionError;
pub use review_gates::{
    DEFAULT_IDEA_BACKLOG_DAYS, GateMode, MAX_IDEA_BACKLOG_DAYS, MIN_IDEA_BACKLOG_DAYS,
    ReviewGateSettings,
};
pub use scene_brief::{CameraMove, KitPart, SceneBrief};
pub use scheduler::{Days, SCHEDULE_OFFSET, Schedule, WEEK};
pub use schedules::{
    MAX_VIDEOS_PER_DAY, NicheSchedule, SaveScheduleError, ScheduleProblem, ScheduledRun,
    SkipReason, UPCOMING_RUNS,
};
pub use secrets::{MasterKey, MasterKeyError};
pub use sound_effects::{SoundEffect, sound_effect_cost};
pub use spending::{
    MonthlySpending, NicheSpending, ProductionSpending, SPENDING_WARNING_PERCENT,
    SetSpendingLimitError, SpendingReport, TOP_PRODUCTIONS,
};
pub use story_gate::{
    BeatCheck, ContentCheck, FactualClaim, LineEdit, LineId, LineReview, SceneEdit, SceneReview,
    StoryChecks, StoryEdit, StoryGateError, StoryGateState, StoryReview, StoryTemplateCheck,
    WordBudgetCheck,
};
pub use storyboard_gate::{
    DowngradeNotice, SceneId, Storyboard, StoryboardGateError, StoryboardScene, VisualKind,
};
pub use telegram::{
    AUTOPILOT_SUMMARY_HOUR, ChatLink, FeedbackRequest, LINK_CODE_LIFETIME, LinkedChat,
    NOTIFICATION_ATTEMPTS, NotificationToggles, TelegramAction, TelegramLinkCode, TelegramSettings,
    TelegramTestError,
};
pub use time::Weekday;
pub use voicing::{VoicedLine, VoicedScene, Voicing, WordTiming};
pub use worker::JOB_LEASE;

use providers::keys::{HttpKeyValidator, KeyValidator, ProviderEndpoints};
use providers::voices::{AzureVoiceCatalog, HttpVoiceCatalog, VoiceCatalog};

/// A failure Studio cannot do anything about (the database is unreachable,
/// a query failed). Callers report it; they do not branch on it.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("internal error: {0}")]
    Internal(String),
}

/// The application core. Cheap to clone; every clone shares one pool,
/// clock, master key, key validator, and voice catalog.
#[derive(Clone)]
pub struct Studio {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    /// Encrypts provider API keys (ADR-0005). Without one, key commands fail.
    master_key: Option<Arc<MasterKey>>,
    /// Tests a provider API key before it is saved.
    key_validator: Arc<dyn KeyValidator>,
    /// The providers real Productions use.
    providers: Providers,
    /// The stand-ins Dry Runs use.
    dry_run_providers: Providers,
    /// Where Productions keep their files.
    assets: AssetStore,
    compositor: Compositor,
    /// Renders Coded Scenes; `CHROME_BIN` names its browser when none is set.
    renderer: Option<renderer::Renderer>,
    /// Lists the ElevenLabs voices a Narrator or Character can use.
    voice_catalog: Arc<dyn VoiceCatalog>,
    /// Lists the Azure Speech voices.
    azure_voice_catalog: Arc<dyn VoiceCatalog>,
    /// How long Working Files are kept after the Final Video is made.
    working_files_retention: time::Duration,
    /// How often, and how far apart, a step that failed in a way worth
    /// retrying is tried again.
    retry_policy: RetryPolicy,
    /// Sends notifications to the Operator's Telegram chat.
    telegram: Arc<dyn providers::telegram::TelegramApi>,
    /// How many paid calls to each provider may run at once.
    provider_slots: provider_slots::ProviderSlots,
    /// Tests a Claude subscription token before it is saved.
    claude_token_checker: Arc<dyn TokenChecker>,
    /// Signs the URLs a Coded Scene is played from at the Coded Scenes gate
    /// (the master key's, once set; random until then).
    preview_key: [u8; 32],
    /// What a coded Production's Render step is doing right now.
    render_live: Arc<render_status::RenderLive>,
}

impl Studio {
    /// A Studio on `pool` using the system clock and the real providers to
    /// check API keys. Give it a master key with [`Studio::with_master_key`].
    /// Productions use [`Providers::unavailable`] until real providers are
    /// set with [`Studio::with_providers`]; Dry Runs always use stand-ins.
    /// Files go under `data/` until [`Studio::with_assets`] says otherwise.
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            clock: Arc::new(SystemClock),
            master_key: None,
            key_validator: Arc::new(HttpKeyValidator::new(ProviderEndpoints::production())),
            providers: Providers::unavailable(),
            dry_run_providers: Providers::stand_ins(),
            assets: AssetStore::new("data"),
            compositor: Compositor::default(),
            renderer: None,
            voice_catalog: Arc::new(HttpVoiceCatalog::new(
                &ProviderEndpoints::production().elevenlabs,
            )),
            azure_voice_catalog: Arc::new(AzureVoiceCatalog::new(
                &ProviderEndpoints::production().azure_speech,
            )),
            working_files_retention: DEFAULT_WORKING_FILES_RETENTION,
            retry_policy: RetryPolicy::default(),
            telegram: Arc::new(providers::telegram::UnavailableTelegram),
            provider_slots: provider_slots::ProviderSlots::new(ProviderConcurrency::default()),
            claude_token_checker: Arc::new(providers::stand_in::NoTokenChecker),
            preview_key: MasterKey::generate().derive(coded_gate::PREVIEW_KEY_PURPOSE),
            render_live: Arc::default(),
        }
    }

    /// Sets how a Claude subscription token is tested before it is saved
    /// (the real one runs the Claude Code CLI).
    pub fn with_claude_token_checker(mut self, checker: Arc<dyn TokenChecker>) -> Self {
        self.claude_token_checker = checker;
        self
    }

    /// Sets how many paid calls to each provider may run at once (shared by
    /// every clone made afterwards).
    pub fn with_provider_concurrency(mut self, limits: ProviderConcurrency) -> Self {
        self.provider_slots = provider_slots::ProviderSlots::new(limits);
        self
    }

    /// How many paid calls to each provider may run at once.
    pub fn provider_concurrency(&self) -> ProviderConcurrency {
        self.provider_slots.limits()
    }

    /// Sets how steps that fail in a way worth retrying (a provider
    /// timeout, rate limit, or outage) are tried again before the
    /// Production fails.
    pub fn with_retry_policy(mut self, policy: RetryPolicy) -> Self {
        self.retry_policy = policy;
        self
    }

    /// Sets the providers real (not Dry Run) Productions use.
    pub fn with_providers(mut self, providers: Providers) -> Self {
        self.providers = providers;
        self
    }

    /// Sets where Productions keep their files.
    pub fn with_assets(mut self, assets: AssetStore) -> Self {
        self.assets = assets;
        self
    }

    /// Replaces the Compositor, e.g. to use other `ffmpeg` binaries.
    pub fn with_compositor(mut self, compositor: Compositor) -> Self {
        self.compositor = compositor;
        self
    }

    /// Sets the renderer of Coded Scenes (its Chromium binary). Without
    /// one, a coded Production uses the browser `CHROME_BIN` names.
    pub fn with_renderer(mut self, renderer: renderer::Renderer) -> Self {
        self.renderer = Some(renderer);
        self
    }

    /// Sets the master key that encrypts provider API keys.
    pub fn with_master_key(mut self, master_key: MasterKey) -> Self {
        self.preview_key = master_key.derive(coded_gate::PREVIEW_KEY_PURPOSE);
        self.master_key = Some(Arc::new(master_key));
        self
    }

    /// Replaces how API keys are checked, e.g. with a stand-in in tests.
    pub fn with_key_validator(mut self, validator: impl KeyValidator) -> Self {
        self.key_validator = Arc::new(validator);
        self
    }

    /// Replaces where ElevenLabs voices are listed from, e.g. with a
    /// stand-in in tests.
    pub fn with_voice_catalog(mut self, catalog: impl VoiceCatalog) -> Self {
        self.voice_catalog = Arc::new(catalog);
        self
    }

    /// Replaces where Azure Speech voices are listed from.
    pub fn with_azure_voice_catalog(mut self, catalog: impl VoiceCatalog) -> Self {
        self.azure_voice_catalog = Arc::new(catalog);
        self
    }

    /// Replaces the clock, e.g. with a [`ManualClock`] in tests.
    pub fn with_clock(mut self, clock: impl Clock) -> Self {
        self.clock = Arc::new(clock);
        self
    }
}
