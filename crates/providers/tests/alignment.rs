//! Seam 2: the proportional word timings for a take without any (the
//! fallback alignment).

use providers::alignment::proportional;
use providers::speech::WordTiming;

fn timing(word: &str, start_ms: u32, end_ms: u32) -> WordTiming {
    WordTiming {
        word: word.into(),
        start_ms,
        end_ms,
    }
}

#[test]
fn a_takes_duration_is_spread_over_its_words_by_their_length() {
    // 4 + 2 + 4 + 8 = 18 characters over 1.8 s: 100 ms a character.
    assert_eq!(
        proportional("Raka  ke  sana malamnya", 1_800),
        vec![
            timing("Raka", 0, 400),
            timing("ke", 400, 600),
            timing("sana", 600, 1_000),
            timing("malamnya", 1_000, 1_800),
        ]
    );
}

#[test]
fn a_text_without_words_has_no_timings() {
    assert!(proportional("  ", 1_000).is_empty());
}
