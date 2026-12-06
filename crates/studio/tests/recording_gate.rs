//! Seam 1: the Recording Gate (spec #41, US 15–18, 20, 24–26). Lines
//! spoken by the Operator's own voice (`operator`) are Recorded Lines. A
//! Production with any stops at the Recording Gate right after the Story
//! Gate, whatever its Autopilot settings, and goes on ("Lanjut") only once
//! every Recorded Line has a take. The other Lines are then voiced by TTS,
//! and the duration fit is skipped. Reopening a finished Production with a
//! changed Recorded Line comes back to the gate for that Line only.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio_with, take};
use providers::Providers;
use providers::stand_in::{StandInSpeech, StandInWriter};
use studio::{
    CharacterSettings, CharacterVoice, GateMode, LineChange, NarratorVoice, NicheId, ProductionId,
    ProductionStatus, RecordingGate, RecordingGateError, ReopenChanges, StartProduction, Step,
    StepState, Studio, VoiceId,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

/// Real (not Dry Run) stand-ins the test can script and inspect.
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

async fn narrated_by_operator(studio: &Studio, niche: NicheId) {
    let mut style = studio.niche(niche).await.unwrap().unwrap().style;
    style.narrator_voice = Some(NarratorVoice {
        id: VoiceId::operator().to_string(),
        name: "Suara saya".into(),
    });
    studio.edit_niche_style(niche, style).await.unwrap();
}

async fn start(studio: &Studio, niche: NicheId) -> ProductionId {
    studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            narrator_voice: None,
            dry_run: false,
        })
        .await
        .unwrap()
}

/// Runs the Production past the Story Gate to wherever it stops next.
async fn work_past_story_gate(studio: &Studio, id: ProductionId) {
    studio.work_until_idle().await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    if production.status == ProductionStatus::Waiting && production.step == Step::Story {
        studio.approve_story(id).await.unwrap();
        studio.work_until_idle().await.unwrap();
    }
}

async fn gate(studio: &Studio, id: ProductionId) -> RecordingGate {
    studio
        .recording_gate(id)
        .await
        .unwrap()
        .expect("has a Story")
}

/// Records a take for every Recorded Line still without one.
async fn record_all(studio: &Studio, id: ProductionId) {
    for line in gate(studio, id).await.lines {
        if line.recorded && line.take.is_none() {
            studio.record_take(id, line.id, &take(1_200)).await.unwrap();
        }
    }
}

fn step_state(studio_production: &studio::Production, step: Step) -> StepState {
    studio_production
        .steps
        .iter()
        .find(|progress| progress.step == step)
        .expect("the step is listed")
        .state
}

/// A Niche narrated by the Operator, with one new Character (voiced by
/// TTS) speaking every other Line.
async fn harness_with_dialogue() -> (Harness, Scripted, NicheId) {
    let scripted = Scripted::new();
    scripted
        .writer
        .set_speakers(vec![None, Some("Pak Darto".into())]);
    let harness = studio_with(scripted.providers()).await;
    let niche = short_niche(&harness.studio).await;
    narrated_by_operator(&harness.studio, niche).await;
    (harness, scripted, niche)
}

#[tokio::test]
async fn a_production_with_recorded_lines_waits_at_the_recording_gate_after_the_story_gate() {
    let (harness, scripted, niche) = harness_with_dialogue().await;
    let studio = &harness.studio;
    let id = start(studio, niche).await;

    work_past_story_gate(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.step, Step::Recording);
    assert_eq!(step_state(&production, Step::Story), StepState::Done);
    assert_eq!(step_state(&production, Step::Recording), StepState::Waiting);
    assert!(
        scripted.speech.spoken().is_empty(),
        "no TTS before the takes"
    );
    let gate = gate(studio, id).await;
    assert!(gate.at_gate);
    let narrator: Vec<_> = gate
        .lines
        .iter()
        .filter(|l| l.character.is_none())
        .collect();
    let darto: Vec<_> = gate
        .lines
        .iter()
        .filter(|l| l.character.is_some())
        .collect();
    assert!(!narrator.is_empty() && !darto.is_empty());
    assert!(
        narrator
            .iter()
            .all(|line| line.recorded && line.take.is_none())
    );
    assert!(darto.iter().all(|line| !line.recorded));
    assert_eq!(gate.missing_takes(), narrator.len());
    // Line numbers run through the whole script; every Line has a target.
    assert_eq!(
        gate.lines
            .iter()
            .map(|line| line.number)
            .collect::<Vec<_>>(),
        (1..=u32::try_from(gate.lines.len()).unwrap()).collect::<Vec<_>>()
    );
    assert!(gate.lines.iter().all(|line| line.target_ms > 0));
    assert_eq!(gate.target_ms, 15_000);
}

