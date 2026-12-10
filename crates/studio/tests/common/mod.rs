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
/// it waits at (choosing the top Idea at the Idea Gate, recording every
/// Recorded Line at the Recording Gate).
pub async fn work_through_gates(studio: &Studio, id: ProductionId) {
    work_through_gates_until(studio, id, None).await;
}

/// Like [`work_through_gates`], but stops (without answering it) at the
/// gate that ends step `stop`.
pub async fn work_through_gates_until(studio: &Studio, id: ProductionId, stop: Option<Step>) {
    loop {
        studio.work_until_idle().await.expect("work runs");
        let production = studio.production(id).await.unwrap().expect("exists");
        if production.status == ProductionStatus::Waiting && Some(production.step) == stop {
            return;
        }
        match (production.status, production.step) {
            (ProductionStatus::Waiting, Step::Visuals)
                if studio
                    .coded_scenes_gate(id)
                    .await
                    .unwrap()
                    .is_some_and(|gate| gate.at_gate) =>
            {
                studio.approve_coded_scenes(id).await.expect("approved");
            }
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
            (ProductionStatus::Waiting, Step::Recording) => {
                let gate = studio.recording_gate(id).await.unwrap().expect("a Story");
                for line in gate.lines {
                    if line.recorded && line.take.is_none() {
                        studio
                            .record_take(id, line.id, &take(1_200))
                            .await
                            .expect("recorded");
                    }
                }
                studio.finish_recording(id).await.expect("passed");
            }
            (ProductionStatus::Waiting, Step::Storyboard) => {
                studio.approve_storyboard(id).await.expect("approved");
            }
            _ => return,
        }
    }
}

/// A mono 16-bit WAV take of `ms` milliseconds: a quiet 220 Hz tone.
pub fn take(ms: u32) -> Vec<u8> {
    const RATE: u32 = 16_000;
    let samples = RATE * ms / 1000;
    let mut bytes = Vec::with_capacity(44 + samples as usize * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + samples * 2).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(samples * 2).to_le_bytes());
    for n in 0..samples {
        let phase = f64::from(n) * 220.0 * std::f64::consts::TAU / f64::from(RATE);
        let sample = (phase.sin() * 6_000.0) as i16;
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

/// A Production row as an older schema stored it, for the tests of what a
/// migration does to existing rows: written with plain SQL, since the
/// current code writes columns an older schema lacks. It is at the first of
/// `steps`, every one of which gets a pending step row. It is queued, not
/// started: [`start_old_production`] starts it.
pub async fn insert_old_production(
    pool: &db::PgPool,
    niche: NicheId,
    steps: &[&str],
    dry_run: bool,
) -> i64 {
    let idea: i64 = sqlx::query_scalar(
        "INSERT INTO ideas (niche_id, text, origin, created_at) \
         VALUES ($1, 'Idea lama', 'manual', now()) RETURNING id",
    )
    .bind(niche.get())
    .fetch_one(pool)
    .await
    .expect("idea inserted");
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO productions (niche_id, idea_id, dry_run, aspect_ratio, duration_seconds, \
         video_budget_cents, status, step, created_at, updated_at) \
         VALUES ($1, $2, $4, '9:16', 15, 100, 'queued', $3, now(), now()) RETURNING id",
    )
    .bind(niche.get())
    .bind(idea)
    .bind(steps[0])
    .bind(dry_run)
    .fetch_one(pool)
    .await
    .expect("production inserted");
    for step in steps {
        sqlx::query(
            "INSERT INTO production_steps (production_id, step, state) VALUES ($1, $2, 'pending')",
        )
        .bind(id)
        .bind(step)
        .execute(pool)
        .await
        .expect("step inserted");
    }
    id
}

/// Starts a Production from [`insert_old_production`]: it runs, and its
/// first step is queued, as the current code does when a place is free.
pub async fn start_old_production(pool: &db::PgPool, id: i64) {
    let step: String = sqlx::query_scalar(
        "UPDATE productions SET status = 'running' WHERE id = $1 RETURNING step",
    )
    .bind(id)
    .fetch_one(pool)
    .await
    .expect("production started");
    sqlx::query(
        "INSERT INTO jobs (kind, payload, state, run_at, spends, created_at, updated_at) \
         VALUES ('production.advance', $1, 'queued', now() - interval '1 hour', true, now(), now())",
    )
    .bind(serde_json::json!({ "production": id, "step": step }))
    .execute(pool)
    .await
    .expect("job queued");
}
