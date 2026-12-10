//! Seam 1: the Scene Briefs of a coded Production and the Storyboard Gate
//! that reviews them (spec #75, ticket #80, US 14–19). Claude writes a
//! Brief per Scene in one call; the Operator edits a Brief's words without a
//! Claude call, asks for all of them to be written again, or approves; and
//! the Coded Scene is written from the Brief as it stands at approval.

mod common;

use std::sync::Arc;

use common::{
    Harness, short_niche, studio, studio_with, work_through_gates, work_to_storyboard_gate,
};
use providers::stand_in::StandInWriter;
use providers::{Capability, ProviderError, Providers};
use studio::{
    GateMode, NicheId, NicheStyle, ProductionId, ProductionStatus, ReviewGateSettings, SceneId,
    StartProduction, Step, StoryboardGateError, Studio, VisualSource,
};

const IDEA: &str = "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.";

async fn coded_niche(studio: &Studio) -> NicheId {
    let niche = short_niche(studio).await;
    studio
        .edit_niche_style(
            niche,
            NicheStyle {
                visual_source: VisualSource::Coded,
                ..NicheStyle::default()
            },
        )
        .await
        .expect("style saved");
    niche
}

fn start(niche: NicheId, dry_run: bool) -> StartProduction {
    StartProduction {
        niche,
        idea: IDEA.into(),
        format: None,
        video_budget: None,
        dry_run,
        narrator_voice: None,
    }
}

/// Studio on a Claude stand-in the test can ask about its calls.
async fn with_writer() -> (Harness, StandInWriter) {
    let writer = StandInWriter::new();
    let harness = studio_with(Providers {
        writer: Arc::new(writer.clone()),
        ..Providers::stand_ins()
    })
    .await;
    (harness, writer)
}

/// A coded Production at its Storyboard Gate.
async fn at_gate(harness: &Harness, dry_run: bool) -> ProductionId {
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    let id = studio
        .start_production(start(niche, dry_run))
        .await
        .unwrap();
    work_to_storyboard_gate(studio, id).await;
    let storyboard = studio.storyboard(id).await.unwrap().expect("a Storyboard");
    assert!(storyboard.at_gate, "{storyboard:?}");
    id
}

async fn scene_ids(studio: &Studio, id: ProductionId) -> Vec<SceneId> {
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    storyboard.scenes.iter().map(|scene| scene.id).collect()
}

#[tokio::test]
async fn the_storyboard_gate_of_a_coded_production_shows_a_brief_per_scene() {
    let harness = studio().await;
    let studio = &harness.studio;

    let id = at_gate(&harness, true).await;

    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert!(storyboard.coded);
    assert_eq!(storyboard.look_name.as_deref(), Some("Malam Tosca"));
    assert!(!storyboard.briefs_rewriting);
    assert!(storyboard.scenes.len() >= 2);
    for scene in &storyboard.scenes {
        let brief = scene.brief.as_ref().expect("a Scene Brief");
        assert!(!brief.idea.is_empty());
        assert_eq!(scene.still, None, "no still in a coded Production");
        assert!(!scene.title.is_empty());
        assert!(!scene.lines.is_empty(), "the Scene's Lines are shown");
    }
    // A generated Niche's Storyboard is not coded.
    let generated = short_niche(studio).await;
    let other = studio
        .start_production(start(generated, true))
        .await
        .unwrap();
    work_to_storyboard_gate(studio, other).await;
    let other = studio.storyboard(other).await.unwrap().unwrap();
    assert!(!other.coded);
    assert_eq!(other.look_name, None);
}