#[tokio::test]
async fn a_production_without_recorded_lines_never_stops_at_the_recording_gate() {
    let scripted = Scripted::new();
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = start(studio, niche).await;

    work_past_story_gate(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.step, Step::Storyboard, "{production:?}");
    assert_eq!(step_state(&production, Step::Recording), StepState::Done);
    assert!(!scripted.speech.spoken().is_empty());
    assert!(
        !gate(studio, id)
            .await
            .lines
            .iter()
            .any(|line| line.recorded)
    );
}

#[tokio::test]
async fn autopilot_never_passes_the_recording_gate() {
    let (harness, _scripted, niche) = harness_with_dialogue().await;
    let studio = &harness.studio;
    let mut settings = studio.niche(niche).await.unwrap().unwrap().review_gates;
    settings.idea = GateMode::Autopilot;
    settings.story = GateMode::Autopilot;
    settings.storyboard = GateMode::Autopilot;
    studio.edit_review_gates(niche, settings).await.unwrap();
    let id = start(studio, niche).await;

    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.step, Step::Recording);
}

#[tokio::test]
async fn lanjut_stays_blocked_until_every_recorded_line_has_a_take() {
    let (harness, _scripted, niche) = harness_with_dialogue().await;
    let studio = &harness.studio;
    let id = start(studio, niche).await;
    work_past_story_gate(studio, id).await;
    let recorded: Vec<_> = gate(studio, id)
        .await
        .lines
        .into_iter()
        .filter(|line| line.recorded)
        .collect();
    assert!(
        recorded.len() >= 2,
        "the stand-in writes several Narrator Lines"
    );

    assert!(matches!(
        studio.finish_recording(id).await,
        Err(RecordingGateError::TakesMissing { missing }) if missing == recorded.len()
    ));
    for line in &recorded[..recorded.len() - 1] {
        studio.record_take(id, line.id, &take(900)).await.unwrap();
    }
    assert!(matches!(
        studio.finish_recording(id).await,
        Err(RecordingGateError::TakesMissing { missing: 1 })
    ));
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.step, Step::Recording, "still waiting");

    let last = recorded.last().unwrap();
    studio.record_take(id, last.id, &take(900)).await.unwrap();
    studio.finish_recording(id).await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.step, Step::Voices);
    assert_eq!(step_state(&production, Step::Recording), StepState::Done);
    assert!(matches!(
        studio.finish_recording(id).await,
        Err(RecordingGateError::NotAtGate)
    ));
}

#[tokio::test]
async fn a_take_is_the_lines_voice_with_its_duration_and_words_and_the_last_take_wins() {
    let (harness, _scripted, niche) = harness_with_dialogue().await;
    let studio = &harness.studio;
    let id = start(studio, niche).await;
    work_past_story_gate(studio, id).await;
    let line = gate(studio, id)
        .await
        .lines
        .into_iter()
        .find(|line| line.recorded)
        .unwrap();

    let first = studio.record_take(id, line.id, &take(2_000)).await.unwrap();
    let second = studio.record_take(id, line.id, &take(3_000)).await.unwrap();

    assert!(first.duration_ms.abs_diff(2_000) < 50, "{first:?}");
    assert!(second.duration_ms.abs_diff(3_000) < 50, "{second:?}");
    assert_eq!(second.takes, 2);
    let gate = gate(studio, id).await;
    let recorded = gate.lines.iter().find(|l| l.id == line.id).unwrap();
    assert_eq!(recorded.take.as_ref(), Some(&second));
    let file = studio.production_asset(id, &second.key).await.unwrap();
    assert!(
        file.is_some(),
        "the take is served as the Line's Working File"
    );
    // The take's words are spread over it until alignment comes.
    let words = &second.words;
    assert_eq!(words.len(), line.text.split_whitespace().count());
    assert_eq!(words.first().unwrap().start_ms, 0);
    assert_eq!(u64::from(words.last().unwrap().end_ms), second.duration_ms);
    assert!(
        words
            .windows(2)
            .all(|pair| pair[0].end_ms <= pair[1].start_ms)
    );
    // The total counts the take, and estimates the rest.
    assert!(gate.total_ms > 3_000);
}

