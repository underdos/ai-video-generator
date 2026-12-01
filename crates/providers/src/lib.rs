//! Provider traits, real adapters, and stand-ins.
//!
//! One trait per capability (language model, trend research, image, video,
//! speech, music, sound effects, Quality Check, notifier). Each has a real
//! HTTP adapter and a scriptable stand-in used for Dry Runs and tests
//! (ADR-0001).

pub mod keys;
pub mod voices;
