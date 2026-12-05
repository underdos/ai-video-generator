//! Every pen.dev design variable is exposed as a CSS custom property of the
//! same name with the same value (ADR-0006).
//!
//! `design/tokens.json` is the verbatim output of the pen.dev MCP call
//! `GetVariables()` on `design/ai-video-studio.pen`; refresh it whenever the
//! design's variables change.

use serde_json::Value;

const TOKENS_JSON: &str = include_str!("../../../design/tokens.json");
const TOKENS_CSS: &str = include_str!("../style/tokens.css");

/// `--name: value;` declarations in tokens.css, as (name, value) pairs.
fn css_declarations() -> Vec<(String, String)> {
    strip_comments(TOKENS_CSS)
        .split(';')
        .filter_map(|decl| {
            let decl = decl.rsplit(['{', '}']).next()?.trim();
            let (name, value) = decl.split_once(':')?;
            let name = name.trim().strip_prefix("--")?;
            Some((name.to_owned(), value.trim().to_owned()))
        })
        .collect()
}

fn strip_comments(css: &str) -> String {
    let mut out = String::new();
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start..]
            .find("*/")
            .map_or("", |end| &rest[start + end + 2..]);
    }
    out.push_str(rest);
    out
}

fn css_value(name: &str) -> Option<String> {
    css_declarations()
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v)
}

fn pen_variables() -> serde_json::Map<String, Value> {
    let json: Value = serde_json::from_str(TOKENS_JSON).unwrap();
    json["variables"].as_object().unwrap().clone()
}

#[test]
fn every_pen_variable_has_a_css_custom_property_of_the_same_name() {
    let variables = pen_variables();
    assert!(variables.len() >= 40, "tokens.json looks truncated");
    let missing: Vec<_> = variables
        .keys()
        .filter(|name| css_value(name).is_none())
        .collect();
    assert!(missing.is_empty(), "missing CSS variables: {missing:?}");
}

#[test]
fn css_values_match_the_pen_values() {
    for (name, variable) in pen_variables() {
        let css = css_value(&name).unwrap_or_default();
        let value = &variable["value"];
        match variable["type"].as_str().unwrap() {
            "color" => assert!(
                css.eq_ignore_ascii_case(value.as_str().unwrap()),
                "--{name}: expected {value}, got {css}"
            ),
            "number" => assert_eq!(css, format!("{value}px"), "--{name}"),
            "string" => {
                let family = format!("\"{}\"", value.as_str().unwrap());
                assert!(
                    css.starts_with(&family),
                    "--{name}: expected {family} first, got {css}"
                );
            }
            other => panic!("unhandled pen variable type {other} for {name}"),
        }
    }
}
