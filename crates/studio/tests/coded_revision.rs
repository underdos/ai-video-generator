//! Seam 1: the Operator fixes one Coded Scene at the Coded Scenes gate, or in
//! a finished Production, without touching the others (spec #75, ticket #87,
//! US 31-34, 47). Stand-in Claude and Quality Check, real Postgres and real
//! headless Chromium (`CHROME_BIN`, see ENV.md).
//!
//! - A revision (an instruction), a regeneration (from the Brief) and "make a
//!   Title Card" change only that Scene, run as jobs while the gate keeps
//!   waiting, and are not counted against the Scenes x 6 limit.
//! - A revised Scene goes through lint and the Quality Check again, with the
//!   fix loop; one that still fails becomes a flagged Title Card.
//! - Reopening a finished coded Production and revising one Scene renders
//!   only that Scene again and assembles a new Final Video.

mod common;

use std::path::PathBuf;
use std::sync::Arc;

use common::{Harness, short_niche, studio_with, work_through_gates};
use providers::stand_in::{StandInQuality, StandInWriter};
use providers::writer::SceneFeedback;
use providers::{Capability, Providers};
use studio::{
    CodedRevisionKind, CodedRevisionOutcome, CodedSceneChangeError, CodedSceneState,
    CodedScenesGateError, NicheId, NicheStyle, ProductionId, ProductionStatus, ReopenChanges,
    SceneChange, SceneId, StartProduction, Step, Studio, VisualSource,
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

async fn scripted() -> (Harness, StandInWriter, StandInQuality) {
    let writer = StandInWriter::new();
    let quality = StandInQuality::new();
    let harness = studio_with(Providers {
        writer: Arc::new(writer.clone()),
        quality: Arc::new(quality.clone()),
        ..Providers::stand_ins()
    })
    .await;
    (harness, writer, quality)
}

/// Runs a coded Production until it waits at the Coded Scenes gate.
async fn work_to_the_gate(studio: &Studio, id: ProductionId) {
    loop {
        let production = studio.production(id).await.unwrap().expect("exists");
        match (production.status, production.step) {
            (ProductionStatus::Waiting, Step::Visuals) => return,
            (ProductionStatus::Waiting, Step::Story) => {
                studio.approve_story(id).await.expect("approved");
            }
            (ProductionStatus::Waiting, Step::Storyboard) => {
                studio.approve_storyboard(id).await.expect("approved");
            }
            (ProductionStatus::Failed, _) => panic!("the Production failed: {production:?}"),
            _ => {
                assert!(
                    studio.work_once().await.expect("work runs"),
                    "nothing to run, but the gate is not reached: {production:?}"
                );
            }
        }
    }
}

fn coded_file(harness: &Harness, id: ProductionId, name: &str) -> PathBuf {
    harness
        .assets
        .path()
        .join("productions")
        .join(id.get().to_string())
        .join("coded")
        .join(name)
}

fn scene_html(harness: &Harness, id: ProductionId, scene: SceneId) -> String {
    let path = coded_file(harness, id, &format!("scene-{}.html", scene.get()));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn good_html(mark: &str) -> String {
    format!(
        "<!doctype html><html><body><p>{mark}</p><script>window.DURATION = 3;\
         window.seek = (t) => {{ document.body.style.opacity = String(1 - t / 10); }};\
         </script></body></html>"
    )
}

fn tasks(writer: &StandInWriter, wanted: &str) -> usize {
    writer
        .tasks()
        .iter()
        .filter(|task| **task == wanted)
        .count()
}

#[tokio::test]
async fn a_revision_changes_only_that_scene_and_is_not_counted_against_the_limit() {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    let id = studio.start_production(start(niche, false)).await.unwrap();
    work_to_the_gate(studio, id).await;

    let before = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    let scenes = before.scenes.len();
    assert!(scenes >= 2);
    assert_eq!(before.automatic_calls, 2 * scenes as u32, "write + check");
    assert_eq!(before.call_limit, Some(6 * scenes as u32));
    assert!(
        before
            .scenes
            .iter()
            .all(|s| s.calls == 2 && s.revisions.is_empty())
    );
    let htmls: Vec<String> = before
        .scenes
        .iter()
        .map(|s| scene_html(&harness, id, s.id))
        .collect();
    let checks_before = quality.requests().len();

    writer.fix_scene_code_next([good_html("REVISI-KAMERA")]);
    let first = before.scenes[0].id;
    studio
        .revise_coded_scene(id, first, "  kamera lebih pelan  ")
        .await
        .expect("asked");

    // The gate keeps waiting while the job runs, and cannot be approved.
    let during = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    assert!(during.at_gate && during.revising);
    assert!(during.scenes[0].revising);
    assert!(
        matches!(
            studio.approve_coded_scenes(id).await,
            Err(CodedScenesGateError::Revising)
        ),
        "no approving while a Scene is being revised"
    );
    assert!(matches!(
        studio
            .revise_coded_scene(id, before.scenes[1].id, "x")
            .await,
        Err(CodedSceneChangeError::Revising)
    ));
    studio.work_until_idle().await.unwrap();

    let after = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    assert!(after.at_gate && !after.revising);
    // Only that Scene changed.
    assert!(scene_html(&harness, id, first).contains("REVISI-KAMERA"));
    for (scene, old) in after.scenes.iter().zip(&htmls).skip(1) {
        assert_eq!(&scene_html(&harness, id, scene.id), old);
        assert_eq!(scene.calls, 2);
        assert!(scene.revisions.is_empty());
    }
    // Claude got the Scene's current code and the instruction, once.
    let fixes = writer.scene_code_fixes();
    assert_eq!(fixes.len(), 1);
    assert_eq!(fixes[0].html, htmls[0]);
    assert_eq!(
        fixes[0].feedback,
        SceneFeedback::Instruction("kamera lebih pelan".into())
    );
    // The revised Scene was checked again before it was shown.
    assert_eq!(quality.requests().len(), checks_before + 1);
    // Not counted against the limit: the automatic calls are what they were,
    // the Scene shows its own calls (the revision and its check).
    assert_eq!(after.automatic_calls, before.automatic_calls);
    assert_eq!(after.scenes[0].calls, 2 + 2);
    assert_eq!(after.scenes[0].revision_calls, 2);
    let history = &after.scenes[0].revisions;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].kind, CodedRevisionKind::Revise);
    assert_eq!(
        history[0].instruction.as_deref(),
        Some("kamera lebih pelan")
    );
    assert_eq!(history[0].outcome, Some(CodedRevisionOutcome::Ready));
    assert!(history[0].verdict.as_deref().unwrap().contains("QC"));
    // A new 480p preview, and the ledger has the revision.
    let scene = &studio.coded_scenes(id).await.unwrap()[0];
    assert_eq!(scene.state, CodedSceneState::Ready);
    assert_eq!(scene.fixes, 0, "a revision is not a defect fix");
    assert!(coded_file(&harness, id, &format!("scene-{}.preview.mp4", first.get())).exists());
    let ledger = studio.production_spending(id).await.unwrap();
    assert!(ledger.iter().any(|entry| {
        entry.charge.capability == Capability::CodedScene && entry.charge.note.contains("revisi")
    }));

    // Approving passes the gate as before.
    studio.approve_coded_scenes(id).await.expect("approved");
}

