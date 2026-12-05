//! Seam 1: Sound Effects per Scene (spec #1, US 19, 79). The writer marks
//! the moments a Story calls for a Sound Effect; the music step generates
//! each one (charged to the ledger) and assembly places it at its moment
//! in the mix. A Niche can turn Sound Effects off.

mod common;

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use common::{short_niche, studio_with, work_through_gates};
use providers::sound_effects::SoundEffectRequest;
use providers::stand_in::{StandInSoundEffects, StandInWriter};
use providers::{Capability, Cost, ProviderError, Providers};
use studio::{NicheId, ProductionId, ProductionStatus, StartProduction, Studio};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

fn manual(niche: NicheId) -> StartProduction {
    StartProduction {
        niche,
        idea: IDEA.into(),
        format: None,
        video_budget: None,
        dry_run: false,
        narrator_voice: None,
    }
}

/// Stand-in providers whose writer and Sound Effects are these.
fn providers(writer: &StandInWriter, effects: &StandInSoundEffects) -> Providers {
    Providers {
        writer: Arc::new(writer.clone()),
        sound_effects: Arc::new(effects.clone()),
        ..Providers::stand_ins()
    }
}

async fn produce(studio: &Studio, niche: NicheId) -> ProductionId {
    let id = studio.start_production(manual(niche)).await.unwrap();
    work_through_gates(studio, id).await;
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    id
}

fn sound_effect_charges(entries: &[studio::SpendingEntry]) -> Vec<Cost> {
    entries
        .iter()
        .filter(|entry| entry.charge.capability == Capability::SoundEffects)
        .map(|entry| entry.charge.cost)
        .collect()
}

/// The mean level (dB) of `file`'s audio around `frequency`, over the
/// half second from `from`.
fn band_level(file: &Path, from: Duration, frequency: f32) -> f64 {
    let output = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-ss"])
        .arg(format!("{:.3}", from.as_secs_f64()))
        .args(["-t", "0.5", "-i"])
        .arg(file)
        .args(["-af"])
        .arg(format!(
            "bandpass=f={frequency}:width_type=q:w=8,volumedetect"
        ))
        .args(["-f", "null", "-"])
        .output()
        .expect("ffmpeg runs");
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .find_map(|line| line.split("mean_volume:").nth(1))
        .and_then(|value| value.trim().trim_end_matches("dB").trim().parse().ok())
        .expect("volumedetect reports a mean volume")
}

