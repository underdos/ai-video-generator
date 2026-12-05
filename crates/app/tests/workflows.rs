//! Supply-chain rules for the GitHub Actions workflows (spec #1, CI/CD addendum):
//! every third-party action is pinned to a full commit SHA, and every workflow
//! declares least-privilege `permissions` at the top level. Release/CD rules
//! (US 106–109): the app master key never appears in a workflow, only the
//! `production` environment's deploy job uses the SSH secrets, and the
//! release-please files track the workspace version.
//!
//! Dependabot keeps the pinned SHAs current, so these rules never need relaxing.

use std::fs;
use std::path::{Path, PathBuf};

fn workflows() -> Vec<(PathBuf, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut files: Vec<_> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read {}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("yml" | "yaml")
            )
        })
        .map(|path| {
            let text = fs::read_to_string(&path).unwrap();
            (path, text)
        })
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no workflows found in {}", dir.display());
    files
}

/// The value of every `uses:` key (steps and reusable workflows), with its line number.
fn uses_refs(text: &str) -> Vec<(usize, String)> {
    text.lines()
        .enumerate()
        .filter_map(|(i, line)| {
            let line = line.trim_start();
            let line = line.strip_prefix("- ").unwrap_or(line).trim_start();
            let value = line.strip_prefix("uses:")?;
            let value = value.split('#').next()?.trim().trim_matches(['"', '\'']);
            Some((i + 1, value.to_owned()))
        })
        .collect()
}

fn is_pinned(reference: &str) -> bool {
    if reference.starts_with("./") {
        return true; // local action or workflow: versioned with this repository
    }
    if let Some(image) = reference.strip_prefix("docker://") {
        return image.contains("@sha256:");
    }
    match reference.rsplit_once('@') {
        Some((_, sha)) => {
            sha.len() == 40 && sha.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
        }
        None => false,
    }
}

#[test]
fn every_third_party_action_is_pinned_to_a_commit_sha() {
    let mut unpinned = Vec::new();
    for (path, text) in workflows() {
        for (line, reference) in uses_refs(&text) {
            if !is_pinned(&reference) {
                unpinned.push(format!("{}:{line}: {reference}", path.display()));
            }
        }
    }
    assert!(
        unpinned.is_empty(),
        "pin these to a full commit SHA (`owner/repo@<sha> # vX.Y.Z`):\n{}",
        unpinned.join("\n")
    );
}

#[test]
fn every_workflow_declares_least_privilege_permissions() {
    for (path, text) in workflows() {
        let top_level = text
            .lines()
            .find(|line| line.starts_with("permissions:"))
            .unwrap_or_else(|| panic!("{} has no top-level `permissions:`", path.display()));
        assert!(
            !top_level.contains("write-all"),
            "{} grants write-all at the top level",
            path.display()
        );
        assert!(
            !text.contains("permissions: write-all"),
            "{} grants write-all to a job",
            path.display()
        );
    }
}

#[test]
fn pin_check_rejects_tags_and_branches() {
    assert!(is_pinned(
        "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1"
    ));
    assert!(is_pinned(
        "github/codeql-action/upload-sarif@3d3c42e5aac5ba805825da76410c181273ba90b1"
    ));
    assert!(is_pinned("./.github/actions/setup"));
    assert!(is_pinned("docker://alpine@sha256:0123"));
    assert!(!is_pinned("actions/checkout@v4"));
    assert!(!is_pinned("actions/checkout@main"));
    assert!(!is_pinned("actions/checkout"));
    assert!(!is_pinned("docker://alpine:3"));
}

/// Lines that are not YAML comments.
fn code_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
}

/// Each job of a workflow as `(id, text)`: the lines under `jobs:` indented two spaces.
fn jobs(text: &str) -> Vec<(String, String)> {
    let mut jobs: Vec<(String, String)> = Vec::new();
    let mut in_jobs = false;
    for line in text.lines() {
        if !line.starts_with(' ') && !line.is_empty() {
            in_jobs = line.starts_with("jobs:");
            continue;
        }
        if !in_jobs {
            continue;
        }
        let is_header = line.starts_with("  ")
            && !line.starts_with("   ")
            && line.trim_end().ends_with(':')
            && !line.trim_start().starts_with('#');
        if is_header {
            jobs.push((line.trim().trim_end_matches(':').to_owned(), String::new()));
        } else if let Some((_, body)) = jobs.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    jobs
}

fn repo_file(path: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

#[test]
fn app_master_key_never_enters_github() {
    // ADR-0005: the master key lives only on the server.
    for (path, text) in workflows() {
        for line in code_lines(&text) {
            assert!(
                !line.contains("MASTER_KEY"),
                "{} uses the app master key: {line}",
                path.display()
            );
        }
    }
}

#[test]
fn only_production_environment_jobs_use_the_deploy_secrets() {
    let mut deploy_jobs = 0;
    for (path, text) in workflows() {
        for (id, body) in jobs(&text) {
            if !body.contains("secrets.SSH_") {
                continue;
            }
            deploy_jobs += 1;
            assert!(
                code_lines(&body).any(|line| line.trim() == "environment: production"),
                "{} job `{id}` uses SSH secrets outside the `production` environment",
                path.display()
            );
            assert!(
                body.contains("deploy/deploy.sh"),
                "{} job `{id}` deploys without deploy/deploy.sh (health check + rollback)",
                path.display()
            );
        }
    }
    assert_eq!(deploy_jobs, 1, "exactly one job deploys to the VPS");
}

#[test]
fn release_manifest_tracks_the_workspace_version() {
    // release-please bumps `[workspace.package] version` and Cargo.lock; every crate
    // must inherit it, or the binary's /health version drifts from the release tag
    // (the deploy health check compares them).
    let manifest: serde_json::Value =
        serde_json::from_str(&repo_file(".release-please-manifest.json")).unwrap();
    let cargo_toml = repo_file("Cargo.toml");
    let workspace_version = cargo_toml
        .split("[workspace.package]")
        .nth(1)
        .and_then(|section| section.lines().find(|l| l.starts_with("version")))
        .and_then(|line| line.split('"').nth(1))
        .expect("[workspace.package] version");
    assert_eq!(manifest["."], workspace_version);

    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for entry in fs::read_dir(&crates).unwrap() {
        let crate_manifest = entry.unwrap().path().join("Cargo.toml");
        if let Ok(text) = fs::read_to_string(&crate_manifest) {
            assert!(
                text.lines().any(|l| l.trim() == "version.workspace = true"),
                "{} must use `version.workspace = true`",
                crate_manifest.display()
            );
        }
    }

    let config: serde_json::Value =
        serde_json::from_str(&repo_file("release-please-config.json")).unwrap();
    let bumped: Vec<_> = config["packages"]["."]["extra-files"]
        .as_array()
        .expect("extra-files")
        .iter()
        .map(|f| f["path"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(bumped, ["Cargo.toml", "Cargo.lock"]);
}
