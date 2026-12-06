//! `ai-video-generator reset-password` (spec #41, US 5): the documented way
//! to clear a forgotten Operator password from the app container.

use std::io::Write;
use std::process::{Command, Output, Stdio};

use db::testing::TestDb;
use studio::{SetupState, Studio};

const PASSWORD: &str = "kopi-tubruk-2026";

/// Runs the binary's `reset-password` with only `DATABASE_URL` set (no
/// `MASTER_KEY`: the command must not need it), feeding `answer` to stdin.
fn reset_password(database_url: &str, args: &[&str], answer: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_ai-video-generator"))
        .arg("reset-password")
        .args(args)
        .env("DATABASE_URL", database_url)
        .env_remove("MASTER_KEY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The command may exit before reading stdin; a broken pipe is fine.
    let _ = child.stdin.take().unwrap().write_all(answer.as_bytes());
    child.wait_with_output().unwrap()
}

async fn studio_with_password(test_db: &TestDb) -> (Studio, studio::SessionToken) {
    let pool = db::connect(&test_db.url).await.unwrap();
    db::migrate(&pool).await.unwrap();
    let studio = Studio::new(pool);
    let session = studio.create_password(PASSWORD, PASSWORD).await.unwrap();
    (studio, session)
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[tokio::test]
async fn reset_password_with_yes_clears_the_password_and_reopens_setup() {
    let test_db = TestDb::create().await;
    let (studio, session) = studio_with_password(&test_db).await;

    let output = reset_password(&test_db.url, &["--yes"], "");

    let stdout = text(&output.stdout);
    assert!(output.status.success(), "{stdout}{}", text(&output.stderr));
    assert!(stdout.contains("/setup"), "{stdout}");
    assert!(stdout.contains("1 sesi"), "{stdout}");
    assert_eq!(
        studio.setup_state().await.unwrap(),
        SetupState::NeedsPassword
    );
    assert!(!studio.session_is_valid(session.as_str()).await.unwrap());
}

#[tokio::test]
async fn reset_password_asks_first_and_keeps_the_password_unless_confirmed() {
    let test_db = TestDb::create().await;
    let (studio, session) = studio_with_password(&test_db).await;

    let output = reset_password(&test_db.url, &[], "tidak\n");

    let stdout = text(&output.stdout);
    assert!(
        stdout.contains("ya"),
        "the prompt says what to type: {stdout}"
    );
    assert!(!output.status.success(), "{stdout}");
    assert_eq!(studio.setup_state().await.unwrap(), SetupState::PasswordSet);
    assert!(studio.session_is_valid(session.as_str()).await.unwrap());

    let output = reset_password(&test_db.url, &[], "ya\n");

    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        studio.setup_state().await.unwrap(),
        SetupState::NeedsPassword
    );
}

#[test]
fn reset_password_fails_clearly_when_the_database_is_unreachable() {
    let output = reset_password(
        "postgres://postgres:postgres@127.0.0.1:9/ai_video_generator",
        &["--yes"],
        "",
    );

    let stderr = text(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("database"), "{stderr}");
    assert!(stderr.contains("tidak diubah"), "{stderr}");
}

#[test]
fn reset_password_is_listed_in_help() {
    let output = Command::new(env!("CARGO_BIN_EXE_ai-video-generator"))
        .arg("--help")
        .output()
        .unwrap();

    assert!(text(&output.stdout).contains("reset-password"));
}