#[tokio::test]
async fn claude_writes_every_brief_in_one_call_from_the_story_the_look_and_the_kit() {
    let (harness, writer) = with_writer().await;
    let studio = &harness.studio;

    let id = at_gate(&harness, false).await;

    assert_eq!(
        writer
            .tasks()
            .iter()
            .filter(|task| **task == "write_scene_briefs")
            .count(),
        1,
        "one call for the whole Production"
    );
    let asked = writer.scene_briefs_briefs().remove(0);
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert_eq!(asked.scenes.len(), storyboard.scenes.len());
    for (asked, scene) in asked.scenes.iter().zip(&storyboard.scenes) {
        assert_eq!(
            u128::from(asked.duration_ms),
            scene.duration.as_millis(),
            "the Scene's voiced length"
        );
        assert_eq!(asked.visual_description, scene.visual_description);
    }
    assert!(asked.look.contains("#"), "the Coded Look: {}", asked.look);
    assert!(
        asked.cameras.contains(&"push".to_owned()),
        "{:?}",
        asked.cameras
    );
    assert!(asked.parts.iter().any(|part| part.name == "figure"));
    assert_eq!((asked.max_words, asked.max_blocks), (6, 6));
    for scene in &storyboard.scenes {
        let brief = scene.brief.as_ref().expect("a Scene Brief");
        assert!(!brief.blocks.is_empty());
    }
    // Paid as writing, in the ledger, with the cost the writer reported.
    let entries = studio.production_spending(id).await.unwrap();
    let briefs: Vec<_> = entries
        .iter()
        .filter(|entry| entry.charge.note.contains("Scene Brief"))
        .collect();
    assert_eq!(briefs.len(), 1, "{entries:?}");
    assert_eq!(briefs[0].charge.capability, Capability::Writing);
    assert_eq!(briefs[0].charge.step, "storyboard");
}

#[tokio::test]
async fn editing_a_brief_needs_no_claude_call_and_keeps_its_camera_and_parts() {
    let (harness, writer) = with_writer().await;
    let studio = &harness.studio;
    let id = at_gate(&harness, false).await;
    let scenes = scene_ids(studio, id).await;
    let before = studio.storyboard(id).await.unwrap().unwrap().scenes[1]
        .brief
        .clone()
        .unwrap();

    studio
        .edit_scene_brief(
            id,
            scenes[1],
            "  Kristal biru berputar pelan di atas jembatan.  ".into(),
            vec![
                "JALAN 10 MENIT".into(),
                " ".into(),
                "  tiga   langkah kecil ".into(),
            ],
        )
        .await
        .expect("edited");

    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    let brief = storyboard.scenes[1].brief.clone().unwrap();
    assert_eq!(brief.idea, "Kristal biru berputar pelan di atas jembatan.");
    assert_eq!(brief.blocks, ["JALAN 10 MENIT", "tiga langkah kecil"]);
    assert_eq!(brief.camera, before.camera);
    assert_eq!(brief.parts, before.parts);
    assert_eq!(brief.character, before.character);
    assert_ne!(storyboard.scenes[0].brief, storyboard.scenes[1].brief);
    assert_eq!(
        writer
            .tasks()
            .iter()
            .filter(|task| **task == "write_scene_briefs")
            .count(),
        1,
        "the edit made no Claude call"
    );
}

#[tokio::test]
async fn a_brief_that_breaks_the_kits_limits_is_refused_and_nothing_changes() {
    let harness = studio().await;
    let studio = &harness.studio;
    let id = at_gate(&harness, true).await;
    let scene = scene_ids(studio, id).await[0];
    let before = studio.storyboard(id).await.unwrap().unwrap().scenes[0]
        .brief
        .clone();
    let words = |count: usize| vec!["kata"; count].join(" ");

    let cases = [
        ("no idea", " ".to_owned(), vec!["SATU".to_owned()]),
        ("no words", "Ide".to_owned(), vec![" ".to_owned()]),
        ("a block of 7 words", "Ide".into(), vec![words(7)]),
        (
            "7 blocks",
            "Ide".into(),
            (0..7).map(|n| format!("blok {n}")).collect(),
        ),
    ];
    for (what, idea, blocks) in cases {
        let error = studio
            .edit_scene_brief(id, scene, idea, blocks)
            .await
            .expect_err(what);
        assert!(
            matches!(error, StoryboardGateError::BriefInvalid(_)),
            "{what}: {error:?}"
        );
    }
    let after = studio.storyboard(id).await.unwrap().unwrap().scenes[0]
        .brief
        .clone();
    assert_eq!(before, after);
    // Six words in a block and six blocks are fine.
    studio
        .edit_scene_brief(id, scene, "Ide".into(), vec![words(6); 6])
        .await
        .expect("at the limit");
}

