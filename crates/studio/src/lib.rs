//! Studio: the application core.
//!
//! The single command/query interface used by the web UI, the Telegram bot,
//! the Schedule ticker, and tests. It hides orchestration, queueing, and
//! provider calls. The Production pipeline (a persisted state machine per
//! Production) lives here as the `pipeline` module.
//!
//! Populated by later tickets.
