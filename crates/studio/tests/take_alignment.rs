//! Seam 1: takes become Working Files that mix and caption like TTS Lines
//! (spec #41, US 21–23). Each take (recorded or uploaded) is cleaned up
//! with `ffmpeg` and aligned to its Line's text; the alignment is charged
//! to the ledger. When alignment fails, is unsure, or can't be paid for,
//! the words are split by character count and the take is marked
//! "timing perkiraan". The Final Video's Captions follow the aligned
//! timings.

mod common;

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use common::{Harness, TempDir, short_niche, studio_with, take};
use providers::alignment::{Aligned, proportional};
use providers::speech::WordTiming;
use providers::stand_in::{StandInAligner, Unavailable};
use providers::{Capability, Cost, Provider, ProviderError, Providers};
use studio::Clock as _;
use studio::{
    NarratorVoice, NicheId, ProductionId, ProductionStatus, RecordingGate, RecordingGateError,
    RecordingLine, StartProduction, Step, Studio, Usd, VoiceId,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

/// What an alignment costs in these tests: 10 s at $0.20 an hour.
const ALIGNMENT_COST: Cost = Cost::from_micros(556);

async fn harness(aligner: &StandInAligner) -> Harness {
    studio_with(Providers {
        aligner: Arc::new(aligner.clone()),
        ..Providers::stand_ins()
    })
    .await
}

async fn narrated_by_operator(studio: &Studio, niche: NicheId) {
    let mut style = studio.niche(niche).await.unwrap().unwrap().style;
    style.narrator_voice = Some(NarratorVoice {
        id: VoiceId::operator().to_string(),
        name: "Suara saya".into(),
    });
    studio.edit_niche_style(niche, style).await.unwrap();
}

/// A Production narrated in the Operator's own voice, waiting at the
/// Recording Gate.
async fn at_recording_gate(studio: &Studio, dry_run: bool) -> ProductionId {
    let niche = short_niche(studio).await;
    narrated_by_operator(studio, niche).await;
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            narrator_voice: None,
            dry_run,
        })
        .await
        .unwrap();
    common::work_to_storyboard_gate(studio, id).await;
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Recording)
    );
    id
}

async fn gate(studio: &Studio, id: ProductionId) -> RecordingGate {
    studio.recording_gate(id).await.unwrap().unwrap()
}

async fn first_line(studio: &Studio, id: ProductionId) -> RecordingLine {
    gate(studio, id).await.lines.remove(0)
}

fn ffmpeg(args: &[&str]) -> Vec<u8> {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-loglevel", "error", "-y"])
        .args(args)
        .output()
        .expect("ffmpeg runs");
    assert!(
        output.status.success(),
        "ffmpeg {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// A take as a file of `name` (its extension picks the format): 1 s of
/// silence, `speech` seconds of a quiet tone, then 1 s of silence.
fn padded_take(dir: &TempDir, name: &str, speech: f64) -> Vec<u8> {
    let file = dir.path().join(name);
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "aevalsrc=0:s=48000:d=1",
        "-f",
        "lavfi",
        "-i",
        &format!("aevalsrc=0.05*sin(2*PI*300*t):s=48000:d={speech}"),
        "-f",
        "lavfi",
        "-i",
        "aevalsrc=0:s=48000:d=1",
        "-filter_complex",
        "[0][1][2]concat=n=3:v=0:a=1",
        file.to_str().unwrap(),
    ]);
    std::fs::read(file).unwrap()
}

fn alignment_charges(entries: &[studio::SpendingEntry]) -> Vec<&studio::SpendingEntry> {
    entries
        .iter()
        .filter(|entry| entry.charge.capability == Capability::Alignment)
        .collect()
}

/// Words packed into the last 40% of the take, so they differ from the
/// proportional split.
fn late_words(text: &str, duration_ms: u32) -> Vec<WordTiming> {
    let start = duration_ms * 6 / 10;
    proportional(text, duration_ms - start)
        .into_iter()
        .map(|word| WordTiming {
            start_ms: word.start_ms + start,
            end_ms: word.end_ms + start,
            ..word
        })
        .collect()
}

