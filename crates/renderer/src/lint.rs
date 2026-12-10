//! A static check of a Coded Scene's HTML, run before it is rendered.
//!
//! The renderer enforces the offline rule at runtime (every outside request
//! is aborted), but a Scene that reaches for the network, a clock or
//! randomness is wrong even when it still renders, so the findings come back
//! as a list. A later ticket feeds them to the Quality Check.
//!
//! Comments are ignored: a Scene may say "no `Math.random` here" in a comment.

/// What a [`LintFinding`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LintRule {
    /// A URL that leaves the bundle: `http(s)://`, `ws(s)://`, or `//host`.
    ExternalUrl,
    /// `requestAnimationFrame`: a Scene is positioned by `seek(t)`, never by
    /// a running animation loop.
    AnimationFrame,
    /// `Date.now()`, `new Date()` or `performance.now()`.
    Clock,
    /// `Math.random()`: unseeded randomness differs between renders.
    Randomness,
    /// No `window.DURATION`.
    MissingDuration,
    /// No `window.seek`.
    MissingSeek,
}

/// One problem found in a Scene's HTML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintFinding {
    pub rule: LintRule,
    /// 1-based line of the problem, when it has one.
    pub line: Option<usize>,
    /// A sentence for the Operator, and for Claude when it fixes the Scene.
    pub message: String,
}

/// URLs that are identifiers, not requests (the SVG and XLink namespaces).
const NAMESPACE_PREFIXES: [&str; 4] = [
    "http://www.w3.org/",
    "https://www.w3.org/",
    "http://purl.org/",
    "https://purl.org/",
];

/// Everything wrong with `html`, in the order it appears; empty when clean.
pub fn lint(html: &str) -> Vec<LintFinding> {
    let code = blank_comments(html);
    let mut findings = Vec::new();
    for (index, line) in code.lines().enumerate() {
        let number = index + 1;
        for url in external_urls(line) {
            findings.push(finding(
                LintRule::ExternalUrl,
                Some(number),
                format!(
                    "line {number} loads {url}; a Scene may only load its own files, ./vendor/ and the Scene Kit"
                ),
            ));
        }
        for (needle, rule, advice) in [
            (
                "requestAnimationFrame",
                LintRule::AnimationFrame,
                "requestAnimationFrame is not allowed; position everything in seek(t)",
            ),
            (
                "Date.now",
                LintRule::Clock,
                "Date.now is not allowed; time is the t that seek(t) receives",
            ),
            (
                "new Date",
                LintRule::Clock,
                "new Date is not allowed; time is the t that seek(t) receives",
            ),
            (
                "performance.now",
                LintRule::Clock,
                "performance.now is not allowed; time is the t that seek(t) receives",
            ),
            (
                "Math.random",
                LintRule::Randomness,
                "Math.random is not allowed; use a seeded generator",
            ),
        ] {
            for _ in line.matches(needle) {
                findings.push(finding(
                    rule,
                    Some(number),
                    format!("line {number}: {advice}"),
                ));
            }
        }
    }
    if !defines(&code, "DURATION") {
        findings.push(finding(
            LintRule::MissingDuration,
            None,
            "window.DURATION is not set; the Scene must say how long it is in seconds".into(),
        ));
    }
    if !defines(&code, "seek") {
        findings.push(finding(
            LintRule::MissingSeek,
            None,
            "window.seek is not defined; the Scene must define seek(t)".into(),
        ));
    }
    findings
}

fn finding(rule: LintRule, line: Option<usize>, message: String) -> LintFinding {
    LintFinding {
        rule,
        line,
        message,
    }
}

/// Whether the code assigns `window.<name>` (a call like `window.seek(0)`
/// does not define it).
fn defines(code: &str, name: &str) -> bool {
    ["window", "globalThis"].iter().any(|global| {
        let needle = format!("{global}.{name}");
        code.match_indices(&needle).any(|(at, _)| {
            let rest = code[at + needle.len()..].trim_start();
            rest.starts_with('=') && !rest.starts_with("==")
        })
    })
}

/// `html` with every comment replaced by spaces, so line numbers still match.
fn blank_comments(html: &str) -> String {
    let chars: Vec<char> = html.chars().collect();
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    let starts = |at: usize, text: &str| {
        text.chars()
            .enumerate()
            .all(|(offset, c)| chars.get(at + offset) == Some(&c))
    };
    while i < chars.len() {
        let closing = if starts(i, "<!--") {
            Some("-->")
        } else if starts(i, "/*") {
            Some("*/")
        } else {
            None
        };
        if let Some(closing) = closing {
            while i < chars.len() && !starts(i, closing) {
                out.push(blank(chars[i]));
                i += 1;
            }
            for _ in closing.chars() {
                if i < chars.len() {
                    out.push(blank(chars[i]));
                    i += 1;
                }
            }
            continue;
        }
        // A `//` comment starts after whitespace or a statement end; after
        // `:` it is a URL, and after a quote or `(` a protocol-relative one.
        let line_comment = starts(i, "//")
            && (i == 0 || chars[i - 1].is_whitespace() || matches!(chars[i - 1], ';' | '{' | '}'));
        if line_comment {
            while i < chars.len() && chars[i] != '\n' {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn blank(c: char) -> char {
    if c == '\n' { '\n' } else { ' ' }
}

fn external_urls(line: &str) -> Vec<String> {
    let mut urls = Vec::new();
    for scheme in ["https://", "http://", "wss://", "ws://"] {
        for (at, _) in line.match_indices(scheme) {
            // `wss://` contains `ws://`? No, but `https://` contains `http`
            // followed by `s://`, so "http://" never matches inside it.
            let url = url_at(&line[at..]);
            if !NAMESPACE_PREFIXES.iter().any(|ns| url.starts_with(ns)) {
                urls.push(url);
            }
        }
    }
    let bytes = line.as_bytes();
    for (at, _) in line.match_indices("//") {
        let after_opener = at > 0 && matches!(bytes[at - 1], b'"' | b'\'' | b'(' | b'=');
        let host_follows = bytes.get(at + 2).is_some_and(|b| b.is_ascii_alphanumeric());
        if after_opener && host_follows {
            urls.push(url_at(&line[at..]));
        }
    }
    urls
}

fn url_at(rest: &str) -> String {
    rest.chars()
        .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | ')' | '<' | '>' | '`'))
        .collect()
}
