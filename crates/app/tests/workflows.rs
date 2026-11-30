//! Supply-chain rules for the GitHub Actions workflows (spec #1, CI/CD addendum):
//! every third-party action is pinned to a full commit SHA, and every workflow
//! declares least-privilege `permissions` at the top level.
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