#[tokio::test]
async fn a_revision_that_fails_the_quality_check_is_fixed_and_one_that_keeps_failing_is_a_title_card()
 {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    let id = studio.start_production(start(niche, false)).await.unwrap();
    work_to_the_gate(studio, id).await;
    let gate = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    let (first, second) = (gate.scenes[0].id, gate.scenes[1].id);

    // Revision 1: the first check fails, the fix passes.
    quality.find_defects_next(1, &["teks terpotong di sisi kanan"]);
    writer.fix_scene_code_next([good_html("REVISI"), good_html("DIPERBAIKI")]);
    studio
        .revise_coded_scene(id, first, "teks lebih besar")
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    let fixes = writer.scene_code_fixes();
    assert_eq!(fixes.len(), 2, "the revision, then one fix");
    assert!(matches!(fixes[0].feedback, SceneFeedback::Instruction(_)));
    match &fixes[1].feedback {
        SceneFeedback::Defects(defects) => {
            assert!(
                defects.iter().any(|d| d.contains("teks terpotong")),
                "{defects:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(fixes[1].html.contains("REVISI"));
    assert!(scene_html(&harness, id, first).contains("DIPERBAIKI"));

    // Revision 2: every check fails, so after two fixes it is a Title Card.
    quality.find_defects_next(3, &["bingkai kosong"]);
    studio
        .revise_coded_scene(id, second, "latar biru")
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    assert_eq!(tasks(&writer, "fix_scene_code"), 2 + 1 + 2, "no third fix");
    let after = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    assert!(after.scenes[1].title_card, "flagged");
    assert!(scene_html(&harness, id, second).contains("kit.titleCard"));
    let entry = &after.scenes[1].revisions[0];
    assert_eq!(entry.outcome, Some(CodedRevisionOutcome::TitleCard));
    assert!(entry.verdict.as_deref().unwrap().contains("bingkai kosong"));
    // Neither counted against the limit.
    assert_eq!(after.automatic_calls, 2 * after.scenes.len() as u32);
    let first_history = &after.scenes[0].revisions;
    assert_eq!(first_history[0].outcome, Some(CodedRevisionOutcome::Ready));
    assert!(
        first_history[0]
            .verdict
            .as_deref()
            .unwrap()
            .contains("1 perbaikan")
    );
}

#[tokio::test]
async fn regenerate_writes_again_from_the_brief_and_make_a_title_card_downgrades_the_scene() {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    let id = studio.start_production(start(niche, false)).await.unwrap();
    work_to_the_gate(studio, id).await;
    let gate = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    let (first, second) = (gate.scenes[0].id, gate.scenes[1].id);
    let third = gate.scenes.get(2).map(|scene| scene.id);
    let written = tasks(&writer, "write_scene_code");
    let checks = quality.requests().len();

    // Regenerate: Claude writes from the Brief again, no HTML or instruction.
    writer.write_scene_code_next([good_html("DARI-NOL")]);
    studio.regenerate_coded_scene(id, first).await.unwrap();
    studio.work_until_idle().await.unwrap();
    assert_eq!(tasks(&writer, "write_scene_code"), written + 1);
    assert_eq!(tasks(&writer, "fix_scene_code"), 0);
    assert!(scene_html(&harness, id, first).contains("DARI-NOL"));
    let asked = writer.scene_code_briefs();
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    assert_eq!(
        asked.last().unwrap().idea,
        storyboard.scenes[0].brief.as_ref().unwrap().idea
    );
    assert_eq!(quality.requests().len(), checks + 1, "checked again");

    // Make a Title Card: no Claude call, the Brief's words, flagged.
    let calls = writer.tasks().len();
    studio.make_coded_title_card(id, second).await.unwrap();
    studio.work_until_idle().await.unwrap();
    assert_eq!(writer.tasks().len(), calls);
    assert_eq!(quality.requests().len(), checks + 1);
    let html = scene_html(&harness, id, second);
    let words = &storyboard.scenes[1].brief.as_ref().unwrap().blocks;
    assert!(
        html.contains("kit.titleCard") && html.contains(&words[0]),
        "{html}"
    );
    let after = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    assert!(after.scenes[1].title_card);
    assert_eq!(
        after.scenes[1].revisions[0].kind,
        CodedRevisionKind::TitleCard
    );
    assert_eq!(after.automatic_calls, gate.automatic_calls);
    assert_eq!(
        after.scenes[0].revisions[0].kind,
        CodedRevisionKind::Regenerate
    );
    assert_eq!(after.scenes[0].revisions[0].instruction, None);
    // The other Scenes were not touched, and a revised Title Card can be
    // written again by Claude (the way out of a bad Scene).
    if let Some(third) = third {
        assert!(!scene_html(&harness, id, third).contains("DARI-NOL"));
    }
    writer.write_scene_code_next([good_html("DARI-NOL-2")]);
    studio.regenerate_coded_scene(id, second).await.unwrap();
    studio.work_until_idle().await.unwrap();
    let after = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    assert!(!after.scenes[1].title_card, "Claude's code again");
    assert!(scene_html(&harness, id, second).contains("DARI-NOL-2"));

    // Unknown Scenes and an empty instruction are refused.
    assert!(matches!(
        studio.revise_coded_scene(id, first, "   ").await,
        Err(CodedSceneChangeError::EmptyInstruction)
    ));
    assert!(matches!(
        studio
            .regenerate_coded_scene(id, SceneId::from(i64::MAX))
            .await,
        Err(CodedSceneChangeError::SceneNotFound)
    ));
}

#[tokio::test]
async fn reopening_a_finished_coded_production_re_renders_only_the_revised_scene() {
    let (harness, writer, _quality) = scripted().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    let id = studio.start_production(start(niche, false)).await.unwrap();
    work_through_gates(studio, id).await;
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");

    let gate = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    let scenes: Vec<SceneId> = gate.scenes.iter().map(|s| s.id).collect();
    let clip = |scene: SceneId| coded_file(&harness, id, &format!("scene-{}.mp4", scene.get()));
    let final_video = harness
        .assets
        .path()
        .join("productions")
        .join(id.get().to_string())
        .join("final.mp4");
    let sizes: Vec<Vec<u8>> = scenes
        .iter()
        .map(|scene| std::fs::read(clip(*scene)).expect("rendered"))
        .collect();
    let old_final = std::fs::read(&final_video).unwrap();
    let activity_before = studio.production_activity(id).await.unwrap().len();

    writer.fix_scene_code_next([good_html("DIBUKA-ULANG")]);
    let options = studio.reopen_options(id).await.unwrap().unwrap();
    assert_eq!(options.scenes.len(), scenes.len());
    studio
        .reopen_production(
            id,
            ReopenChanges {
                scenes: vec![SceneChange {
                    scene: scenes[0],
                    feedback: "teks lebih besar".into(),
                }],
                ..ReopenChanges::default()
            },
        )
        .await
        .expect("reopened");
    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    // The revised Scene is new; every other clip is the one from before.
    assert!(scene_html(&harness, id, scenes[0]).contains("DIBUKA-ULANG"));
    assert_ne!(std::fs::read(clip(scenes[0])).unwrap(), sizes[0]);
    for (scene, old) in scenes.iter().zip(&sizes).skip(1) {
        assert_eq!(&std::fs::read(clip(*scene)).unwrap(), old);
    }
    assert_ne!(
        std::fs::read(&final_video).unwrap(),
        old_final,
        "a new Final Video"
    );
    // Claude got the instruction with the Scene's code, once; the log
    // shows one render.
    let fixes = writer.scene_code_fixes();
    assert_eq!(fixes.len(), 1);
    assert_eq!(
        fixes[0].feedback,
        SceneFeedback::Instruction("teks lebih besar".into())
    );
    // The activity log is newest first.
    let log = studio.production_activity(id).await.unwrap();
    let renders: Vec<String> = log
        .into_iter()
        .rev()
        .skip(activity_before)
        .map(|entry| entry.message)
        .filter(|message| message.contains("render") && message.contains("selesai"))
        .collect();
    assert_eq!(renders.len(), 1, "{renders:?}");
    assert!(renders[0].starts_with("Scene 1 "), "{renders:?}");
    let gate = studio.coded_scenes_gate(id).await.unwrap().unwrap();
    assert_eq!(
        gate.scenes[0].revisions[0].outcome,
        Some(CodedRevisionOutcome::Ready)
    );
}
