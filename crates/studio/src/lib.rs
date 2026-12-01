//! Studio: the application core.
//!
//! The single command/query interface used by the web UI, the Telegram bot,
//! the Schedule ticker, and tests. It hides orchestration, queueing, and
//! provider calls. The Production pipeline (a persisted state machine per
//! Production) lives here as the `pipeline` module.

mod api_keys;
mod clock;
mod music_library;
mod narrator_voices;
mod niche_style;
mod niches;
mod operator_access;
mod secrets;

use std::sync::Arc;

use db::PgPool;

pub use api_keys::{ApiKey, ApiKeyState, ApiKeyStatus, QUOTA_WARNING_PERCENT, SaveApiKeyError};
pub use clock::{Clock, ManualClock, SystemClock};
pub use music_library::{MoodTracks, MusicLibrary, MusicLibraryProblem, TRACK_EXTENSIONS};
pub use narrator_voices::NarratorVoicesError;
pub use niche_style::{
    CaptionStyle, IMAGE_MODELS, ImageModel, NarratorVoice, NicheStyle, NicheStyleProblem,
    SaveNicheStyleError, VisualStyle,
};
pub use niches::{
    AspectRatio, Format, Language, MAX_DURATION_SECONDS, MIN_DURATION_SECONDS, Niche, NicheId,
    NicheProblem, NicheSettings, ParseUsdError, SaveNicheError, StoryBeat, UnsupportedAspectRatio,
    Usd, default_story_template,
};
pub use operator_access::{
    CreatePasswordError, LOCKOUT, MAX_FAILED_SIGN_INS, MIN_PASSWORD_LENGTH, SESSION_LIFETIME,
    SessionToken, SetupState, SignInError,
};
pub use providers::keys::Provider;
pub use providers::voices::Voice;
pub use secrets::{MasterKey, MasterKeyError};

use providers::keys::{HttpKeyValidator, KeyValidator, ProviderEndpoints};
use providers::voices::{HttpVoiceCatalog, VoiceCatalog};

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
    /// Lists the ElevenLabs voices a Narrator can use.
    voice_catalog: Arc<dyn VoiceCatalog>,
}

impl Studio {
    /// A Studio on `pool` using the system clock and the real providers to
    /// check API keys. Give it a master key with [`Studio::with_master_key`].
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            clock: Arc::new(SystemClock),
            master_key: None,
            key_validator: Arc::new(HttpKeyValidator::new(ProviderEndpoints::production())),
            voice_catalog: Arc::new(HttpVoiceCatalog::new(
                &ProviderEndpoints::production().elevenlabs,
            )),
        }
    }

    /// Sets the master key that encrypts provider API keys.
    pub fn with_master_key(mut self, master_key: MasterKey) -> Self {
        self.master_key = Some(Arc::new(master_key));
        self
    }

    /// Replaces how API keys are checked, e.g. with a stand-in in tests.
    pub fn with_key_validator(mut self, validator: impl KeyValidator) -> Self {
        self.key_validator = Arc::new(validator);
        self
    }

    /// Replaces where Narrator voices are listed from, e.g. with a stand-in
    /// in tests.
    pub fn with_voice_catalog(mut self, catalog: impl VoiceCatalog) -> Self {
        self.voice_catalog = Arc::new(catalog);
        self
    }

    /// Replaces the clock, e.g. with a [`ManualClock`] in tests.
    pub fn with_clock(mut self, clock: impl Clock) -> Self {
        self.clock = Arc::new(clock);
        self
    }
}