#[tokio::test]
async fn a_take_is_cleaned_aligned_to_its_line_and_the_alignment_is_charged() {
    let aligner = StandInAligner::new();
    aligner.script().charge(ALIGNMENT_COST);
    aligner.answer_with(|request| Aligned {
        words: late_words(&request.text, request.duration_ms),
        confident: true,
    });
    let harness = harness(&aligner).await;
    let studio = &harness.studio;
    let id = at_recording_gate(studio, false).await;
    let line = first_line(studio, id).await;
    let dir = TempDir::new();

    let take = studio
        .record_take(id, line.id, &padded_take(&dir, "take.wav", 2.0))
        .await
        .unwrap();

    // Silence trimmed (0.1 s kept at each end), in the Working File format.
    assert!(
        (1_950..=2_400).contains(&take.duration_ms),
        "{} ms",
        take.duration_ms
    );
    assert_eq!(take.key, format!("line-{}/voice.mp3", line.id.get()));
    assert!(!take.timing_estimated);
    let duration = u32::try_from(take.duration_ms).unwrap();
    assert_eq!(take.words, late_words(&line.text, duration));
    let requests = aligner.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].text, line.text);
    assert_eq!(requests[0].language, "id");
    assert_eq!(requests[0].duration_ms, duration);
    assert_eq!(requests[0].audio.extension, "mp3");
    let stored = gate(studio, id).await.lines.remove(0).take.unwrap();
    assert_eq!(stored, take);

    let spending = studio.production_spending(id).await.unwrap();
    let charges = alignment_charges(&spending);
    assert_eq!(charges.len(), 1, "{spending:?}");
    assert_eq!(charges[0].charge.cost, ALIGNMENT_COST);
    assert_eq!(charges[0].charge.provider, Provider::ElevenLabs);
    assert_eq!(charges[0].charge.step, Step::Recording.slug());
}

#[tokio::test]
async fn when_alignment_fails_the_words_are_split_by_characters_and_marked_estimated() {
    let aligner = StandInAligner::new();
    aligner.script().charge(ALIGNMENT_COST);
    aligner
        .script()
        .fail_next(1, ProviderError::fatal("no ElevenLabs API key is saved"));
    let harness = harness(&aligner).await;
    let studio = &harness.studio;
    let id = at_recording_gate(studio, false).await;
    let line = first_line(studio, id).await;

    let first = studio.record_take(id, line.id, &take(2_000)).await.unwrap();

    assert!(first.timing_estimated);
    let duration = u32::try_from(first.duration_ms).unwrap();
    assert_eq!(first.words, proportional(&line.text, duration));
    let spending = studio.production_spending(id).await.unwrap();
    assert!(alignment_charges(&spending).is_empty(), "{spending:?}");
    let activity = studio.production_activity(id).await.unwrap();
    assert!(
        activity
            .iter()
            .any(|event| event.message.contains("timing perkiraan")),
        "{activity:?}"
    );

    // A new take that aligns well is no longer an estimate.
    let again = studio.record_take(id, line.id, &take(2_000)).await.unwrap();
    assert!(!again.timing_estimated);
}

#[tokio::test]
async fn an_unsure_alignment_is_paid_for_but_its_words_are_split_by_characters() {
    let aligner = StandInAligner::new();
    aligner.script().charge(ALIGNMENT_COST);
    aligner.answer_with(|request| Aligned {
        words: late_words(&request.text, request.duration_ms),
        confident: false,
    });
    let harness = harness(&aligner).await;
    let studio = &harness.studio;
    let id = at_recording_gate(studio, false).await;
    let line = first_line(studio, id).await;

    let take = studio.record_take(id, line.id, &take(2_000)).await.unwrap();

    assert!(take.timing_estimated);
    let duration = u32::try_from(take.duration_ms).unwrap();
    assert_eq!(take.words, proportional(&line.text, duration));
    let spending = studio.production_spending(id).await.unwrap();
    assert_eq!(alignment_charges(&spending).len(), 1);
}

#[tokio::test]
async fn at_the_monthly_spending_limit_takes_are_not_aligned() {
    let aligner = StandInAligner::new();
    let harness = harness(&aligner).await;
    let studio = &harness.studio;
    let id = at_recording_gate(studio, false).await;
    let line = first_line(studio, id).await;
    studio
        .set_monthly_spending_limit(Usd::from_cents(1))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO spending (production_id, provider, capability, step, cost_micros, note, \
         recorded_at) VALUES ($1, 'fal', 'image', 'storyboard', 20000, 'earlier', $2)",
    )
    .bind(id.get())
    .bind(harness.clock.now())
    .execute(&harness.pool)
    .await
    .unwrap();

    let take = studio.record_take(id, line.id, &take(1_500)).await.unwrap();

    assert!(take.timing_estimated);
    assert!(aligner.requests().is_empty());
}

