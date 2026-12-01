//! Studio: the application core.
//!
//! The single command/query interface used by the web UI, the Telegram bot,
//! the Schedule ticker, and tests. It hides orchestration, queueing, and
//! provider calls. The Production pipeline (a persisted state machine per
//! Production) lives here as the `pipeline` module.

mod clock;
mod niches;
mod operator_access;

use std::sync::Arc;

use db::PgPool;

pub use clock::{Clock, ManualClock, SystemClock};
pub use niches::{
    AspectRatio, Format, Language, MAX_DURATION_SECONDS, MIN_DURATION_SECONDS, Niche, NicheId,
    NicheProblem, NicheSettings, ParseUsdError, SaveNicheError, StoryBeat, UnsupportedAspectRatio,
    Usd, default_story_template,
};
pub use operator_access::{
    CreatePasswordError, LOCKOUT, MAX_FAILED_SIGN_INS, MIN_PASSWORD_LENGTH, SESSION_LIFETIME,
    SessionToken, SetupState, SignInError,
};

/// A failure Studio cannot do anything about (the database is unreachable,
/// a query failed). Callers report it; they do not branch on it.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("internal error: {0}")]
    Internal(String),
}

/// The application core. Cheap to clone; every clone shares one pool and clock.
#[derive(Clone)]
pub struct Studio {
    pool: PgPool,
    clock: Arc<dyn Clock>,
}

impl Studio {
    /// A Studio on `pool` using the system clock.
    pub fn new(pool: PgPool) -> Self {
        Self {
            pool,
            clock: Arc::new(SystemClock),
        }
    }

    /// Replaces the clock, e.g. with a [`ManualClock`] in tests.
    pub fn with_clock(mut self, clock: impl Clock) -> Self {
        self.clock = Arc::new(clock);
        self
    }
}
