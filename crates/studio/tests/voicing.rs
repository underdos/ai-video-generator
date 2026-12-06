//! Seam 1: voicing every Line with the Niche's Narrator, Scene durations
//! taken from the voiced Lines, and the duration-fit loop that trims or
//! extends the Story when the voiced total misses the target by more than
//! ±10% (spec #1, US 51, 54, 55; ADR-0004).

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{short_niche, studio_with, work_through_gates};
use compositor::Compositor;
use providers::stand_in::{
    STAND_IN_DELIVERY, STAND_IN_FITTED_DELIVERY, StandInSpeech, StandInWriter,
};
use providers::{ProviderError, Providers};
use studio::{
    Capability, NarratorVoice, NicheId, ProductionId, ProductionStatus, StartProduction, Step,
    StepState, Studio, Voicing,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";
const NARRATOR: &str = "Xb7hH8MSUJpSbSDYk0k2";

/// Real (not Dry Run) providers: stand-ins whose speech and writer the test
/// can script and inspect.
struct Scripted {
    writer: StandInWriter,
    speech: StandInSpeech,
}

impl Scripted {
    fn new() -> Self {
        Self {
            writer: StandInWriter::new(),
            speech: StandInSpeech::new(),
        }
    }

    fn providers(&self) -> Providers {
        Providers {
            writer: Arc::new(self.writer.clone()),
            speech: Arc::new(self.speech.clone()),
            ..Providers::stand_ins()
        }
    }
}

async fn with_narrator(studio: &Studio, niche: NicheId) {
    let mut style = studio.niche(niche).await.unwrap().unwrap().style;
    style.narrator_voice = Some(NarratorVoice {
        id: NARRATOR.into(),
        name: "Budi Narator".into(),
    });
    studio.edit_niche_style(niche, style).await.unwrap();
}

async fn produce(studio: &Studio, niche: NicheId) -> ProductionId {
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    work_through_gates(studio, id).await;
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    id
}

async fn voicing(studio: &Studio, id: ProductionId) -> Voicing {
    studio
        .production_voicing(id)
        .await
        .unwrap()
        .expect("the Production has a voiced Story")
}

fn assert_within_tolerance(actual_ms: u32, target_ms: u32) {
    let (actual, target) = (f64::from(actual_ms), f64::from(target_ms));
    assert!(
        (actual - target).abs() <= target * 0.1,
        "voiced total {actual_ms} ms is not within ±10% of {target_ms} ms"
    );
}

#[tokio::test]
async fn a_production_can_override_the_niches_narrator_voice() {
    let scripted = Scripted::new();
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    with_narrator(studio, niche).await;
    let other = NarratorVoice {
        id: "elevenlabs:pNInz6obpgDQGcFmaJgB".into(),
        name: "Sari".into(),
    };

    let id = studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            narrator_voice: Some(other.clone()),
            dry_run: false,
        })
        .await
        .unwrap();
    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert_eq!(production.narrator_voice, Some(other.clone()));
    let spoken = scripted.speech.spoken();
    assert!(!spoken.is_empty());
    assert!(
        spoken
            .iter()
            .all(|request| request.voice == "pNInz6obpgDQGcFmaJgB"),
        "{spoken:?}"
    );
    // The Niche keeps its own Narrator for its other Productions.
    let style = studio.niche(niche).await.unwrap().unwrap().style;
    assert_eq!(
        style.narrator_voice.map(|voice| voice.id),
        Some(format!("elevenlabs:{NARRATOR}"))
    );
    let next = produce(studio, niche).await;
    assert_eq!(
        studio
            .production(next)
            .await
            .unwrap()
            .unwrap()
            .narrator_voice,
        None
    );
    assert!(scripted.speech.spoken().last().unwrap().voice == NARRATOR);
}

#[tokio::test]
async fn every_line_is_voiced_by_the_narrator_and_its_word_timestamps_are_kept() {
    let scripted = Scripted::new();
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    with_narrator(studio, niche).await;

    let id = produce(studio, niche).await;

    let voicing = voicing(studio, id).await;
    let lines: Vec<_> = voicing.scenes.iter().flat_map(|s| &s.lines).collect();
    assert!(lines.len() >= 2, "{voicing:?}");
    assert_eq!(voicing.lines, lines.len() as u32);
    assert_eq!(voicing.voiced_lines, voicing.lines);
    let spoken = scripted.speech.spoken();
    assert_eq!(spoken.len(), lines.len(), "one voice per Line");
    assert!(spoken.iter().all(|request| request.voice == NARRATOR));
    for line in &lines {
        let words: Vec<&str> = line.text.split_whitespace().collect();
        let timed: Vec<&str> = line.words.iter().map(|w| w.word.as_str()).collect();
        assert_eq!(timed, words, "{line:?}");
        assert!(line.words.windows(2).all(|w| w[0].end_ms <= w[1].start_ms));
        // The stand-in Narrator speaks at a steady 400 ms per word.
        assert_eq!(line.duration_ms, Some(400 * words.len() as u32));
        let audio = line.audio.as_ref().expect("a voice file");
        assert!(audio.is_file(), "{audio:?}");
    }
    assert_eq!(
        voicing.fits, 0,
        "15 s voiced for a 15 s target needs no fit"
    );
}

