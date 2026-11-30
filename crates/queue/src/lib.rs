//! Job queue and worker loop.
//!
//! Generic Postgres-backed jobs claimed with `FOR UPDATE SKIP LOCKED`, with
//! retry and backoff, a global cap of two concurrent Productions, and
//! per-provider concurrency limits (ADR-0003).
//!
//! Populated by later tickets.
