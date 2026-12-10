//! The Coded Scenes gate (spec #75, ticket #81): after Visuals the Operator
//! plays every Coded Scene live in the browser, with its voices, and approves
//! the set; the Render step makes the MP4s after that.
//!
//! A Scene plays in a sandboxed iframe (ADR-0009, Isolation) from a **signed
//! path**: the token is an HMAC over the Production, the Scene and an expiry
//! (one hour), keyed from the master key, so the frame needs no cookie. The
//! signing and checking live here; the app serves the files.

use std::path::PathBuf;
use std::time::Duration;

use hmac::{Hmac, Mac};
use sha2::Sha256;
use sqlx::Row;
use time::OffsetDateTime;

use crate::coded_revision::CodedRevision;
use crate::coded_scenes::CodedSceneState;
use crate::pipeline::{self, CODED_STYLE_MODULE, Gate};
use crate::scene_brief::SceneBrief;
use crate::storyboard_gate::SceneId;
use crate::{AspectRatio, Error, ProductionId, ProductionStatus, Step, Studio};

/// What the preview key is derived for (see `MasterKey::derive`).
pub(crate) const PREVIEW_KEY_PURPOSE: &str = "coded-scene-preview";

/// How long a signed Scene path stays valid.
pub const SCENE_PREVIEW_LIFETIME: Duration = Duration::from_secs(60 * 60);

/// The Coded Scenes gate of a coded Production.
#[derive(Debug, Clone, PartialEq)]
pub struct CodedScenesGate {
    pub production: ProductionId,
    /// The Production idea, for the page title.
    pub idea: String,
    /// The Production waits at the gate.
    pub at_gate: bool,
    /// The shape of every Scene.
    pub aspect_ratio: AspectRatio,
    /// The voiced length of all Scenes together.
    pub voiced: Duration,
    /// The automatic Claude calls the Production made for its Scenes so far.
    pub automatic_calls: u32,
    /// What it may make: Scenes x 6 (`None` in a Dry Run, which has no
    /// limit). The Operator's revisions are not counted.
    pub call_limit: Option<u32>,
    /// A Scene is being revised, regenerated or made a Title Card.
    pub revising: bool,
    /// In Story order.
    pub scenes: Vec<CodedGateScene>,
}

/// A Scene in the gate's list.
#[derive(Debug, Clone, PartialEq)]
pub struct CodedGateScene {
    pub id: SceneId,
    /// 1-based, in Story order.
    pub number: u32,
    pub duration: Duration,
    /// What the Scene shows (its Brief's idea).
    pub title: String,
    /// Its Coded Scene file is made, so it can be played.
    pub ready: bool,
    /// It was made as a flagged Title Card.
    pub title_card: bool,
    /// The on-screen words of its Brief.
    pub words: Vec<String>,
    /// Asset key of the Scene's voiced Lines mixed together.
    pub audio: Option<String>,
    /// Where the Scene stands (ready, or a Title Card).
    pub state: CodedSceneState,
    /// Why it is a Title Card.
    pub note: Option<String>,
    /// Every Claude call the Scene took: automatic and the Operator's.
    pub calls: u32,
    /// Of those, the Operator's (not counted against the limit).
    pub revision_calls: u32,
    /// A change is being made to it now.
    pub revising: bool,
    /// The Operator's changes, oldest first.
    pub revisions: Vec<CodedRevision>,
}

/// Why the gate did not take an answer.
#[derive(Debug, thiserror::Error)]
pub enum CodedScenesGateError {
    #[error("the Production does not exist")]
    ProductionNotFound,
    #[error("the Production is not waiting at the Coded Scenes Gate")]
    NotAtGate,
    #[error("a Scene is being revised")]
    Revising,
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for CodedScenesGateError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// Why a signed Scene path was not served.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenePreviewRefusal {
    /// The token is malformed, tampered with, or expired.
    Forbidden,
    /// The token is good but there is no such file.
    NotFound,
}

/// A file a signed Scene path names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScenePreviewFile {
    pub path: PathBuf,
    pub content_type: &'static str,
}

type HmacSha256 = Hmac<Sha256>;