#[tokio::test]
async fn a_take_that_is_not_audio_or_not_for_a_recorded_line_is_refused() {
    let (harness, _scripted, niche) = harness_with_dialogue().await;
    let studio = &harness.studio;
    let id = start(studio, niche).await;
    work_past_story_gate(studio, id).await;
    let lines = gate(studio, id).await.lines;
    let recorded = lines.iter().find(|line| line.recorded).unwrap();
    let tts = lines.iter().find(|line| !line.recorded).unwrap();

    assert!(matches!(
        studio
            .record_take(id, recorded.id, b"not audio at all")
            .await,
        Err(RecordingGateError::UnsupportedAudio)
    ));
    assert!(matches!(
        studio
            .record_take(id, recorded.id, &vec![0; studio::MAX_TAKE_BYTES + 1])
            .await,
        Err(RecordingGateError::TooLarge)
    ));
    assert!(matches!(
        studio.record_take(id, tts.id, &take(900)).await,
        Err(RecordingGateError::NotRecorded)
    ));
    assert!(
        gate(studio, id)
            .await
            .lines
            .iter()
            .all(|line| line.take.is_none())
    );
}

#[tokio::test]
async fn after_lanjut_only_the_remaining_lines_are_voiced_by_tts_and_the_fit_is_skipped() {
    let (harness, scripted, niche) = harness_with_dialogue().await;
    // TTS this slow misses the 15 s target by far: a fit would follow.
    scripted.speech.set_ms_per_word(1_500);
    let studio = &harness.studio;
    let id = start(studio, niche).await;
    work_past_story_gate(studio, id).await;
    record_all(studio, id).await;
    let tts_lines: Vec<String> = gate(studio, id)
        .await
        .lines
        .into_iter()
        .filter(|line| !line.recorded)
        .map(|line| line.text)
        .collect();

    studio.finish_recording(id).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.step, Step::Storyboard, "{production:?}");
    let spoken: Vec<String> = scripted
        .speech
        .spoken()
        .into_iter()
        .map(|request| request.text)
        .collect();
    assert_eq!(spoken, tts_lines);
    let voicing = studio.production_voicing(id).await.unwrap().unwrap();
    assert_eq!(
        voicing.fits, 0,
        "Recorded Lines are exempt from the duration fit"
    );
    assert_eq!(voicing.voiced_lines, voicing.lines);
}