#[tokio::test]
async fn each_scene_lasts_as_long_as_its_voiced_lines() {
    let scripted = Scripted::new();
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = produce(studio, niche).await;

    let voicing = voicing(studio, id).await;
    let mut total = 0;
    for scene in &voicing.scenes {
        let duration = scene.duration_ms.expect("a voiced Scene has a duration");
        let mut cursor = 0;
        for line in &scene.lines {
            let start = line.start_ms.expect("a voiced Line is placed");
            assert!(start >= cursor, "Lines do not overlap: {scene:?}");
            cursor = start + line.duration_ms.unwrap();
        }
        assert_eq!(scene.lines[0].start_ms, Some(0));
        assert!(
            duration >= cursor && duration - cursor < 500,
            "the Scene ends just after its last Line: {scene:?}"
        );
        total += duration;
    }
    assert_eq!(voicing.duration_ms, Some(total));
    assert_eq!(voicing.target_ms, 15_000);
}

#[tokio::test]
async fn a_story_voiced_too_long_is_trimmed_and_only_its_changed_lines_are_voiced_again() {
    let scripted = Scripted::new();
    // 15% slower than the Word Budget assumes: about 18 s for a 15 s target.
    scripted.speech.set_ms_per_word(460);
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = produce(studio, niche).await;

    let voicing = voicing(studio, id).await;
    assert_eq!(voicing.fits, 1);
    assert_within_tolerance(voicing.duration_ms.unwrap(), 15_000);
    let first_pass = voicing.lines as usize;
    let spoken = scripted.speech.spoken();
    let (original, again) = spoken.split_at(first_pass);
    assert!(
        !again.is_empty() && again.len() < first_pass,
        "only some Lines are voiced again: {} of {first_pass}",
        again.len()
    );
    let final_lines: Vec<_> = voicing.scenes.iter().flat_map(|s| &s.lines).collect();
    let mut changed = Vec::new();
    for (line, before) in final_lines.iter().zip(original) {
        if line.text != before.text {
            changed.push(line.text.clone());
        }
    }
    let revoiced: Vec<String> = again.iter().map(|request| request.text.clone()).collect();
    assert_eq!(
        revoiced, changed,
        "exactly the changed Lines are voiced again"
    );
    // The changed Lines got fresh delivery notes; the others kept theirs.
    let review = studio.story_review(id).await.unwrap().unwrap();
    for line in review.scenes.iter().flat_map(|scene| &scene.lines) {
        let note = if changed.contains(&line.text) {
            STAND_IN_FITTED_DELIVERY
        } else {
            STAND_IN_DELIVERY
        };
        assert_eq!(line.delivery.as_deref(), Some(note), "{line:?}");
    }

    let entries = studio.production_spending(id).await.unwrap();
    let count = |capability| {
        entries
            .iter()
            .filter(|entry| entry.charge.capability == capability)
            .count()
    };
    assert_eq!(count(Capability::Speech), spoken.len());
    // Story, its check, the fit, and the Publish Kit.
    assert_eq!(count(Capability::Writing), 4);

    let production = studio.production(id).await.unwrap().unwrap();
    let probe = Compositor::default()
        .probe(&production.final_video.unwrap())
        .await
        .unwrap();
    let target = Duration::from_secs(15).as_secs_f64();
    assert!((probe.duration.as_secs_f64() - target).abs() <= target * 0.1);
}

#[tokio::test]
async fn a_story_voiced_too_short_is_extended() {
    let scripted = Scripted::new();
    // 17% faster than the Word Budget assumes: about 12.5 s for 15 s.
    scripted.speech.set_ms_per_word(330);
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = produce(studio, niche).await;

    let voicing = voicing(studio, id).await;
    assert_eq!(voicing.fits, 1);
    assert_within_tolerance(voicing.duration_ms.unwrap(), 15_000);
    assert!(scripted.speech.spoken().len() > voicing.lines as usize);
}

#[tokio::test]
async fn voicing_progress_shows_how_many_lines_are_voiced_so_far() {
    let scripted = Scripted::new();
    scripted.speech.script().pass_next(1);
    scripted
        .speech
        .script()
        .fail_next(1, ProviderError::retryable("503 from ElevenLabs"));
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();

    // Through the Story Gate; the second Line's voice then fails once.
    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.step, Step::Voices);
    let voices = &production.steps[3];
    assert_eq!(voices.step, Step::Voices);
    assert_eq!(voices.state, StepState::Running);
    let partly = voicing(studio, id).await;
    let lines = partly.lines;
    assert!(lines >= 2, "{partly:?}");
    assert_eq!(partly.voiced_lines, 1);
    let progress = format!("Line 1 dari {lines}");
    assert_eq!(voices.detail.as_deref(), Some(progress.as_str()));
    assert_eq!(partly.duration_ms, None, "not every Line is voiced yet");

    harness.clock.advance(time::Duration::minutes(1));
    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let voicing = voicing(studio, id).await;
    assert_eq!(voicing.voiced_lines, lines);
    let total = voicing.duration_ms.expect("the final duration");
    assert_within_tolerance(total, 15_000);
    let seconds = (total + 500) / 1000;
    let detail = format!("{lines} Line · 0:{seconds:02}");
    assert_eq!(production.steps[3].detail.as_deref(), Some(detail.as_str()));
}
