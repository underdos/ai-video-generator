//! `serve`, `work`, and the combined default all start from one binary, and
//! every role applies migrations on startup.

mod common;

use app::{Action, Cli, Role};
use clap::Parser;
use common::{get, start};
use db::testing::TestDb;

#[test]
fn no_subcommand_runs_both_roles() {
    let cli = Cli::try_parse_from(["ai-video-generator"]).unwrap();
    assert_eq!(cli.action(), Action::Run(Role::All));
}

#[test]
fn subcommands_select_a_single_role() {
    let serve = Cli::try_parse_from(["ai-video-generator", "serve"]).unwrap();
    let work = Cli::try_parse_from(["ai-video-generator", "work"]).unwrap();
    assert_eq!(serve.action(), Action::Run(Role::Serve));
    assert_eq!(work.action(), Action::Run(Role::Work));
}

#[test]
fn unknown_roles_are_rejected() {
    assert!(Cli::try_parse_from(["ai-video-generator", "dance"]).is_err());
}

#[tokio::test]
async fn work_role_applies_migrations_and_serves_no_http() {
    let test_db = TestDb::create().await;

    let app = start(&test_db.url, Role::Work).await;

    assert_eq!(app.http_addr(), None);
    let pool = db::connect(&test_db.url).await.unwrap();
    assert_eq!(
        db::status(&pool).await,
        db::Status::Available {
            pending_migrations: 0
        }
    );
    app.shutdown().await;
}

#[tokio::test]
async fn combined_role_serves_http_with_migrations_applied() {
    let test_db = TestDb::create().await;

    let app = start(&test_db.url, Role::All).await;

    let (status, body) = get(&app, "/health").await;
    assert_eq!(status, 200, "{body}");
    let json: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["database"]["pending_migrations"], 0);
    app.shutdown().await;
}

#[test]
fn binary_prints_its_roles_in_help() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_ai-video-generator"))
        .arg("--help")
        .output()
        .unwrap();
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.success());
    assert!(help.contains("serve"), "{help}");
    assert!(help.contains("work"), "{help}");
}