#[tokio::test]
async fn a_brief_is_edited_only_at_the_gate_of_a_coded_production() {
    let harness = studio().await;
    let studio = &harness.studio;
    let id = at_gate(&harness, true).await;
    let scene = scene_ids(studio, id).await[0];
    let generated = short_niche(studio).await;
    let other = studio
        .start_production(start(generated, true))
        .await
        .unwrap();
    work_to_storyboard_gate(studio, other).await;
    let other_scene = scene_ids(studio, other).await[0];

    let not_coded = studio
        .edit_scene_brief(other, other_scene, "Ide".into(), vec!["SATU".into()])
        .await
        .unwrap_err();
    let not_coded_rewrite = studio.rewrite_scene_briefs(other).await.unwrap_err();
    let elsewhere = studio
        .edit_scene_brief(id, other_scene, "Ide".into(), vec!["SATU".into()])
        .await
        .unwrap_err();
    studio.approve_storyboard(id).await.unwrap();
    let late = studio
        .edit_scene_brief(id, scene, "Ide".into(), vec!["SATU".into()])
        .await
        .unwrap_err();
    let late_rewrite = studio.rewrite_scene_briefs(id).await.unwrap_err();

    assert!(
        matches!(not_coded, StoryboardGateError::NotCoded),
        "{not_coded:?}"
    );
    assert!(matches!(not_coded_rewrite, StoryboardGateError::NotCoded));
    assert!(
        matches!(elsewhere, StoryboardGateError::SceneNotFound),
        "{elsewhere:?}"
    );
    assert!(matches!(late, StoryboardGateError::NotAtGate), "{late:?}");
    assert!(matches!(late_rewrite, StoryboardGateError::NotAtGate));
}

#[tokio::test]
async fn rewriting_all_the_briefs_replaces_every_brief_even_an_edited_one() {
    let (harness, writer) = with_writer().await;
    let studio = &harness.studio;
    let id = at_gate(&harness, false).await;
    let scenes = scene_ids(studio, id).await;
    studio
        .edit_scene_brief(
            id,
            scenes[0],
            "Ide saya sendiri".into(),
            vec!["KATA SAYA".into()],
        )
        .await
        .unwrap();
    let before = studio.storyboard(id).await.unwrap().unwrap();

    studio.rewrite_scene_briefs(id).await.expect("asked");

    // While Claude writes, the gate shows it, and neither editing nor
    // approving is possible.
    let busy = studio.storyboard(id).await.unwrap().unwrap();
    assert!(busy.briefs_rewriting);
    assert!(matches!(
        studio.approve_storyboard(id).await,
        Err(StoryboardGateError::Regenerating)
    ));
    assert!(matches!(
        studio
            .edit_scene_brief(id, scenes[1], "Ide".into(), vec!["SATU".into()])
            .await,
        Err(StoryboardGateError::Regenerating)
    ));
    assert!(matches!(
        studio.rewrite_scene_briefs(id).await,
        Err(StoryboardGateError::Regenerating)
    ));
    studio.work_until_idle().await.unwrap();

    let after = studio.storyboard(id).await.unwrap().unwrap();
    assert!(!after.briefs_rewriting);
    assert!(after.at_gate);
    assert_eq!(after.scenes.len(), before.scenes.len());
    for (scene, old) in after.scenes.iter().zip(&before.scenes) {
        let brief = scene.brief.as_ref().unwrap();
        assert!(brief.idea.ends_with("versi 2"), "{brief:?}");
        assert_ne!(Some(brief), old.brief.as_ref());
    }
    assert_ne!(
        after.scenes[0].brief.as_ref().unwrap().idea,
        "Ide saya sendiri"
    );
    assert_eq!(
        writer
            .tasks()
            .iter()
            .filter(|task| **task == "write_scene_briefs")
            .count(),
        2
    );
    // The Operator can approve again, and the rewrite was a second paid call.
    studio.approve_storyboard(id).await.expect("approved");
    let entries = studio.production_spending(id).await.unwrap();
    assert_eq!(
        entries
            .iter()
            .filter(|entry| entry.charge.note.contains("Scene Brief"))
            .count(),
        2
    );
}

