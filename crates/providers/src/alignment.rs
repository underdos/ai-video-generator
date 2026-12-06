//! Word timings for audio that came with none, such as a Recorded Line's
//! take: when each word of the Line's text is spoken.
//!
//! [`proportional`] is the fallback: it spreads the take's duration over
//! the words in proportion to their length in characters.

use crate::speech::WordTiming;

/// Timings for the words of `text` spoken over `duration_ms`, each word
/// lasting in proportion to its character count. The first word starts at
/// 0 and the last ends at `duration_ms`; none for a text without words.
pub fn proportional(text: &str, duration_ms: u32) -> Vec<WordTiming> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let total: u64 = words.iter().map(|word| chars(word)).sum();
    let mut spoken: u64 = 0;
    words
        .into_iter()
        .map(|word| {
            let at = |chars: u64| {
                u32::try_from(u64::from(duration_ms) * chars / total.max(1)).unwrap_or(duration_ms)
            };
            let start_ms = at(spoken);
            spoken += chars(word);
            WordTiming {
                word: word.to_owned(),
                start_ms,
                end_ms: at(spoken),
            }
        })
        .collect()
}

fn chars(word: &str) -> u64 {
    u64::try_from(word.chars().count()).unwrap_or(u64::MAX)
}
