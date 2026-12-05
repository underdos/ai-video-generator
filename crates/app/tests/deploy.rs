//! The VPS deploy script `deploy/deploy.sh` (spec #1, US 108–109): it rolls a
//! release out with `docker compose pull && docker compose up -d`, health-checks
//! it, and re-deploys the previous tag when the release is unhealthy.
//!
//! The script runs against a fake `docker` on `PATH` that keeps the "running"
//! tag in a file and answers `/health` like the app does.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FAKE_DOCKER: &str = r#"#!/usr/bin/env bash
# Fake `docker compose` for deploy.sh tests. State lives next to the compose file.
set -u
echo "$*" >> calls.log
[ "$1" = compose ] || exit 64
shift
tag=$(sed -n 's/^APP_TAG=//p' .env)
case "$1" in
  pull)
    if grep -qx "$tag" missing-tags 2>/dev/null; then
      echo "manifest unknown: $tag" >&2
      exit 1
    fi ;;
  up)
    # A "stale" tag leaves the old container running (e.g. it failed to start).
    grep -qx "$tag" stale-tags 2>/dev/null || echo "$tag" > running ;;
  exec)
    running=$(cat running 2>/dev/null || true)
    if grep -qx "$running" broken-tags 2>/dev/null; then
      echo "curl: (7) Failed to connect" >&2
      exit 7
    fi
    printf '{"database":{"pending_migrations":0,"status":"ok"},"status":"ok","version":"%s"}' "$running" ;;
  *)
    exit 64 ;;
esac
"#;

/// A deploy directory on a pretend VPS, running `running` (if any).
struct Vps {
    dir: PathBuf,
}

impl Vps {
    fn new(name: &str, running: Option<&str>) -> Self {
        let dir = std::env::temp_dir().join(format!("deploy-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("bin")).unwrap();
        let docker = dir.join("bin/docker");
        fs::write(&docker, FAKE_DOCKER).unwrap();
        make_executable(&docker);
        fs::write(dir.join("docker-compose.yml"), "services: {}\n").unwrap();
        let mut env = String::from("DOMAIN=studio.example.com\n");
        if let Some(tag) = running {
            env.push_str(&format!("APP_TAG={tag}\n"));
            fs::write(dir.join("running"), format!("{tag}\n")).unwrap();
        }
        fs::write(dir.join(".env"), env).unwrap();
        Self { dir }
    }

    fn broken(self, tag: &str) -> Self {
        append(&self.dir.join("broken-tags"), tag);
        self
    }

    fn stale(self, tag: &str) -> Self {
        append(&self.dir.join("stale-tags"), tag);
        self
    }

    fn missing(self, tag: &str) -> Self {
        append(&self.dir.join("missing-tags"), tag);
        self
    }

    fn deploy(&self, version: &str) -> Output {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../deploy/deploy.sh");
        let path = format!(
            "{}:{}",
            self.dir.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        Command::new("bash")
            .arg(script)
            .arg(version)
            .current_dir(std::env::temp_dir())
            .env("PATH", path)
            .env("DEPLOY_DIR", &self.dir)
            .env("HEALTH_ATTEMPTS", "2")
            .env("HEALTH_INTERVAL", "0")
            .output()
            .unwrap()
    }

    fn running(&self) -> String {
        fs::read_to_string(self.dir.join("running"))
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    fn env_file(&self) -> String {
        fs::read_to_string(self.dir.join(".env")).unwrap()
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

impl Drop for Vps {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn append(path: &Path, line: &str) {
    let mut text = fs::read_to_string(path).unwrap_or_default();
    text.push_str(line);
    text.push('\n');
    fs::write(path, text).unwrap();
}

fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn healthy_release_goes_live_with_pull_then_up() {
    let vps = Vps::new("healthy", Some("0.2.0"));

    let output = vps.deploy("0.3.0");

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(vps.running(), "0.3.0");
    let env = vps.env_file();
    assert!(env.contains("APP_TAG=0.3.0\n"), "{env}");
    assert!(!env.contains("APP_TAG=0.2.0"), "{env}");
    assert!(
        env.contains("DOMAIN=studio.example.com\n"),
        "other settings kept: {env}"
    );
    let calls = vps.calls();
    assert_eq!(calls[0], "compose pull");
    assert_eq!(calls[1], "compose up -d");
}

#[test]
fn unhealthy_release_rolls_back_to_the_previous_tag() {
    let vps = Vps::new("unhealthy", Some("0.2.0")).broken("0.3.0");

    let output = vps.deploy("0.3.0");

    assert_eq!(
        output.status.code(),
        Some(1),
        "deploy fails even after a good rollback: {}",
        stderr(&output)
    );
    assert_eq!(vps.running(), "0.2.0");
    assert!(vps.env_file().contains("APP_TAG=0.2.0\n"));
    assert!(
        stderr(&output).contains("rolled back to 0.2.0"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn release_whose_image_cannot_be_pulled_rolls_back() {
    let vps = Vps::new("missing", Some("0.2.0")).missing("0.3.0");

    let output = vps.deploy("0.3.0");

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(vps.running(), "0.2.0");
    assert!(vps.env_file().contains("APP_TAG=0.2.0\n"));
}

#[test]
fn release_while_the_old_version_still_answers_rolls_back() {
    let vps = Vps::new("stale", Some("0.2.0")).stale("0.3.0");

    let output = vps.deploy("0.3.0");

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(vps.env_file().contains("APP_TAG=0.2.0\n"));
    assert!(
        stderr(&output).contains("0.3.0 did not report healthy"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn failed_first_deploy_has_nothing_to_roll_back_to() {
    let vps = Vps::new("first", None).broken("0.1.0");

    let output = vps.deploy("0.1.0");

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("no previous release"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn failed_rollback_is_reported_separately() {
    let vps = Vps::new("rollback-fails", Some("0.2.0"))
        .broken("0.3.0")
        .broken("0.2.0");

    let output = vps.deploy("0.3.0");

    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("rollback to 0.2.0 failed"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn version_that_is_not_semver_is_refused_before_touching_docker() {
    let vps = Vps::new("bad-version", Some("0.2.0"));

    for version in ["latest", "v0.3.0", "0.3.0; rm -rf /", ""] {
        let output = vps.deploy(version);
        assert_eq!(
            output.status.code(),
            Some(64),
            "{version:?}: {}",
            stderr(&output)
        );
    }
    assert!(vps.calls().is_empty(), "{:?}", vps.calls());
    assert_eq!(vps.running(), "0.2.0");
}