#[tokio::test]
async fn a_failed_rewrite_keeps_the_briefs_and_says_why() {
    let (harness, writer) = with_writer().await;
    let studio = &harness.studio;
    let id = at_gate(&harness, false).await;
    let before = studio.storyboard(id).await.unwrap().unwrap();
    writer
        .script()
        .fail_next(1, ProviderError::fatal("Claude menolak menulis ini"));

    studio.rewrite_scene_briefs(id).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let after = studio.storyboard(id).await.unwrap().unwrap();
    assert!(!after.briefs_rewriting);
    assert!(
        after
            .briefs_error
            .as_deref()
            .is_some_and(|error| error.contains("menolak")),
        "{:?}",
        after.briefs_error
    );
    let briefs = |storyboard: &studio::Storyboard| {
        storyboard
            .scenes
            .iter()
            .map(|scene| scene.brief.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        briefs(&after),
        briefs(&before),
        "the Briefs are as they were"
    );
    // The Operator can ask again, which clears the message.
    studio.rewrite_scene_briefs(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    let again = studio.storyboard(id).await.unwrap().unwrap();
    assert_eq!(again.briefs_error, None);
    // The failed call counts as the stand-in's second request.
    assert!(
        again.scenes[0]
            .brief
            .as_ref()
            .unwrap()
            .idea
            .ends_with("versi 3")
    );
}

#[tokio::test]
async fn a_dry_run_rewrites_its_briefs_without_claude() {
    let harness = studio().await;
    let studio = &harness.studio;
    let id = at_gate(&harness, true).await;
    let scenes = scene_ids(studio, id).await;
    let original = studio.storyboard(id).await.unwrap().unwrap().scenes[0]
        .brief
        .clone();
    studio
        .edit_scene_brief(
            id,
            scenes[0],
            "Ide saya sendiri".into(),
            vec!["KATA SAYA".into()],
        )
        .await
        .unwrap();

    studio.rewrite_scene_briefs(id).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let after = studio.storyboard(id).await.unwrap().unwrap();
    assert_eq!(
        after.scenes[0].brief, original,
        "the stand-in's Brief is back"
    );
    let entries = studio.production_spending(id).await.unwrap();
    assert!(
        entries
            .iter()
            .all(|entry| !entry.charge.note.contains("Scene Brief")),
        "{entries:?}"
    );
}

#[tokio::test]
async fn the_coded_scene_is_written_from_the_edited_brief() {
    let harness = studio().await;
    let studio = &harness.studio;
    let id = at_gate(&harness, true).await;
    let scenes = scene_ids(studio, id).await;
    studio
        .edit_scene_brief(
            id,
            scenes[0],
            "Kristal biru".into(),
            vec!["KRISTAL KECIL SAYA".into(), "HASIL BESAR".into()],
        )
        .await
        .unwrap();

    studio.approve_storyboard(id).await.unwrap();
    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let html = std::fs::read_to_string(
        harness
            .assets
            .path()
            .join("productions")
            .join(id.get().to_string())
            .join(format!("coded/scene-{}.html", scenes[0].get())),
    )
    .expect("the Coded Scene");
    assert!(html.contains("KRISTAL KECIL SAYA"), "{html}");
    assert!(html.contains("HASIL BESAR"));
    let second = std::fs::read_to_string(
        harness
            .assets
            .path()
            .join("productions")
            .join(id.get().to_string())
            .join(format!("coded/scene-{}.html", scenes[1].get())),
    )
    .unwrap();
    assert!(
        !second.contains("KRISTAL KECIL SAYA"),
        "only Scene 1 changed"
    );
}

#[tokio::test]
async fn autopilot_passes_the_storyboard_gate_of_a_coded_niche_with_its_briefs() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    studio
        .edit_review_gates(
            niche,
            ReviewGateSettings {
                idea: GateMode::Autopilot,
                story: GateMode::Autopilot,
                storyboard: GateMode::Autopilot,
                coded_scenes: GateMode::Autopilot,
                ..ReviewGateSettings::default()
            },
        )
        .await
        .unwrap();

    let id = studio.start_production(start(niche, true)).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert!(storyboard.scenes.iter().all(|scene| scene.brief.is_some()));
    assert!(!storyboard.at_gate);
    let log = studio.production_activity(id).await.unwrap();
    assert!(
        log.iter()
            .any(|entry| entry.step == Step::Storyboard && entry.message.contains("Autopilot")),
        "{log:?}"
    );
}