#[tokio::test]
async fn dry_runs_align_with_the_stand_in() {
    // The real aligner isn't there; a Dry Run never uses it.
    let harness = studio_with(Providers {
        aligner: Arc::new(Unavailable),
        ..Providers::stand_ins()
    })
    .await;
    let studio = &harness.studio;
    let dry_run = at_recording_gate(studio, true).await;
    let real = at_recording_gate(studio, false).await;

    let line = first_line(studio, dry_run).await;
    let dry = studio
        .record_take(dry_run, line.id, &take(1_500))
        .await
        .unwrap();
    let line = first_line(studio, real).await;
    let unaligned = studio
        .record_take(real, line.id, &take(1_500))
        .await
        .unwrap();

    assert!(!dry.timing_estimated);
    assert!(unaligned.timing_estimated);
}

#[tokio::test]
async fn uploads_in_the_common_audio_formats_become_the_lines_voice() {
    let aligner = StandInAligner::new();
    let harness = harness(&aligner).await;
    let studio = &harness.studio;
    let id = at_recording_gate(studio, false).await;
    let line = first_line(studio, id).await;
    let dir = TempDir::new();

    for name in ["take.mp3", "take.m4a", "take.webm", "take.ogg", "take.wav"] {
        let take = studio
            .record_take(id, line.id, &padded_take(&dir, name, 1.5))
            .await
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(take.key, format!("line-{}/voice.mp3", line.id.get()));
        assert!(
            (1_450..=1_900).contains(&take.duration_ms),
            "{name}: {} ms",
            take.duration_ms
        );
    }
    assert_eq!(
        gate(studio, id).await.lines[0].take.as_ref().unwrap().takes,
        5
    );
    // Only the current take is kept.
    let line_dir =
        harness
            .assets
            .path()
            .join(format!("productions/{}/line-{}", id.get(), line.id.get()));
    let files: Vec<_> = std::fs::read_dir(&line_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(files, ["voice.mp3"], "{line_dir:?}");
}

#[tokio::test]
async fn a_take_without_any_sound_is_refused() {
    let aligner = StandInAligner::new();
    let harness = harness(&aligner).await;
    let studio = &harness.studio;
    let id = at_recording_gate(studio, false).await;
    let line = first_line(studio, id).await;
    let dir = TempDir::new();
    let file = dir.path().join("silence.wav");
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "aevalsrc=0:s=48000:d=2",
        file.to_str().unwrap(),
    ]);

    let result = studio
        .record_take(id, line.id, &std::fs::read(&file).unwrap())
        .await;

    assert!(
        matches!(result, Err(RecordingGateError::NoSound)),
        "{result:?}"
    );
    assert!(gate(studio, id).await.lines[0].take.is_none());
}

/// Near-white pixels in the frame shown at `at` seconds. The stand-in
/// stills are dark red, so only Captions are white.
fn white_pixels(video: &Path, at: f64) -> usize {
    let rgb = ffmpeg(&[
        "-ss",
        &format!("{at:.3}"),
        "-i",
        video.to_str().unwrap(),
        "-frames:v",
        "1",
        "-vf",
        "scale=270:-2",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-",
    ]);
    rgb.chunks(3)
        .filter(|p| p.iter().all(|channel| *channel > 200))
        .count()
}

#[tokio::test]
async fn a_production_with_recorded_lines_reaches_a_final_video_captioned_by_the_aligned_timings() {
    let aligner = StandInAligner::new();
    aligner.answer_with(|request| Aligned {
        words: late_words(&request.text, request.duration_ms),
        confident: true,
    });
    let harness = harness(&aligner).await;
    let studio = &harness.studio;
    let id = at_recording_gate(studio, false).await;
    for line in gate(studio, id).await.lines {
        studio.record_take(id, line.id, &take(3_000)).await.unwrap();
    }
    studio.finish_recording(id).await.unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let video = production.final_video.expect("a Final Video");
    // The first Line starts the video; its words come in its last 40%
    // (from about 1.8 s), where an even split would start at once.
    assert_eq!(white_pixels(&video, 0.6), 0, "no Caption before the words");
    assert!(
        white_pixels(&video, 2.4) > 50,
        "a Caption once the first word is spoken"
    );
    let voicing = studio.production_voicing(id).await.unwrap().unwrap();
    let first = &voicing.scenes[0].lines[0];
    let duration = first.duration_ms.unwrap();
    assert_eq!(first.words, late_words(&first.text, duration));
}
