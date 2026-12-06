//! Seam 1 harness: Studio on a throwaway Postgres, a temporary asset
//! directory, real `ffmpeg`, stand-in providers, and a manual clock.

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use db::testing::TestDb;
use providers::Providers;
use studio::{
    AssetStore, ManualClock, NicheId, NicheSettings, ProductionId, ProductionStatus, Step, Studio,
};

/// A directory under the system temp dir, removed on drop.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!("studio-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct Harness {
    pub studio: Studio,
    pub clock: ManualClock,
    pub assets: TempDir,
    /// The Studio's database, for setting up states no command reaches.
    pub pool: db::PgPool,
    _db: TestDb,
}

/// Studio whose real providers are `providers` (scripted stand-ins); Dry
/// Runs use Studio's own stand-ins.
pub async fn studio_with(providers: Providers) -> Harness {
    let (test_db, pool) = TestDb::migrated().await;
    let clock = ManualClock::starting_now();
    let assets = TempDir::new();
    let studio = Studio::new(pool.clone())
        .with_clock(clock.clone())
        .with_assets(AssetStore::new(assets.path()))
        .with_providers(providers);
    Harness {
        studio,
        clock,
        assets,
        pool,
        _db: test_db,
    }
}

pub async fn studio() -> Harness {
    studio_with(Providers::stand_ins()).await
}

/// A Niche with the shortest Format, so Final Videos render quickly.
pub async fn short_niche(studio: &Studio) -> NicheId {
    let mut settings = NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        ..NicheSettings::default()
    };
    settings.format.duration_seconds = 15;
    studio
        .create_niche(settings)
        .await
        .expect("Niche is created")
}

/// Runs the Production `id` until it waits at the Storyboard Gate,
/// passing the gates before it.
pub async fn work_to_storyboard_gate(studio: &Studio, id: ProductionId) {
    loop {
        studio.work_until_idle().await.expect("work runs");
        let production = studio.production(id).await.unwrap().expect("exists");
        match (production.status, production.step) {
            (ProductionStatus::Waiting, Step::Story) => {
                studio.approve_story(id).await.expect("approved");
            }
            _ => return,
        }
    }
}

/// Runs the Production `id` as far as it goes, approving every Review Gate
/// it waits at (choosing the top Idea at the Idea Gate).
pub async fn work_through_gates(studio: &Studio, id: ProductionId) {
    loop {
        studio.work_until_idle().await.expect("work runs");
        let production = studio.production(id).await.unwrap().expect("exists");
        match (production.status, production.step) {
            (ProductionStatus::Waiting, Step::Idea) => {
                let gate = studio.idea_gate(id).await.unwrap().expect("researched");
                studio
                    .choose_idea(id, gate.ideas[0].id)
                    .await
                    .expect("chosen");
            }
            (ProductionStatus::Waiting, Step::Story) => {
                studio.approve_story(id).await.expect("approved");
            }
            (ProductionStatus::Waiting, Step::Storyboard) => {
                studio.approve_storyboard(id).await.expect("approved");
            }
            _ => return,
        }
    }
}