fn token_mac(key: &[u8; 32], production: ProductionId, scene: SceneId, expires: i64) -> HmacSha256 {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC takes any key length");
    mac.update(
        format!(
            "scene-preview/{}/{}/{expires}",
            production.get(),
            scene.get()
        )
        .as_bytes(),
    );
    mac
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

impl Studio {
    /// The signed token for playing `scene` of `production` until `expires`.
    pub fn scene_preview_token(
        &self,
        production: ProductionId,
        scene: SceneId,
        expires: OffsetDateTime,
    ) -> String {
        let expires = expires.unix_timestamp();
        let mac = token_mac(&self.preview_key, production, scene, expires);
        format!("{expires}.{}", hex(&mac.finalize().into_bytes()))
    }

    /// The path of the Coded Scene's page for the browser: valid for
    /// [`SCENE_PREVIEW_LIFETIME`], no session needed. The style module and the
    /// Niche assets the Scene uses sit next to it.
    pub fn scene_preview_path(&self, production: ProductionId, scene: SceneId) -> String {
        let expires = self.clock.now() + SCENE_PREVIEW_LIFETIME;
        let token = self.scene_preview_token(production, scene, expires);
        format!(
            "/coded/{}/{}/{token}/scene.html",
            production.get(),
            scene.get()
        )
    }

    /// Whether `token` is a live signature for `scene` of `production`.
    pub fn scene_preview_token_valid(
        &self,
        production: ProductionId,
        scene: SceneId,
        token: &str,
    ) -> bool {
        let Some((expires, signature)) = token.split_once('.') else {
            return false;
        };
        let (Ok(expires), Some(signature)) = (expires.parse::<i64>(), unhex(signature)) else {
            return false;
        };
        // `verify_slice` compares in constant time.
        token_mac(&self.preview_key, production, scene, expires)
            .verify_slice(&signature)
            .is_ok()
            && self.clock.now().unix_timestamp() < expires
    }

    /// The file `file` of a signed Scene path: `scene.html` (the Coded
    /// Scene) or `style.js` (the Production's style module).
    pub async fn scene_preview_file(
        &self,
        production: ProductionId,
        scene: SceneId,
        token: &str,
        file: &str,
    ) -> Result<ScenePreviewFile, ScenePreviewRefusal> {
        if !self.scene_preview_token_valid(production, scene, token) {
            return Err(ScenePreviewRefusal::Forbidden);
        }
        if let Some(name) = file.strip_prefix("assets/") {
            return self.scene_preview_asset(production, scene, name).await;
        }
        let key = match file {
            "scene.html" => sqlx::query_scalar::<_, Option<String>>(
                "SELECT coded_asset FROM scenes WHERE id = $1 AND production_id = $2",
            )
            .bind(scene.get())
            .bind(production.get())
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| {
                tracing::error!(%error, "could not look up a Coded Scene");
                ScenePreviewRefusal::NotFound
            })?
            .flatten(),
            "style.js" => Some(CODED_STYLE_MODULE.to_owned()),
            _ => None,
        }
        .ok_or(ScenePreviewRefusal::NotFound)?;
        let path = self
            .production_asset(production, &key)
            .await
            .ok()
            .flatten()
            .ok_or(ScenePreviewRefusal::NotFound)?;
        Ok(ScenePreviewFile {
            path,
            content_type: if file == "style.js" {
                "text/javascript"
            } else {
                "text/html; charset=utf-8"
            },
        })
    }

    /// The Niche asset `name`, if the Scene's code names it (`assets/<name>`
    /// next to the signed page); any other asset is not found.
    async fn scene_preview_asset(
        &self,
        production: ProductionId,
        scene: SceneId,
        name: &str,
    ) -> Result<ScenePreviewFile, ScenePreviewRefusal> {
        let belongs: Option<i64> =
            sqlx::query_scalar("SELECT id FROM scenes WHERE id = $1 AND production_id = $2")
                .bind(scene.get())
                .bind(production.get())
                .fetch_optional(&self.pool)
                .await
                .map_err(|error| {
                    tracing::error!(%error, "could not look up a Coded Scene");
                    ScenePreviewRefusal::NotFound
                })?;
        if belongs.is_none() {
            return Err(ScenePreviewRefusal::NotFound);
        }
        let assets = self.scene_assets(scene).await.map_err(|error| {
            tracing::error!(%error, "could not look up a Scene's assets");
            ScenePreviewRefusal::NotFound
        })?;
        let (_, path) = assets
            .into_iter()
            .find(|(asset, _)| asset == name)
            .ok_or(ScenePreviewRefusal::NotFound)?;
        Ok(ScenePreviewFile {
            path,
            content_type: crate::niche_assets::content_type(name),
        })
    }

    /// The Coded Scenes gate of `id`; `None` for a Production that does not
    /// exist or makes generated visuals.
    pub async fn coded_scenes_gate(
        &self,
        id: ProductionId,
    ) -> Result<Option<CodedScenesGate>, Error> {
        let Some(record) = self.production_record(id).await? else {
            return Ok(None);
        };
        if !record.niche.style.visual_source.is_coded() {
            return Ok(None);
        }
        let rows = sqlx::query(
            "SELECT id, position, duration_ms, brief, coded_asset, title_card, audio_asset, \
             coded_state, coded_note, coded_calls, coded_manual_calls \
             FROM scenes WHERE production_id = $1 ORDER BY position",
        )
        .bind(id.get())
        .fetch_all(&self.pool)
        .await?;
        let budget_paused: bool = sqlx::query_scalar(
            "SELECT budget_pause_estimate_micros IS NOT NULL FROM productions WHERE id = $1",
        )
        .bind(id.get())
        .fetch_one(&self.pool)
        .await?;
        let history = self.coded_revisions(id).await?;
        let mut automatic_calls = 0;
        let mut scenes = Vec::with_capacity(rows.len());
        for row in &rows {
            let scene_id: i64 = row.try_get("id")?;
            let revisions: Vec<CodedRevision> = history
                .iter()
                .filter(|(scene, _)| *scene == scene_id)
                .map(|(_, revision)| revision.clone())
                .collect();
            let automatic = u32::try_from(row.try_get::<i32, _>("coded_calls")?).unwrap_or(0);
            let manual = u32::try_from(row.try_get::<i32, _>("coded_manual_calls")?).unwrap_or(0);
            automatic_calls += automatic;
            let number = u32::try_from(row.try_get::<i32, _>("position")? + 1).unwrap_or(0);
            let brief = row
                .try_get::<Option<sqlx::types::Json<SceneBrief>>, _>("brief")?
                .map(|brief| brief.0);
            let duration_ms: Option<i32> = row.try_get("duration_ms")?;
            scenes.push(CodedGateScene {
                id: SceneId::from(row.try_get::<i64, _>("id")?),
                number,
                duration: Duration::from_millis(
                    u64::try_from(duration_ms.unwrap_or(0)).unwrap_or(0),
                ),
                title: brief
                    .as_ref()
                    .map_or_else(|| format!("Scene {number}"), |brief| brief.idea.clone()),
                ready: row.try_get::<Option<String>, _>("coded_asset")?.is_some(),
                title_card: row.try_get("title_card")?,
                words: brief.map(|brief| brief.blocks).unwrap_or_default(),
                audio: row.try_get("audio_asset")?,
                state: CodedSceneState::from_slug(
                    row.try_get::<Option<String>, _>("coded_state")?.as_deref(),
                ),
                note: row.try_get("coded_note")?,
                calls: automatic + manual,
                revision_calls: manual,
                revising: revisions.iter().any(|revision| revision.outcome.is_none()),
                revisions,
            });
        }
        let revising = scenes.iter().any(|scene| scene.revising);
        let call_limit = (!record.dry_run).then(|| {
            u32::try_from(scenes.len())
                .unwrap_or(u32::MAX)
                .saturating_mul(pipeline::CALLS_PER_SCENE)
        });
        Ok(Some(CodedScenesGate {
            automatic_calls,
            call_limit,
            revising,
            production: id,
            idea: record.idea,
            at_gate: record.status == ProductionStatus::Waiting
                && record.step == Step::Visuals
                && !budget_paused,
            aspect_ratio: record.format.aspect_ratio,
            voiced: scenes.iter().map(|scene| scene.duration).sum(),
            scenes,
        }))
    }

    /// Approves the whole set of Coded Scenes: the Render step starts.
    pub async fn approve_coded_scenes(
        &self,
        production: ProductionId,
    ) -> Result<(), CodedScenesGateError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT status, step, visual_source FROM productions WHERE id = $1 FOR UPDATE",
        )
        .bind(production.get())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CodedScenesGateError::ProductionNotFound)?;
        let status: String = row.try_get("status")?;
        let step: String = row.try_get("step")?;
        let source: String = row.try_get("visual_source")?;
        if status != ProductionStatus::Waiting.code()
            || step != Step::Visuals.slug()
            || source != "coded"
        {
            return Err(CodedScenesGateError::NotAtGate);
        }
        let revising: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM coded_scene_revisions r \
             JOIN scenes s ON s.id = r.scene_id \
             WHERE s.production_id = $1 AND r.outcome IS NULL)",
        )
        .bind(production.get())
        .fetch_one(&mut *tx)
        .await?;
        if revising {
            return Err(CodedScenesGateError::Revising);
        }
        pipeline::pass_gate(
            &mut tx,
            production,
            Gate::CodedScenes,
            "Coded Scenes disetujui",
            now,
        )
        .await?;
        tx.commit().await?;
        tracing::info!(production = production.get(), "Coded Scenes approved");
        Ok(())
    }
}
