//! Provider API keys never reach the logs (spec #1 ticket #5, ADR-0005).
//!
//! The only test in its binary: it installs the global tracing subscriber,
//! and tracing's per-callsite cache makes a thread-local subscriber miss
//! events while other tests run in parallel.

use std::io::Write;
use std::sync::{Arc, Mutex};

use db::testing::TestDb;
use providers::keys::{KeyCheck, StandInKeyValidator};
use studio::{MasterKey, Provider, Studio};

const ANTHROPIC_KEY: &str = "sk-ant-api03-k9X2mPq7Lr4vTz8Wn1Yc5Hb3Jd6Fg0Sa-7Qx2";
const FAL_KEY: &str = "fal-secret-key-0123456789-c0de";

/// A tracing writer that keeps everything written to it.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn the_plaintext_key_never_reaches_the_logs() {
    let captured = Captured::default();
    let writer = captured.clone();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .init();
    let (_db, pool) = TestDb::migrated().await;
    let validator = StandInKeyValidator::new();
    let studio = Studio::new(pool)
        .with_master_key(MasterKey::generate())
        .with_key_validator(validator.clone());

    studio
        .save_api_key(Provider::Anthropic, ANTHROPIC_KEY)
        .await
        .unwrap();
    validator.answer(
        Provider::Fal,
        KeyCheck::Rejected {
            reason: "401 Unauthorized".into(),
        },
    );
    let _ = studio.save_api_key(Provider::Fal, FAL_KEY).await;
    studio.api_keys().await.unwrap();
    studio.api_key(Provider::Anthropic).await.unwrap();

    let logs = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("API key saved"), "the save is logged: {logs}");
    assert!(
        logs.contains("API key rejected"),
        "the refusal is logged: {logs}"
    );
    assert!(!logs.contains(ANTHROPIC_KEY));
    assert!(!logs.contains(FAL_KEY));
}
