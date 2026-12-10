//! The kit API reference (what Claude is told) stays in sync with the kit
//! (#77): everything the kit exports is described, and nothing is described
//! that the kit does not have.

use std::collections::BTreeSet;

use renderer::kit::{API_REFERENCE, SOURCE};

/// Names after `export function|const|class` in the kit.
fn exports(source: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("export ")?;
            let rest = rest
                .strip_prefix("function ")
                .or_else(|| rest.strip_prefix("const "))
                .or_else(|| rest.strip_prefix("class "))?;
            Some(identifier(rest))
        })
        .collect()
}

/// The public members of `class Stage`: its methods (two-space indent, no
/// leading underscore) and the properties its constructor assigns.
fn stage_members(source: &str) -> BTreeSet<String> {
    let start = source
        .find("export class Stage")
        .expect("the kit has a Stage");
    let class = &source[start..];
    let end = class.find("\n}\n").expect("the Stage class ends");
    let mut members = BTreeSet::new();
    for line in class[..end].lines() {
        if let Some(rest) = line.strip_prefix("    this.") {
            let name = identifier(rest);
            if !name.starts_with('_') {
                members.insert(name);
            }
        } else if let Some(rest) = line.strip_prefix("  ") {
            let name = identifier(rest);
            if !name.is_empty()
                && !name.starts_with('_')
                && name != "constructor"
                && rest[name.len()..].starts_with('(')
                && rest.trim_end().ends_with('{')
            {
                members.insert(name);
            }
        }
    }
    members
}

fn identifier(text: &str) -> String {
    text.chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect()
}

/// `prefix.name` mentions in the reference.
fn mentions(reference: &str, prefix: &str) -> BTreeSet<String> {
    let needle = format!("{prefix}.");
    reference
        .match_indices(&needle)
        .filter(|(at, _)| {
            // `s.` must not be the tail of a longer word (`kit.cameraRig` ...).
            !reference[..*at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '/' | '_'))
        })
        .map(|(at, _)| identifier(&reference[at + needle.len()..]))
        .filter(|name| !name.is_empty())
        .collect()
}

#[test]
fn the_reference_describes_every_export_of_the_kit_and_only_those() {
    let exported = exports(SOURCE);
    assert!(exported.len() >= 10, "parsed too few exports: {exported:?}");
    let described = mentions(API_REFERENCE, "kit");
    let missing: Vec<_> = exported.difference(&described).collect();
    let unknown: Vec<_> = described.difference(&exported).collect();
    assert!(
        missing.is_empty(),
        "exported but not in kit-api.md: {missing:?}"
    );
    assert!(
        unknown.is_empty(),
        "in kit-api.md but not exported: {unknown:?}"
    );
}

#[test]
fn the_reference_describes_every_public_stage_member_and_only_those() {
    let members = stage_members(SOURCE);
    assert!(members.len() >= 8, "parsed too few members: {members:?}");
    let described = mentions(API_REFERENCE, "s");
    let missing: Vec<_> = members.difference(&described).collect();
    let unknown: Vec<_> = described.difference(&members).collect();
    assert!(
        missing.is_empty(),
        "Stage members not in kit-api.md: {missing:?}"
    );
    assert!(
        unknown.is_empty(),
        "in kit-api.md but not on Stage: {unknown:?}"
    );
}

#[test]
fn the_reference_is_short_enough_for_a_system_prompt() {
    // About 1-2k tokens: roughly 4 characters a token.
    let chars = API_REFERENCE.chars().count();
    assert!((2_000..=8_000).contains(&chars), "{chars} characters");
}

#[test]
fn the_parser_notices_a_new_export() {
    let source = format!("{SOURCE}\nexport function brandNew() {{}}\n");
    assert!(exports(&source).contains("brandNew"));
    assert!(!exports(SOURCE).contains("brandNew"));
}
