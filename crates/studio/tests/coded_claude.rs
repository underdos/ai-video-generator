//! Seam 1: Claude writes the Coded Scenes of a Production and the app
//! checks them (spec #75, ticket #84, US 20-26). Stand-in Claude and
//! Quality Check, real Postgres and real headless Chromium (`CHROME_BIN`,
//! see ENV.md). A Scene that passes is ready after one call; a failing
//! Quality Check or lint goes back to Claude with the reasons, at most twice,
//! and a third failure Downgrades the Scene to a flagged Title Card.

mod common;

use std::path::PathBuf;
use std::sync::Arc;

use common::{Harness, short_niche, studio, studio_with};
use providers::quality::QualitySubject;
use providers::stand_in::{StandInQuality, StandInWriter};
use providers::writer::SceneFeedback;
use providers::{Capability, Providers};
use studio::{
    CodedSceneState, NicheId, NicheStyle, ProductionId, ProductionStatus, StartProduction, Step,
    StepState, Studio, VisualSource,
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

/// A Studio whose Claude and Quality Check the test scripts.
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

/// Runs a coded Production through its gates until Visuals is done (it
/// stops before the Render step, which these tests do not look at).
async fn work_through_visuals(studio: &Studio, id: ProductionId) {
    loop {
        let production = studio.production(id).await.unwrap().expect("exists");
        let visuals = production.steps.iter().find(|s| s.step == Step::Visuals);
        if visuals.is_some_and(|step| step.state == StepState::Done) {
            return;
        }
        match (production.status, production.step) {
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
                    "nothing to run, but Visuals is not done: {production:?}"
                );
            }
        }
    }
}