#[tokio::test]
async fn reopening_a_changed_recorded_line_returns_to_the_recording_gate_for_that_line_only() {
    let (harness, _scripted, niche) = harness_with_dialogue().await;
    let studio = &harness.studio;
    let id = start(studio, niche).await;
    work_past_story_gate(studio, id).await;
    record_all(studio, id).await;
    studio.finish_recording(id).await.unwrap();
    common::work_through_gates(studio, id).await;
    assert_eq!(
        studio.production(id).await.unwrap().unwrap().status,
        ProductionStatus::Done
    );
    let options = studio.reopen_options(id).await.unwrap().unwrap();
    let changed = options.lines.iter().find(|line| line.recorded).unwrap();
    let estimate = studio
        .estimate_reopen(
            id,
            &ReopenChanges {
                lines: vec![LineChange {
                    line: changed.id,
                    text: "Malam itu jembatan Ancol sepi sekali.".into(),
                }],
                ..ReopenChanges::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        estimate.cost,
        studio::Cost::ZERO,
        "a Recorded Line costs no TTS"
    );

    studio
        .reopen_production(
            id,
            ReopenChanges {
                lines: vec![LineChange {
                    line: changed.id,
                    text: "Malam itu jembatan Ancol sepi sekali.".into(),
                }],
                ..ReopenChanges::default()
            },
        )
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.step, Step::Recording);
    let gate = gate(studio, id).await;
    let missing: Vec<_> = gate
        .lines
        .iter()
        .filter(|line| line.recorded && line.take.is_none())
        .map(|line| line.id)
        .collect();
    assert_eq!(missing, vec![changed.id]);

    studio
        .record_take(id, changed.id, &take(1_000))
        .await
        .unwrap();
    studio.finish_recording(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    assert_eq!(
        studio.production(id).await.unwrap().unwrap().status,
        ProductionStatus::Done
    );
}

#[tokio::test]
async fn the_operators_voice_can_be_chosen_everywhere_but_is_never_given_to_a_new_character() {
    let (harness, _scripted, niche) = harness_with_dialogue().await;
    let studio = &harness.studio;
    let operator = VoiceId::operator().to_string();
    assert_eq!(
        studio
            .niche(niche)
            .await
            .unwrap()
            .unwrap()
            .style
            .narrator_voice
            .map(|voice| voice.id),
        Some(operator.clone())
    );
    let character = studio
        .create_recurring_character(
            niche,
            CharacterSettings {
                name: "Mbah Sarmi".into(),
                look: "Nenek berkebaya hijau".into(),
                role: "Penjaga warung".into(),
                voice: Some(CharacterVoice {
                    id: operator.clone(),
                    name: "Suara saya".into(),
                }),
            },
        )
        .await
        .unwrap();
    let saved = studio
        .recurring_character(character)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved.voice.map(|voice| voice.id), Some(operator.clone()));
    let id = studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            narrator_voice: Some(NarratorVoice {
                id: operator.clone(),
                name: "Suara saya".into(),
            }),
            dry_run: false,
        })
        .await
        .unwrap();
    assert_eq!(
        studio
            .production(id)
            .await
            .unwrap()
            .unwrap()
            .narrator_voice
            .map(|voice| voice.id),
        Some(operator.clone())
    );

    studio.work_until_idle().await.unwrap();

    let review = studio.story_review(id).await.unwrap().unwrap();
    let darto = review
        .cast
        .iter()
        .find(|member| member.name.as_deref() == Some("Pak Darto"))
        .expect("the new Character is cast");
    let voice = darto.voice.as_ref().expect("given a voice");
    assert_ne!(voice.id, operator, "never auto-assigned");
}

#[tokio::test]
async fn the_migration_gives_productions_made_before_it_a_recording_step() {
    let (_db, pool) = db::testing::TestDb::migrated_before("recording gate").await;
    let studio = Studio::new(pool.clone());
    let niche = short_niche(&studio).await;
    let mut ids = Vec::new();
    for _ in 0..2 {
        let id = studio
            .start_production(StartProduction {
                niche,
                idea: IDEA.into(),
                format: None,
                video_budget: None,
                narrator_voice: None,
                dry_run: true,
            })
            .await
            .unwrap();
        ids.push(id.get());
    }
    let (past_story, at_story) = (ids[0], ids[1]);
    // Rows as the earlier pipeline stored them: no `recording` step.
    sqlx::query("DELETE FROM production_steps WHERE step = 'recording'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE production_steps SET state = 'done', finished_at = now() \
         WHERE production_id = $1 AND step IN ('idea', 'story')",
    )
    .bind(past_story)
    .execute(&pool)
    .await
    .unwrap();

    db::migrate(&pool).await.unwrap();

    let state = |id: i64| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, String>(
                "SELECT state FROM production_steps WHERE production_id = $1 AND step = 'recording'",
            )
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    assert_eq!(state(past_story).await, "done");
    assert_eq!(state(at_story).await, "pending");
}
