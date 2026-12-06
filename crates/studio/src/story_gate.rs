//! The Story Gate (US 42–50): what the Operator reviews once the writer
//! has written a Story, and how they answer: approve, edit inline, ask for
//! a revision with feedback, or reject.
//!
//! The writing and checking themselves are the pipeline's Story step
//! (`pipeline/story.rs`); a revision re-runs that step.

use providers::writer::{LineDraft, SceneDraft, StoryDraft, delivery_note};
use sqlx::{PgConnection, Row};

use crate::cast::{self, CastMember};
use crate::pipeline::{self, Gate, Step};
use crate::{
    Cost, Error, Format, Language, ProductionId, ProductionStatus, SceneId, StepState, Studio, Usd,
};

pub use providers::writer::FactualClaim;

/// Identifies a Line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LineId(i64);

impl LineId {
    pub fn get(self) -> i64 {
        self.0
    }
}

impl From<i64> for LineId {
    fn from(id: i64) -> Self {
        Self(id)
    }
}

/// Where the Story Gate of a Production stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoryGateState {
    /// The writer is writing or checking the Story.
    Writing,
    /// Waiting for the Operator's answer.
    Waiting,
    /// The writer is revising the Story with the Operator's feedback.
    Revising { revision: u32, feedback: String },
    /// Approved; the Production went on.
    Approved,
    /// Rejected; the Production ended there.
    Rejected,
    /// The Production failed at the Story step.
    Failed,
}

/// The Story as the Story Gate shows it, with its automatic checks.
#[derive(Debug, Clone, PartialEq)]
pub struct StoryReview {
    pub production: ProductionId,
    pub state: StoryGateState,
    pub idea: String,
    pub dry_run: bool,
    pub title: String,
    pub format: Format,
    pub language: Language,
    /// The Niche's Narrator voice, by name.
    pub narrator: Option<String>,
    /// Who speaks the Story's Lines, each with its voice.
    pub cast: Vec<CastMember>,
    pub scenes: Vec<SceneReview>,
    /// Spoken words in the Story.
    pub words: u32,
    /// How long the Story runs once voiced: the voiced length where Lines
    /// are voiced, else an estimate at the language's narration speed.
    pub duration_ms: u32,
    pub checks: StoryChecks,
    /// Revisions asked for so far, the one in progress included.
    pub revisions: u32,
    pub spent: Cost,
    pub video_budget: Usd,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneReview {
    pub id: SceneId,
    /// The Story Template beat it plays.
    pub beat: Option<String>,
    pub title: String,
    pub visual_description: String,
    /// Where the Scene starts and ends in the video.
    pub start_ms: u32,
    pub end_ms: u32,
    pub lines: Vec<LineReview>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineReview {
    pub id: LineId,
    /// `None` for the Narrator, else the Character's name.
    pub character: Option<String>,
    pub text: String,
    /// How to say the Line, as the writer or the Operator put it.
    pub delivery: Option<String>,
    /// Voiced or estimated length.
    pub duration_ms: u32,
}

/// The automatic checks shown at the Story Gate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryChecks {
    pub word_budget: WordBudgetCheck,
    pub story_template: StoryTemplateCheck,
    /// The language model's check of Content Rules and factual claims;
    /// `None` until it has run.
    pub content: Option<ContentCheck>,
}

/// The Story's words against the Word Budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WordBudgetCheck {
    pub words: u32,
    pub budget: u32,
}

impl WordBudgetCheck {
    /// Within ±10% of the budget, the margin the voiced duration may miss
    /// the target by.
    pub fn passed(self) -> bool {
        self.words.abs_diff(self.budget) * 10 <= self.budget
    }
}

/// The Story's Scenes against the Niche's Story Template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryTemplateCheck {
    /// Every beat of the template, in order, and whether a Scene plays it.
    pub beats: Vec<BeatCheck>,
    /// The Scenes play their beats in the template's order.
    pub in_order: bool,
}