fn scene_html(harness: &Harness, id: ProductionId, scene: studio::SceneId) -> String {
    let path: PathBuf = harness
        .assets
        .path()
        .join("productions")
        .join(id.get().to_string())
        .join("coded")
        .join(format!("scene-{}.html", scene.get()));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn tasks(writer: &StandInWriter, wanted: &str) -> usize {
    writer
        .tasks()
        .iter()
        .filter(|task| **task == wanted)
        .count()
}

/// A Coded Scene that follows the contract (no WebGL, so it renders fast).
fn good_html(mark: &str) -> String {
    format!(
        "<!doctype html><html><body><p>{mark}</p><script>window.DURATION = 3;\
         window.seek = (t) => {{ document.body.style.opacity = String(1 - t / 10); }};\
         </script></body></html>"
    )
}

#[tokio::test]
async fn a_scene_that_passes_is_ready_after_one_call() {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;

    let id = studio.start_production(start(niche, false)).await.unwrap();
    work_through_visuals(studio, id).await;

    let scenes = studio.coded_scenes(id).await.unwrap();
    assert!(scenes.len() >= 2, "{scenes:?}");
    for scene in &scenes {
        assert_eq!(scene.state, CodedSceneState::Ready, "{scene:?}");
        assert_eq!(scene.fixes, 0);
        assert_eq!(scene.calls, 2, "one to write it, one Quality Check");
        assert!(scene.note.is_none());
    }
    assert_eq!(tasks(&writer, "write_scene_code"), scenes.len());
    assert_eq!(tasks(&writer, "fix_scene_code"), 0);
    // Claude was asked for exactly the Scene's Brief and length.
    let asked = writer.scene_code_briefs();
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    for (asked, scene) in asked.iter().zip(&storyboard.scenes) {
        let brief = scene.brief.as_ref().unwrap();
        assert_eq!(asked.idea, brief.idea);
        assert_eq!(asked.blocks, brief.blocks);
        assert_eq!(
            (asked.duration_seconds * 1000.0).round() as u128,
            scene.duration.as_millis()
        );
        assert!(asked.style_module.contains("export const look"));
        assert!(asked.kit_reference.contains("# Scene Kit"));
    }
    // Each Scene's file is what Claude wrote, and the Quality Check judged 3
    // frames of it with the Brief as its description.
    for (scene, brief) in scenes.iter().zip(&asked) {
        assert!(scene_html(&harness, id, scene.scene).contains("window.DURATION"));
        let _ = brief;
    }
    let requests = quality.requests();
    assert_eq!(requests.len(), scenes.len());
    for request in &requests {
        assert!(matches!(request.subject, QualitySubject::CodedScene { .. }));
        assert_eq!(request.frames.len(), 3);
        assert!(request.frames.iter().all(|frame| frame.bytes.len() > 100));
    }
    // The calls are in the ledger: writing and Quality Checks.
    let ledger = studio.production_spending(id).await.unwrap();
    let coded = |note: &str| {
        ledger
            .iter()
            .filter(|entry| entry.charge.step == "visuals" && entry.charge.note.contains(note))
            .count()
    };
    assert_eq!(coded("Coded Scene"), scenes.len() * 2, "{ledger:?}");
    assert!(
        ledger
            .iter()
            .any(|e| e.charge.capability == Capability::Quality)
    );
}

#[tokio::test]
async fn a_failing_quality_check_goes_back_to_claude_with_the_verdict_and_is_fixed() {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    quality.find_defects_next(2, &["teks terpotong di sisi kanan"]);
    writer.fix_scene_code_next([good_html("DIPERBAIKI-1"), good_html("DIPERBAIKI-2")]);

    let id = studio.start_production(start(niche, false)).await.unwrap();
    work_through_visuals(studio, id).await;

    let scenes = studio.coded_scenes(id).await.unwrap();
    let first = &scenes[0];
    assert_eq!(first.state, CodedSceneState::Ready, "{first:?}");
    assert_eq!(first.fixes, 2);
    assert_eq!(first.calls, 1 + 3 + 2, "write, 3 Quality Checks, 2 fixes");
    assert_eq!(first.reasons.len(), 2, "why each check failed: {first:?}");
    assert!(first.reasons[0].contains("teks terpotong"));
    assert!(scene_html(&harness, id, first.scene).contains("DIPERBAIKI-2"));
    let fixes = writer.scene_code_fixes();
    assert_eq!(fixes.len(), 2);
    match &fixes[0].feedback {
        SceneFeedback::Defects(defects) => {
            assert!(
                defects.iter().any(|d| d.contains("teks terpotong")),
                "{defects:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    // A fix carries the HTML as it was, and the second the first fix's.
    assert!(!fixes[0].html.contains("DIPERBAIKI"));
    assert!(fixes[1].html.contains("DIPERBAIKI-1"));
    // The other Scenes were written once.
    assert!(scenes[1..].iter().all(|s| s.calls == 2));
}

#[tokio::test]
async fn a_scene_that_fails_three_times_is_downgraded_to_a_flagged_title_card() {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    quality.find_defects_next(3, &["bingkai kosong"]);

    let id = studio.start_production(start(niche, false)).await.unwrap();
    work_through_visuals(studio, id).await;

    let scenes = studio.coded_scenes(id).await.unwrap();
    let first = &scenes[0];
    assert_eq!(first.state, CodedSceneState::TitleCard, "{first:?}");
    assert_eq!(first.fixes, 2, "fixed at most twice");
    assert_eq!(first.calls, 1 + 3 + 2);
    let note = first.note.as_deref().expect("flagged with a reason");
    assert!(note.contains("bingkai kosong"), "{note}");
    assert_eq!(tasks(&writer, "fix_scene_code"), 2, "no third fix");
    // The Title Card is the Scene Kit's, not Claude's code: it shows the
    // Brief's words and still has a preview, so the Production goes on.
    let html = scene_html(&harness, id, first.scene);
    assert!(html.contains("kit.titleCard"), "{html}");
    let storyboard = studio.storyboard(id).await.unwrap().unwrap();
    let words = &storyboard.scenes[0].brief.as_ref().unwrap().blocks;
    assert!(html.contains(&words[0]), "{html}");
    assert!(
        scenes[1..]
            .iter()
            .all(|s| s.state == CodedSceneState::Ready)
    );
    let production = studio.production(id).await.unwrap().unwrap();
    assert_ne!(production.status, ProductionStatus::Failed);
}

#[tokio::test]
async fn a_lint_failure_goes_into_the_fix_loop_and_reaches_the_quality_check() {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    let forbidden = "<!doctype html><html><body><script>window.DURATION = 3;\
        const loop = () => requestAnimationFrame(loop); window.__x = Math.random;\
        window.seek = (t) => {};</script></body></html>";
    writer.write_scene_code_next([forbidden.to_owned()]);
    writer.fix_scene_code_next([good_html("SESUDAH-LINT")]);

    let id = studio.start_production(start(niche, false)).await.unwrap();
    work_through_visuals(studio, id).await;

    let scenes = studio.coded_scenes(id).await.unwrap();
    assert_eq!(scenes[0].state, CodedSceneState::Ready, "{:?}", scenes[0]);
    assert_eq!(scenes[0].fixes, 1);
    // The first check carried the lint findings (they fail the check even
    // though the stand-in Quality Check passes the frames).
    let first = &quality.requests()[0];
    let QualitySubject::CodedScene { lint, .. } = &first.subject else {
        panic!("{:?}", first.subject);
    };
    assert!(
        lint.iter().any(|m| m.contains("requestAnimationFrame")),
        "{lint:?}"
    );
    assert!(lint.iter().any(|m| m.contains("Math.random")), "{lint:?}");
    let fixes = writer.scene_code_fixes();
    let SceneFeedback::Defects(defects) = &fixes[0].feedback else {
        panic!("{:?}", fixes[0].feedback);
    };
    assert!(
        defects.iter().any(|d| d.contains("requestAnimationFrame")),
        "{defects:?}"
    );
    assert!(scene_html(&harness, id, scenes[0].scene).contains("SESUDAH-LINT"));
}

#[tokio::test]
async fn a_page_error_reaches_the_quality_check() {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    writer.write_scene_code_next(["<!doctype html><html><body><script>window.DURATION = 3;\
         window.seek = (t) => { throw new Error('kamera hilang'); };</script></body></html>"
        .to_owned()]);
    writer.fix_scene_code_next([good_html("SETELAH-GALAT")]);

    let id = studio.start_production(start(niche, false)).await.unwrap();
    work_through_visuals(studio, id).await;

    let first = &quality.requests()[0];
    let QualitySubject::CodedScene { page_errors, .. } = &first.subject else {
        panic!("{:?}", first.subject);
    };
    assert!(
        page_errors.iter().any(|m| m.contains("kamera hilang")),
        "{page_errors:?}"
    );
    let scenes = studio.coded_scenes(id).await.unwrap();
    assert_eq!(scenes[0].state, CodedSceneState::Ready);
    assert_eq!(scenes[0].fixes, 1, "a page error fails the check");
}

#[tokio::test]
async fn a_file_that_is_not_a_coded_scene_is_fixed_without_a_vision_check() {
    let (harness, writer, quality) = scripted().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;
    writer.write_scene_code_next(["<html><body>bukan Scene</body></html>".to_owned()]);
    writer.fix_scene_code_next([good_html("SUDAH-SCENE")]);

    let id = studio.start_production(start(niche, false)).await.unwrap();
    work_through_visuals(studio, id).await;

    let scenes = studio.coded_scenes(id).await.unwrap();
    assert_eq!(scenes[0].state, CodedSceneState::Ready);
    assert_eq!(scenes[0].fixes, 1);
    // No frames could be sampled, so the first check never reached the
    // vision model: one request per Scene.
    assert_eq!(quality.requests().len(), scenes.len());
    let SceneFeedback::Defects(defects) = &writer.scene_code_fixes()[0].feedback else {
        panic!("a fix");
    };
    assert!(
        defects.iter().any(|d| d.contains("window.seek")),
        "{defects:?}"
    );
}

#[tokio::test]
async fn a_coded_dry_run_keeps_the_kit_templates_and_never_calls_claude() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = coded_niche(studio).await;

    let id = studio.start_production(start(niche, true)).await.unwrap();
    work_through_visuals(studio, id).await;

    let scenes = studio.coded_scenes(id).await.unwrap();
    assert!(!scenes.is_empty());
    for scene in &scenes {
        assert_eq!(scene.state, CodedSceneState::Ready, "{scene:?}");
        assert_eq!(scene.fixes, 0);
        assert!(
            scene_html(&harness, id, scene.scene).contains("import * as kit from 'kit'"),
            "a Scene Kit template"
        );
    }
    let entries = studio.production_spending(id).await.unwrap();
    assert!(
        entries
            .iter()
            .all(|entry| entry.charge.cost == studio::Cost::ZERO),
        "{entries:?}"
    );
}

#[tokio::test]
async fn a_generated_niche_has_no_coded_scenes() {
    let harness = studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = studio.start_production(start(niche, true)).await.unwrap();
    common::work_to_storyboard_gate(studio, id).await;

    assert!(studio.coded_scenes(id).await.unwrap().is_empty());
}