#[tokio::test]
async fn sound_effects_are_on_for_a_new_niche_and_can_be_turned_off_per_niche() {
    let harness = studio_with(Providers::stand_ins()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let other = short_niche(studio).await;
    assert!(studio.niche(niche).await.unwrap().unwrap().sound_effects);

    studio.set_sound_effects(niche, false).await.unwrap();

    assert!(!studio.niche(niche).await.unwrap().unwrap().sound_effects);
    assert!(studio.niche(other).await.unwrap().unwrap().sound_effects);
    assert!(matches!(
        studio.set_sound_effects(NicheId::from(-1), true).await,
        Err(studio::SaveNicheError::NotFound)
    ));
}

#[tokio::test]
async fn each_sound_effect_the_story_calls_for_is_generated_and_charged() {
    let writer = StandInWriter::new();
    let effects = StandInSoundEffects::new();
    effects.script().charge(Cost::from_cents(2));
    let harness = studio_with(providers(&writer, &effects)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = produce(studio, niche).await;

    // The writer was asked to mark Sound Effects; the stand-in marks one
    // in every other Scene of the four.
    assert!(writer.story_briefs()[0].sound_effects);
    assert_eq!(
        effects.requests(),
        vec![
            SoundEffectRequest {
                description: "Langkah kaki di lorong".into(),
                duration_ms: 1_500,
            },
            SoundEffectRequest {
                description: "Pintu besi berderit".into(),
                duration_ms: 1_500,
            },
        ]
    );
    let spending = studio.production_spending(id).await.unwrap();
    assert_eq!(
        sound_effect_charges(&spending),
        vec![Cost::from_cents(2), Cost::from_cents(2)]
    );
}

#[tokio::test]
async fn a_sound_effect_is_heard_in_the_final_video_at_its_moment() {
    let writer = StandInWriter::new();
    let effects = StandInSoundEffects::new();
    let harness = studio_with(providers(&writer, &effects)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = produce(studio, niche).await;

    // The first lands on the second word of the first Line ("itu").
    let voicing = studio.production_voicing(id).await.unwrap().unwrap();
    let first_line = &voicing.scenes[0].lines[0];
    assert_eq!(first_line.words[1].word, "itu");
    let moment = Duration::from_millis(u64::from(
        first_line.start_ms.unwrap() + first_line.words[1].start_ms,
    ));
    let placed = studio.production_sound_effects(id).await.unwrap();
    assert_eq!(placed.len(), 2);
    assert_eq!(placed[0].scene, 1);
    assert_eq!(placed[0].description, "Langkah kaki di lorong");
    assert_eq!(placed[0].at, Some(moment));
    // The other plays as the third Scene's first Line starts.
    let third_scene_start: u32 = voicing.scenes[..2]
        .iter()
        .map(|scene| scene.duration_ms.unwrap())
        .sum::<u32>()
        + voicing.scenes[2].lines[0].start_ms.unwrap();
    assert_eq!(placed[1].scene, 3);
    assert_eq!(
        placed[1].at,
        Some(Duration::from_millis(u64::from(third_scene_start)))
    );

    let video = studio.final_video(id).await.unwrap().expect("done");
    let file = studio
        .production_asset(id, &video.video.key)
        .await
        .unwrap()
        .expect("recorded");
    let pitch = StandInSoundEffects::FREQUENCY;
    let during = band_level(&file, moment + Duration::from_millis(100), pitch);
    // The second Scene has no Sound Effect.
    let quiet = Duration::from_millis(u64::from(voicing.scenes[0].duration_ms.unwrap()) + 1_000);
    let without = band_level(&file, quiet, pitch);
    assert!(
        during - without >= 15.0,
        "the Sound Effect is not heard at its moment: {during:.1} dB then, {without:.1} dB \
         without one"
    );
}

#[tokio::test]
async fn the_latest_storys_sound_effects_are_the_niches_examples() {
    let writer = StandInWriter::new();
    let effects = StandInSoundEffects::new();
    let harness = studio_with(providers(&writer, &effects)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    assert!(studio.latest_sound_effects(niche).await.unwrap().is_empty());

    let id = produce(studio, niche).await;

    let examples = studio.latest_sound_effects(niche).await.unwrap();
    assert_eq!(examples, studio.production_sound_effects(id).await.unwrap());
    let described: Vec<(u32, &str)> = examples
        .iter()
        .map(|effect| (effect.scene, effect.description.as_str()))
        .collect();
    assert_eq!(
        described,
        vec![(1, "Langkah kaki di lorong"), (3, "Pintu besi berderit")]
    );
}

#[tokio::test]
async fn with_sound_effects_off_none_are_marked_or_generated() {
    let writer = StandInWriter::new();
    let effects = StandInSoundEffects::new();
    effects.script().charge(Cost::from_cents(2));
    let harness = studio_with(providers(&writer, &effects)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio.set_sound_effects(niche, false).await.unwrap();

    let id = produce(studio, niche).await;

    assert!(!writer.story_briefs()[0].sound_effects);
    assert!(effects.requests().is_empty());
    let spending = studio.production_spending(id).await.unwrap();
    assert!(sound_effect_charges(&spending).is_empty());
}

#[tokio::test]
async fn a_sound_effect_elevenlabs_refuses_is_left_out_and_the_production_goes_on() {
    let writer = StandInWriter::new();
    let effects = StandInSoundEffects::new();
    effects.script().charge(Cost::from_cents(2));
    effects
        .script()
        .fail_next(1, ProviderError::fatal("prompt refused"));
    let harness = studio_with(providers(&writer, &effects)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = produce(studio, niche).await;

    assert_eq!(effects.requests().len(), 2, "never asked again");
    let spending = studio.production_spending(id).await.unwrap();
    assert_eq!(sound_effect_charges(&spending), vec![Cost::from_cents(2)]);
    let placed = studio.production_sound_effects(id).await.unwrap();
    assert_eq!(placed[0].audio, None);
    assert!(placed[1].audio.is_some());
    let activity = studio.production_activity(id).await.unwrap();
    assert!(
        activity
            .iter()
            .any(|entry| entry.message.contains("Langkah kaki di lorong")
                && entry.message.contains("prompt refused")),
        "{activity:?}"
    );
}

#[tokio::test]
async fn a_sound_effect_that_fails_for_now_is_retried_without_paying_twice() {
    let writer = StandInWriter::new();
    let effects = StandInSoundEffects::new();
    effects.script().charge(Cost::from_cents(2));
    // The second Sound Effect fails once, after the first was made.
    effects.script().pass_next(1);
    effects
        .script()
        .fail_next(1, ProviderError::retryable("busy"));
    let harness = studio_with(providers(&writer, &effects)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio.start_production(manual(niche)).await.unwrap();

    for _ in 0..4 {
        work_through_gates(studio, id).await;
        harness.clock.advance(time::Duration::minutes(15));
    }

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    assert_eq!(effects.requests().len(), 3);
    let spending = studio.production_spending(id).await.unwrap();
    assert_eq!(
        sound_effect_charges(&spending),
        vec![Cost::from_cents(2), Cost::from_cents(2)]
    );
}
