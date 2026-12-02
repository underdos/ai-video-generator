//! Captions (US 80): the spoken words, burned in word by word from the
//! voices' word timestamps, in the Niche's caption style.
//!
//! Captions are written as an ASS subtitle script that `ffmpeg`'s `ass`
//! filter (libass) draws onto the video. Each Line's words are shown in
//! short groups; every word gets its own event from the moment it is
//! spoken, so the group builds up (Bold Pop, Minimal) or the spoken word
//! lights up (Karaoke).

use std::fmt::Write as _;
use std::time::Duration;

/// Every Caption of a Final Video.
#[derive(Debug, Clone, PartialEq)]
pub struct Captions {
    pub style: CaptionStyle,
    /// The voiced Lines, in time order. A word group never spans two Lines.
    pub lines: Vec<CaptionLine>,
}

/// The words of one voiced Line.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptionLine {
    pub words: Vec<CaptionWord>,
}

/// One spoken word and when it is spoken, on the video's timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptionWord {
    pub text: String,
    pub start: Duration,
    pub end: Duration,
}

/// How Captions look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptionStyle {
    /// Big, heavy upper-case words that pop in one by one.
    BoldPop,
    /// Small lower-case words that appear one by one.
    Minimal,
    /// The whole group in lower case; the spoken word lights up in the
    /// accent colour, in upper case.
    Karaoke,
}

/// The design's `--accent-hover` (#FF2B31) as an ASS colour (`&HBBGGRR&`).
const ACCENT: &str = "&H312BFF&";
const WHITE: &str = "&HFFFFFF&";
/// How long a group stays up after its last word, unless the next group
/// starts sooner.
const HOLD: Duration = Duration::from_millis(400);
/// The font. libass falls back to another installed font when it is
/// missing.
const FONT: &str = "DejaVu Sans";

struct Look {
    /// Font size as a share of the frame's shorter side.
    size: f64,
    bold: bool,
    /// Outline width as a share of the font size.
    outline: f64,
    /// Most words shown at once.
    group: usize,
}

impl CaptionStyle {
    fn look(self) -> Look {
        match self {
            CaptionStyle::BoldPop => Look {
                size: 0.1,
                bold: true,
                outline: 0.07,
                group: 3,
            },
            CaptionStyle::Minimal => Look {
                size: 0.062,
                bold: false,
                outline: 0.05,
                group: 4,
            },
            CaptionStyle::Karaoke => Look {
                size: 0.092,
                bold: true,
                outline: 0.07,
                group: 3,
            },
        }
    }
}

/// The ASS script that draws `captions` on a `width` × `height` video.
pub(crate) fn script(captions: &Captions, width: u32, height: u32) -> String {
    let look = captions.style.look();
    let size = (f64::from(width.min(height)) * look.size).round();
    let outline = (size * look.outline).round().max(1.0);
    // Portrait videos keep Captions above the platforms' own buttons and
    // titles; landscape ones sit near the bottom.
    let margin_v = if height > width {
        f64::from(height) * 0.27
    } else {
        f64::from(height) * 0.1
    }
    .round();
    let margin_h = (f64::from(width) * 0.08).round();
    let bold = if look.bold { -1 } else { 0 };

    let mut out = String::new();
    let _ = write!(
        out,
        "[Script Info]\nScriptType: v4.00+\nPlayResX: {width}\nPlayResY: {height}\n\
         WrapStyle: 0\nScaledBorderAndShadow: yes\n\n\
         [V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, \
         OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, \
         Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, \
         Encoding\n\
         Style: Caption,{FONT},{size},&H00FFFFFF,&H00FFFFFF,&H00000000,&H80000000,{bold},0,0,0,\
         100,100,0,0,1,{outline},{shadow},2,{margin_h},{margin_h},{margin_v},1\n\n\
         [Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, \
         Text\n",
        shadow = (outline / 2.0).round(),
    );

    let groups = groups(captions, look.group);
    for (index, group) in groups.iter().enumerate() {
        let next_start = groups.get(index + 1).map(|next| next[0].start);
        let last = group[group.len() - 1];
        let mut group_end = last.end.max(last.start) + HOLD;
        if let Some(next_start) = next_start {
            group_end = group_end.min(next_start);
        }
        for (current, word) in group.iter().enumerate() {
            let end = group
                .get(current + 1)
                .map_or(group_end, |next| next.start)
                .max(word.start + Duration::from_millis(10));
            let text = text(captions.style, group, current);
            let _ = writeln!(
                out,
                "Dialogue: 0,{},{},Caption,,0,0,0,,{text}",
                timestamp(word.start),
                timestamp(end),
            );
        }
    }
    out
}

/// Each Line's words in groups of at most `size`, ending a group early
/// after a word that closes a clause.
fn groups(captions: &Captions, size: usize) -> Vec<Vec<&CaptionWord>> {
    let mut groups = Vec::new();
    for line in &captions.lines {
        let mut group: Vec<&CaptionWord> = Vec::new();
        for word in line
            .words
            .iter()
            .filter(|word| !clean(&word.text).is_empty())
        {
            group.push(word);
            let clause = word
                .text
                .trim_end()
                .ends_with(['.', ',', '!', '?', ';', ':']);
            if group.len() == size || clause {
                groups.push(std::mem::take(&mut group));
            }
        }
        if !group.is_empty() {
            groups.push(group);
        }
    }
    groups
}

/// The event text while the `current` word of `group` is spoken.
fn text(style: CaptionStyle, group: &[&CaptionWord], current: usize) -> String {
    let upper = |word: &CaptionWord| clean(&word.text).to_uppercase();
    let lower = |word: &CaptionWord| clean(&word.text).to_lowercase();
    match style {
        CaptionStyle::BoldPop => {
            let mut words: Vec<String> = group[..current].iter().map(|w| upper(w)).collect();
            words.push(format!(
                "{{\\fscx118\\fscy118\\t(0,90,\\fscx100\\fscy100)}}{}",
                upper(group[current])
            ));
            words.join(" ")
        }
        CaptionStyle::Minimal => group[..=current]
            .iter()
            .map(|w| lower(w))
            .collect::<Vec<_>>()
            .join(" "),
        CaptionStyle::Karaoke => group
            .iter()
            .enumerate()
            .map(|(index, word)| {
                if index == current {
                    format!("{{\\c{ACCENT}}}{}{{\\c{WHITE}}}", upper(word))
                } else {
                    lower(word)
                }
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// `word` without the characters ASS gives a meaning to.
fn clean(word: &str) -> String {
    word.chars()
        .filter(|c| !matches!(c, '{' | '}' | '\\') && !c.is_control())
        .collect::<String>()
        .trim()
        .to_owned()
}

/// `H:MM:SS.cc`.
fn timestamp(at: Duration) -> String {
    let centis = at.as_millis() / 10;
    let (hours, rest) = (centis / 360_000, centis % 360_000);
    let (minutes, rest) = (rest / 6_000, rest % 6_000);
    let (seconds, centis) = (rest / 100, rest % 100);
    format!("{hours}:{minutes:02}:{seconds:02}.{centis:02}")
}
