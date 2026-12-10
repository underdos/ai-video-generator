//! Lint of Coded Scene HTML before it is rendered (#76).

use renderer::lint::{LintRule, lint};

const CLEAN: &str = include_str!("fixtures/clean.html");

fn rules(html: &str) -> Vec<LintRule> {
    lint(html).into_iter().map(|finding| finding.rule).collect()
}

#[test]
fn a_clean_scene_passes() {
    assert_eq!(lint(CLEAN), vec![]);
}

#[test]
fn request_animation_frame_is_caught() {
    let html = CLEAN.replace("/*TICK*/", "requestAnimationFrame(() => {});");
    assert_eq!(rules(&html), vec![LintRule::AnimationFrame]);
}

#[test]
fn math_random_is_caught() {
    let html = CLEAN.replace("/*TICK*/", "const r = Math.random();");
    assert_eq!(rules(&html), vec![LintRule::Randomness]);
}

#[test]
fn clocks_are_caught() {
    for call in ["Date.now()", "performance.now()", "new Date()"] {
        let html = CLEAN.replace("/*TICK*/", &format!("const t = {call};"));
        assert_eq!(rules(&html), vec![LintRule::Clock], "{call}");
    }
}

#[test]
fn an_external_url_is_caught_with_its_line() {
    let html = CLEAN.replace(
        "<!--HEAD-->",
        "<script src=\"https://cdn.example.com/three.js\"></script>",
    );
    let findings = lint(&html);
    assert_eq!(
        findings.iter().map(|f| f.rule).collect::<Vec<_>>(),
        vec![LintRule::ExternalUrl]
    );
    assert!(
        findings[0]
            .message
            .contains("https://cdn.example.com/three.js")
    );
    let line = html
        .lines()
        .position(|l| l.contains("cdn.example.com"))
        .unwrap()
        + 1;
    assert_eq!(findings[0].line, Some(line));
}

#[test]
fn protocol_relative_urls_are_caught() {
    let html = CLEAN.replace(
        "<!--HEAD-->",
        "<link rel=\"stylesheet\" href=\"//fonts.example.com/a.css\">",
    );
    assert_eq!(rules(&html), vec![LintRule::ExternalUrl]);
}

#[test]
fn the_svg_namespace_is_not_an_external_url() {
    let html = CLEAN.replace(
        "<!--HEAD-->",
        "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
    );
    assert_eq!(lint(&html), vec![]);
}

#[test]
fn a_comment_that_mentions_a_banned_call_is_fine() {
    let html = CLEAN.replace(
        "/*TICK*/",
        "// never use requestAnimationFrame or Math.random here\n/* Date.now() is out too */",
    );
    assert_eq!(lint(&html), vec![]);
}

#[test]
fn a_missing_duration_or_seek_is_caught() {
    let no_duration = CLEAN.replace("window.DURATION = 1;", "");
    assert_eq!(rules(&no_duration), vec![LintRule::MissingDuration]);
    let no_seek = CLEAN.replace("window.seek =", "window.go =");
    assert_eq!(rules(&no_seek), vec![LintRule::MissingSeek]);
}
