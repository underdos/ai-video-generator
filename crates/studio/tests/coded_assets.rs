//! Seam 1: Niche assets in Coded Scenes (spec #75, ticket #83, US 11-13).
//! Claude is told the asset list, the renderer serves a Scene only the
//! assets its code names (a request for another is aborted and fails the
//! check), the Production records which assets its Scenes use, the signed
//! Scene path serves just those, and the delete warning reads the record.
//! Stand-in Claude, real Postgres and real headless Chromium (`CHROME_BIN`).

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio_with};
use providers::Providers;
use providers::stand_in::{StandInQuality, StandInWriter};
use studio::{
    AssetDeletion, CodedSceneState, NicheAssetUpload, NicheId, NicheStyle, ProductionId,
    ProductionStatus, ScenePreviewRefusal, StartProduction, Step, Studio, VisualSource,
};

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

async fn work_through_visuals(studio: &Studio, id: ProductionId) {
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
                    "{production:?}"
                );
            }
        }
    }
}

fn scene_naming(assets: &[&str]) -> String {
    let images: String = assets
        .iter()
        .map(|name| format!("<img src=\"./assets/{name}\" alt=\"\">"))
        .collect();
    format!(
        "<!doctype html><html><body>{images}<script>window.DURATION = 3;\
         window.seek = (t) => {{ document.body.style.opacity = String(1 - t / 10); }};\
         </script></body></html>"
    )
}

fn png() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.resize(512, 0);
    bytes
}

fn upload(file_name: &str, description: &str, bytes: Vec<u8>) -> NicheAssetUpload {
    NicheAssetUpload {
        file_name: file_name.into(),
        description: description.into(),
        bytes,
    }
}

async fn used_by(h: &Harness, scene: studio::SceneId) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT a.name FROM scene_niche_assets sa JOIN niche_assets a ON a.id = sa.asset_id \
         WHERE sa.scene_id = $1 ORDER BY a.name",
    )
    .bind(scene.get())
    .fetch_all(&h.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_scene_gets_only_the_assets_it_names_and_the_production_records_them() {
    let writer = StandInWriter::new();
    let h = studio_with(Providers {
        writer: Arc::new(writer.clone()),
        quality: Arc::new(StandInQuality::new()),
        ..Providers::stand_ins()
    })
    .await;
    let studio = &h.studio;
    let niche = coded_niche(studio).await;
    let logo = studio
        .upload_niche_asset(niche, upload("logo.png", "Logo kanal", png()))
        .await
        .unwrap();
    let maskot = studio
        .upload_niche_asset(niche, upload("maskot.png", "Maskot burung hantu", png()))
        .await
        .unwrap();
    // A `.glb` model is stored but Claude is not told about it: no Scene can
    // load one yet.
    studio
        .upload_niche_asset(
            niche,
            upload("model.glb", "Model 3D", b"glTF\x02\x00\x00\x00".to_vec()),
        )
        .await
        .unwrap();
    // Scene 1 names the logo; Scene 2 names a file that is not in the
    // library, so the renderer aborts the request and the Scene is fixed.
    writer.write_scene_code_next([scene_naming(&["logo.png"]), scene_naming(&["hantu.glb"])]);
    writer.fix_scene_code_next([scene_naming(&["maskot.png"])]);

    let id = studio
        .start_production(StartProduction {
            niche,
            idea: "Penunggu Jembatan Ancol".into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    work_through_visuals(studio, id).await;

    // Claude was told the list: name, kind, description.
    let asked = writer.scene_code_briefs();
    let listed: Vec<_> = asked[0]
        .assets
        .iter()
        .map(|a| (a.name.as_str(), a.kind.as_str(), a.description.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            ("logo.png", "logo", "Logo kanal"),
            ("maskot.png", "image", "Maskot burung hantu")
        ]
    );
    let scenes = studio.coded_scenes(id).await.unwrap();
    // Scene 1 got its logo, so its check passed at once.
    assert_eq!(scenes[0].state, CodedSceneState::Ready);
    assert_eq!(scenes[0].fixes, 0, "{:?}", scenes[0]);
    assert_eq!(used_by(&h, scenes[0].scene).await, ["logo.png"]);
    // Scene 2's request for another asset was aborted: it failed the check
    // with that reason, and the fix names an asset of the library.
    assert_eq!(scenes[1].fixes, 1, "{:?}", scenes[1]);
    assert!(
        scenes[1].reasons[0].contains("hantu.glb"),
        "{:?}",
        scenes[1]
    );
    assert_eq!(used_by(&h, scenes[1].scene).await, ["maskot.png"]);

    // The signed Scene path serves the assets the Scene names, no others.
    let path = studio.scene_preview_path(id, scenes[0].scene);
    let token = path.split('/').nth(4).unwrap().to_owned();
    let served = studio
        .scene_preview_file(id, scenes[0].scene, &token, "assets/logo.png")
        .await
        .expect("the named asset is served");
    assert_eq!(served.content_type, "image/png");
    assert_eq!(std::fs::read(&served.path).unwrap(), png());
    for file in [
        "assets/maskot.png",
        "assets/hantu.glb",
        "assets/../scene.html",
        "assets/",
    ] {
        let refused = studio
            .scene_preview_file(id, scenes[0].scene, &token, file)
            .await
            .unwrap_err();
        assert_eq!(refused, ScenePreviewRefusal::NotFound, "{file}");
    }
    let forged = studio
        .scene_preview_file(id, scenes[0].scene, "1.00", "assets/logo.png")
        .await
        .unwrap_err();
    assert_eq!(forged, ScenePreviewRefusal::Forbidden);

    // The Production waits at the Coded Scenes gate, so it is unfinished and
    // both assets it uses warn before they are deleted.
    for asset in [&logo, &maskot] {
        let outcome = studio.delete_niche_asset(asset.id, false).await.unwrap();
        assert_eq!(
            outcome,
            AssetDeletion::InUse {
                productions: vec![id]
            }
        );
    }
    studio.delete_niche_asset(logo.id, true).await.unwrap();
    assert_eq!(studio.niche_assets(niche).await.unwrap().len(), 2);
}