impl StoryTemplateCheck {
    /// Every required beat is played, in order.
    pub fn passed(&self) -> bool {
        self.in_order && self.beats.iter().all(|beat| beat.present || beat.optional)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeatCheck {
    pub name: String,
    pub optional: bool,
    pub present: bool,
}

/// What the language model found when it re-checked the Story.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentCheck {
    /// Each breach of a Content Rule; empty when there is none.
    pub rule_violations: Vec<String>,
    pub factual_claims: Vec<FactualClaim>,
    /// The Operator edited the Story after the check ran.
    pub edited_after: bool,
}

/// The Operator's inline edits: every Scene of the Story in its new order,
/// each with its visual description and the text of each of its Lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryEdit {
    pub scenes: Vec<SceneEdit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneEdit {
    pub id: SceneId,
    pub visual_description: String,
    pub lines: Vec<LineEdit>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineEdit {
    pub id: LineId,
    pub text: String,
    /// The Line's delivery note; empty removes it. A changed note never
    /// re-voices the Line.
    pub delivery: String,
}

/// Why an answer at the Story Gate was not taken.
#[derive(Debug, thiserror::Error)]
pub enum StoryGateError {
    #[error("the Production does not exist")]
    NotFound,
    /// The Production is not waiting at the Story Gate (still writing,
    /// revising, already answered, or ended).
    #[error("the Production is not waiting at the Story Gate")]
    NotWaiting,
    /// No revision is in progress to cancel.
    #[error("no Story revision is in progress")]
    NotRevising,
    #[error("a revision needs feedback")]
    FeedbackMissing,
    /// The edit does not list exactly the Story's Scenes and Lines (the
    /// Story changed meanwhile, e.g. by a revision).
    #[error("the edit does not match the Story")]
    StoryChanged,
    #[error("a Line would be empty")]
    EmptyLine(LineId),
    #[error("a Scene's visual description would be empty")]
    EmptyVisualDescription(SceneId),
    #[error(transparent)]
    Studio(#[from] Error),
}

impl From<sqlx::Error> for StoryGateError {
    fn from(error: sqlx::Error) -> Self {
        Self::Studio(error.into())
    }
}

/// Spoken words in `text`.
pub(crate) fn word_count(text: &str) -> u32 {
    u32::try_from(text.split_whitespace().count()).unwrap_or(u32::MAX)
}

/// Scene count and spoken word count of the Story of `production`.
pub(crate) async fn summary(
    conn: &mut PgConnection,
    production: ProductionId,
) -> Result<(u32, u32), sqlx::Error> {
    let texts: Vec<String> = sqlx::query_scalar(
        "SELECT l.text FROM lines l JOIN scenes s ON s.id = l.scene_id \
         WHERE s.production_id = $1",
    )
    .bind(production.get())
    .fetch_all(&mut *conn)
    .await?;
    let scenes: i64 = sqlx::query_scalar("SELECT count(*) FROM scenes WHERE production_id = $1")
        .bind(production.get())
        .fetch_one(&mut *conn)
        .await?;
    let words = texts.iter().map(|text| word_count(text)).sum();
    Ok((u32::try_from(scenes).unwrap_or(0), words))
}

/// The note on the Story step: `4 Scene · 38 kata`.
pub(crate) fn summary_detail((scenes, words): (u32, u32)) -> String {
    format!("{scenes} Scene · {words} kata")
}

/// The saved Story of `production` as the writer's plain type.
pub(crate) async fn load_draft(
    conn: &mut PgConnection,
    production: ProductionId,
) -> Result<Option<StoryDraft>, sqlx::Error> {
    let Some(story) = sqlx::query("SELECT title, mood FROM stories WHERE production_id = $1")
        .bind(production.get())
        .fetch_optional(&mut *conn)
        .await?
    else {
        return Ok(None);
    };
    let mut scenes = Vec::new();
    for scene in scene_rows(conn, production).await? {
        let sound_effects = crate::sound_effects::drafts(conn, scene.id.get()).await?;
        scenes.push(SceneDraft {
            sound_effects,
            beat: scene.beat,
            title: scene.title,
            visual_description: scene.visual_description,
            lines: scene
                .lines
                .into_iter()
                .map(|line| LineDraft {
                    character: line.character,
                    text: line.text,
                    delivery: line.delivery,
                })
                .collect(),
        });
    }
    Ok(Some(StoryDraft {
        title: story.try_get("title")?,
        mood: story.try_get("mood")?,
        scenes,
    }))
}

/// Writes `story`'s Scenes and Lines for `production`, replacing any.
pub(crate) async fn replace_scenes(
    conn: &mut PgConnection,
    production: ProductionId,
    story: &StoryDraft,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM scenes WHERE production_id = $1")
        .bind(production.get())
        .execute(&mut *conn)
        .await?;
    for (position, scene) in (0i32..).zip(&story.scenes) {
        let scene_id: i64 = sqlx::query_scalar(
            "INSERT INTO scenes (production_id, position, beat, title, visual_description) \
             VALUES ($1, $2, $3, $4, $5) RETURNING id",
        )
        .bind(production.get())
        .bind(position)
        .bind(
            scene
                .beat
                .as_deref()
                .map(str::trim)
                .filter(|beat| !beat.is_empty()),
        )
        .bind(scene.title.trim())
        .bind(scene.visual_description.trim())
        .fetch_one(&mut *conn)
        .await?;
        let lines = scene
            .lines
            .iter()
            .filter(|line| !line.text.trim().is_empty());
        for (position, line) in (0i32..).zip(lines) {
            sqlx::query(
                "INSERT INTO lines (scene_id, position, character, text, delivery) \
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(scene_id)
            .bind(position)
            .bind(&line.character)
            .bind(line.text.trim())
            .bind(line.delivery.as_deref().and_then(delivery_note))
            .execute(&mut *conn)
            .await?;
        }
        crate::sound_effects::insert(conn, scene_id, &scene.sound_effects).await?;
    }
    Ok(())
}

struct SceneRow {
    id: SceneId,
    beat: Option<String>,
    title: String,
    visual_description: String,
    lines: Vec<LineRow>,
}

struct LineRow {
    id: LineId,
    character: Option<String>,
    text: String,
    delivery: Option<String>,
    duration_ms: Option<i32>,
}

async fn scene_rows(
    conn: &mut PgConnection,
    production: ProductionId,
) -> Result<Vec<SceneRow>, sqlx::Error> {
    let scenes = sqlx::query(
        "SELECT id, beat, title, visual_description FROM scenes \
         WHERE production_id = $1 ORDER BY position",
    )
    .bind(production.get())
    .fetch_all(&mut *conn)
    .await?;
    let lines = sqlx::query(
        "SELECT l.id, l.scene_id, l.character, l.text, l.delivery, l.duration_ms FROM lines l \
         JOIN scenes s ON s.id = l.scene_id WHERE s.production_id = $1 \
         ORDER BY l.scene_id, l.position",
    )
    .bind(production.get())
    .fetch_all(&mut *conn)
    .await?;
    let mut rows = Vec::with_capacity(scenes.len());
    for scene in scenes {
        let id: i64 = scene.try_get("id")?;
        let mut scene_lines = Vec::new();
        for line in lines
            .iter()
            .filter(|line| line.try_get::<i64, _>("scene_id").ok() == Some(id))
        {
            scene_lines.push(LineRow {
                id: LineId(line.try_get("id")?),
                character: line.try_get("character")?,
                text: line.try_get("text")?,
                delivery: line.try_get("delivery")?,
                duration_ms: line.try_get("duration_ms")?,
            });
        }
        rows.push(SceneRow {
            id: SceneId::from(id),
            beat: scene.try_get("beat")?,
            title: scene.try_get("title")?,
            visual_description: scene.try_get("visual_description")?,
            lines: scene_lines,
        });
    }
    Ok(rows)
}

impl Studio {
    /// The Story of the Production `id` as the Story Gate shows it, or
    /// `None` when there is no such Production or no Story yet.
    pub async fn story_review(&self, id: ProductionId) -> Result<Option<StoryReview>, Error> {
        let Some(production) = self.production(id).await? else {
            return Ok(None);
        };
        let mut conn = self.pool.acquire().await?;
        let Some(story) = sqlx::query(
            "SELECT title, rule_violations, factual_claims, checked_at, edited_after_check \
             FROM stories WHERE production_id = $1",
        )
        .bind(id.get())
        .fetch_optional(&mut *conn)
        .await?
        else {
            return Ok(None);
        };
        // The Production's Niche, with its own Narrator voice if it has one.
        let Some(niche) = self.production_record(id).await?.map(|record| record.niche) else {
            return Ok(None);
        };
        let language = niche.settings.language;
        let cast = cast::cast(&mut conn, id, &niche).await?;
        let ms_per_word = 60_000 / language.words_per_minute().max(1);

        let mut scenes = Vec::new();
        let mut at_ms = 0u32;
        let mut words = 0u32;
        for scene in scene_rows(&mut conn, id).await? {
            let start_ms = at_ms;
            let lines: Vec<LineReview> = scene
                .lines
                .into_iter()
                .map(|line| {
                    let line_words = word_count(&line.text);
                    words += line_words;
                    let duration_ms = line
                        .duration_ms
                        .and_then(|ms| u32::try_from(ms).ok())
                        .unwrap_or(line_words * ms_per_word);
                    LineReview {
                        id: line.id,
                        character: line.character,
                        text: line.text,
                        delivery: line.delivery,
                        duration_ms,
                    }
                })
                .collect();
            at_ms += lines.iter().map(|line| line.duration_ms).sum::<u32>();
            scenes.push(SceneReview {
                id: scene.id,
                beat: scene.beat,
                title: scene.title,
                visual_description: scene.visual_description,
                start_ms,
                end_ms: at_ms,
                lines,
            });
        }

        let template = &niche.settings.story_template;
        let beat_index = |name: &str| {
            template
                .iter()
                .position(|beat| beat.name.trim().eq_ignore_ascii_case(name.trim()))
        };
        let played: Vec<usize> = scenes
            .iter()
            .filter_map(|scene| scene.beat.as_deref().and_then(beat_index))
            .collect();
        let story_template = StoryTemplateCheck {
            beats: template
                .iter()
                .enumerate()
                .map(|(index, beat)| BeatCheck {
                    name: beat.name.clone(),
                    optional: beat.optional,
                    present: played.contains(&index),
                })
                .collect(),
            in_order: played.windows(2).all(|pair| pair[0] <= pair[1]),
        };
        let checked_at: Option<time::OffsetDateTime> = story.try_get("checked_at")?;
        let content = match checked_at {
            Some(_) => {
                let claims: Option<serde_json::Value> = story.try_get("factual_claims")?;
                Some(ContentCheck {
                    rule_violations: story
                        .try_get::<Option<Vec<String>>, _>("rule_violations")?
                        .unwrap_or_default(),
                    factual_claims: claims.as_ref().map(claims_from_json).unwrap_or_default(),
                    edited_after: story.try_get("edited_after_check")?,
                })
            }
            None => None,
        };

        let revisions: i64 =
            sqlx::query_scalar("SELECT count(*) FROM story_revisions WHERE production_id = $1")
                .bind(id.get())
                .fetch_one(&mut *conn)
                .await?;
        let pending = sqlx::query(
            "SELECT number, feedback FROM story_revisions \
             WHERE production_id = $1 AND state = 'pending'",
        )
        .bind(id.get())
        .fetch_optional(&mut *conn)
        .await?;
        let state = match (&pending, production.status, production.step) {
            (_, ProductionStatus::Rejected, _) => StoryGateState::Rejected,
            (Some(revision), _, Step::Story) => StoryGateState::Revising {
                revision: u32::try_from(revision.try_get::<i32, _>("number")?).unwrap_or(0),
                feedback: revision.try_get("feedback")?,
            },
            (_, ProductionStatus::Waiting, Step::Story) => StoryGateState::Waiting,
            (_, ProductionStatus::Failed, Step::Story) => StoryGateState::Failed,
            (_, _, Step::Idea | Step::Story) => StoryGateState::Writing,
            _ => StoryGateState::Approved,
        };

        Ok(Some(StoryReview {
            production: id,
            state,
            idea: production.idea,
            dry_run: production.dry_run,
            title: story.try_get("title")?,
            format: production.format,
            language,
            narrator: niche.style.narrator_voice.map(|voice| voice.name),
            cast,
            scenes,
            words,
            duration_ms: at_ms,
            checks: StoryChecks {
                word_budget: WordBudgetCheck {
                    words,
                    budget: production.format.word_budget(language),
                },
                story_template,
                content,
            },
            revisions: u32::try_from(revisions).unwrap_or(0),
            spent: production.spent,
            video_budget: production.video_budget,
        }))
    }

    /// Approves the Story: the Production goes on to voicing.
    pub async fn approve_story(&self, id: ProductionId) -> Result<(), StoryGateError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let waiting: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM productions WHERE id = $1 AND status = 'waiting' AND step = 'story' \
             FOR UPDATE",
        )
        .bind(id.get())
        .fetch_optional(&mut *tx)
        .await?;
        if waiting.is_none() {
            return Err(self.refusal(id).await);
        }
        pipeline::pass_gate(&mut tx, id, Gate::Story, "Story disetujui", now).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Rejects the Story: the Production ends here and spends nothing more.
    pub async fn reject_story(&self, id: ProductionId) -> Result<(), StoryGateError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE productions SET status = 'rejected', updated_at = $2, finished_at = $2 \
             WHERE id = $1 AND status = 'waiting' AND step = 'story'",
        )
        .bind(id.get())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(self.refusal(id).await);
        }
        pipeline::set_step_state(
            &mut tx,
            id,
            Step::Story,
            StepState::Failed,
            Some("Story ditolak"),
            now,
        )
        .await?;
        pipeline::log_event(
            &mut tx,
            id,
            Step::Story,
            "Story ditolak · Produksi dihentikan",
            now,
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Asks the writer to revise the Story with the Operator's `feedback`.
    /// The revised Story replaces this one and waits at the gate again.
    pub async fn request_story_revision(
        &self,
        id: ProductionId,
        feedback: &str,
    ) -> Result<(), StoryGateError> {
        let feedback = feedback.trim();
        if feedback.is_empty() {
            return Err(StoryGateError::FeedbackMissing);
        }
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query(
            "UPDATE productions SET status = 'queued', updated_at = $2 \
             WHERE id = $1 AND status = 'waiting' AND step = 'story'",
        )
        .bind(id.get())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(self.refusal(id).await);
        }
        let number: i32 = sqlx::query_scalar(
            "INSERT INTO story_revisions (production_id, number, feedback, state, requested_at) \
             SELECT $1, COALESCE(max(number), 0) + 1, $2, 'pending', $3 \
             FROM story_revisions WHERE production_id = $1 RETURNING number",
        )
        .bind(id.get())
        .bind(feedback)
        .bind(now)
        .fetch_one(&mut *tx)
        .await?;
        let detail = format!("Revisi #{number}");
        pipeline::set_step_state(
            &mut tx,
            id,
            Step::Story,
            StepState::Running,
            Some(&detail),
            now,
        )
        .await?;
        let message = format!("Revisi #{number} diminta: “{feedback}”");
        pipeline::log_event(&mut tx, id, Step::Story, &message, now).await?;
        pipeline::admit(&mut tx, now).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Withdraws the revision in progress: the Story stays as it was and
    /// waits at the gate again. A revision the writer already finished is
    /// paid for but not used.
    pub async fn cancel_story_revision(&self, id: ProductionId) -> Result<(), StoryGateError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let cancelled: Option<i32> = sqlx::query_scalar(
            "UPDATE story_revisions SET state = 'cancelled', finished_at = $2 \
             WHERE production_id = $1 AND state = 'pending' RETURNING number",
        )
        .bind(id.get())
        .bind(now)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(number) = cancelled else {
            return Err(match self.production(id).await? {
                Some(_) => StoryGateError::NotRevising,
                None => StoryGateError::NotFound,
            });
        };
        sqlx::query(
            "UPDATE productions SET status = 'waiting', updated_at = $2 \
             WHERE id = $1 AND step = 'story' AND status IN ('queued', 'running')",
        )
        .bind(id.get())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        let detail = summary_detail(summary(&mut tx, id).await?);
        pipeline::set_step_state(
            &mut tx,
            id,
            Step::Story,
            StepState::Waiting,
            Some(&detail),
            now,
        )
        .await?;
        let message = format!("Revisi #{number} dibatalkan");
        pipeline::log_event(&mut tx, id, Step::Story, &message, now).await?;
        // A revision that was running gives its place back.
        pipeline::admit(&mut tx, now).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Saves the Operator's inline edits: Line text and delivery notes,
    /// Scene visual descriptions, and Scene order. Nothing here clears a
    /// Line's voice.
    pub async fn edit_story(
        &self,
        id: ProductionId,
        edit: StoryEdit,
    ) -> Result<(), StoryGateError> {
        for scene in &edit.scenes {
            if scene.visual_description.trim().is_empty() {
                return Err(StoryGateError::EmptyVisualDescription(scene.id));
            }
            if let Some(line) = scene.lines.iter().find(|line| line.text.trim().is_empty()) {
                return Err(StoryGateError::EmptyLine(line.id));
            }
        }
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        let waiting: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM productions WHERE id = $1 AND status = 'waiting' AND step = 'story' \
             FOR UPDATE",
        )
        .bind(id.get())
        .fetch_optional(&mut *tx)
        .await?;
        if waiting.is_none() {
            return Err(self.refusal(id).await);
        }

        // The edit must list exactly the Story's Scenes, each with exactly
        // its own Lines.
        let current = scene_rows(&mut tx, id).await?;
        let mut expected: Vec<(SceneId, Vec<LineId>)> = current
            .iter()
            .map(|scene| {
                let mut lines: Vec<LineId> = scene.lines.iter().map(|line| line.id).collect();
                lines.sort();
                (scene.id, lines)
            })
            .collect();
        let mut given: Vec<(SceneId, Vec<LineId>)> = edit
            .scenes
            .iter()
            .map(|scene| {
                let mut lines: Vec<LineId> = scene.lines.iter().map(|line| line.id).collect();
                lines.sort();
                (scene.id, lines)
            })
            .collect();
        expected.sort();
        given.sort();
        if expected != given {
            return Err(StoryGateError::StoryChanged);
        }

        sqlx::query("SET CONSTRAINTS ALL DEFERRED")
            .execute(&mut *tx)
            .await?;
        for (position, scene) in (0i32..).zip(&edit.scenes) {
            sqlx::query("UPDATE scenes SET position = $2, visual_description = $3 WHERE id = $1")
                .bind(scene.id.get())
                .bind(position)
                .bind(scene.visual_description.trim())
                .execute(&mut *tx)
                .await?;
            for line in &scene.lines {
                sqlx::query("UPDATE lines SET text = $2, delivery = $3 WHERE id = $1")
                    .bind(line.id.get())
                    .bind(line.text.trim())
                    .bind(delivery_note(&line.delivery))
                    .execute(&mut *tx)
                    .await?;
            }
        }
        sqlx::query(
            "UPDATE stories SET updated_at = $2, \
             edited_after_check = (checked_at IS NOT NULL) WHERE production_id = $1",
        )
        .bind(id.get())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        let detail = summary_detail(summary(&mut tx, id).await?);
        pipeline::set_step_state(
            &mut tx,
            id,
            Step::Story,
            StepState::Waiting,
            Some(&detail),
            now,
        )
        .await?;
        pipeline::log_event(&mut tx, id, Step::Story, "Story diedit", now).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Why the Production `id` cannot be answered at the Story Gate.
    async fn refusal(&self, id: ProductionId) -> StoryGateError {
        match self.production(id).await {
            Ok(Some(_)) => StoryGateError::NotWaiting,
            Ok(None) => StoryGateError::NotFound,
            Err(error) => StoryGateError::Studio(error),
        }
    }
}

pub(crate) fn claims_to_json(claims: &[FactualClaim]) -> serde_json::Value {
    serde_json::Value::Array(
        claims
            .iter()
            .map(|claim| serde_json::json!({ "claim": claim.claim, "supported": claim.supported }))
            .collect(),
    )
}

pub(crate) fn claims_from_json(value: &serde_json::Value) -> Vec<FactualClaim> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|claim| {
            Some(FactualClaim {
                claim: claim.get("claim")?.as_str()?.to_owned(),
                supported: claim.get("supported")?.as_bool()?,
            })
        })
        .collect()
}
