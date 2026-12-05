//! Step 2, story writing: the writer turns the Idea into a Story of Scenes
//! and Lines, sized by the Word Budget and following the Story Template;
//! the Story is re-checked against the Content Rules; then it waits at the
//! Story Gate. A revision the Operator asks for there re-runs this step.

use providers::writer::{
    BeatBrief, CharacterBrief, StoryBrief, StoryCheckBrief, StoryDraft, StoryRevision,
};
use providers::{Billed, Capability, ProviderError};
use sqlx::Row;

use super::gates::{self, Gate};
use super::{StepContext, StepError, StepOutcome};
use crate::Provider;
use crate::cast;
use crate::story_gate::{self, claims_from_json, claims_to_json};

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    if has_story(ctx).await? {
        // Every pending revision; a new one may arrive while one is written.
        while let Some((number, feedback)) = pending_revision(ctx).await? {
            revise(ctx, number, feedback).await?;
        }
    } else {
        let billed = ctx
            .paid(Provider::Anthropic)
            .await?
            .writer
            .write_story(&brief(ctx, None).await?)
            .await?;
        usable(&billed.value)?;
        save(ctx, &billed).await?;
    }
    // New Characters get their voices before the gate shows the Cast.
    cast::cast_new_characters(
        ctx.studio,
        ctx.production.id,
        &ctx.production.niche,
        ctx.production.dry_run,
    )
    .await?;
    if !is_checked(ctx).await? {
        check(ctx).await?;
    }
    let mut conn = ctx.pool().acquire().await?;
    let detail =
        story_gate::summary_detail(story_gate::summary(&mut conn, ctx.production.id).await?);
    gates::review(ctx, Gate::Story, detail).await
}

/// Autopilot at the Story Gate: whether the checked Story passes the
/// Content Rules (no rule broken, every factual claim backed by Trend
/// Evidence). The activity log records the auto-approval, or why the gate
/// waits for the Operator after all.
pub(super) async fn passes_content_rules(
    ctx: &StepContext<'_>,
    gate_label: &str,
) -> Result<bool, StepError> {
    let row =
        sqlx::query("SELECT rule_violations, factual_claims FROM stories WHERE production_id = $1")
            .bind(ctx.production.id.get())
            .fetch_one(ctx.pool())
            .await?;
    let violations = row
        .try_get::<Option<Vec<String>>, _>("rule_violations")?
        .unwrap_or_default()
        .len();
    let unsupported = row
        .try_get::<Option<serde_json::Value>, _>("factual_claims")?
        .as_ref()
        .map(claims_from_json)
        .unwrap_or_default()
        .iter()
        .filter(|claim| !claim.supported)
        .count();
    let message = match (violations, unsupported) {
        (0, 0) => format!("{gate_label} lolos otomatis (Autopilot) · Content Rules terpenuhi"),
        (0, claims) => format!(
            "Autopilot menahan {gate_label}: {claims} klaim faktual tanpa Trend Evidence \
             (Content Rules)"
        ),
        (rules, _) => format!("Autopilot menahan {gate_label}: {rules} pelanggaran Content Rules"),
    };
    ctx.log(message).await?;
    Ok(violations == 0 && unsupported == 0)
}

async fn brief(
    ctx: &StepContext<'_>,
    revision: Option<StoryRevision>,
) -> Result<StoryBrief, crate::Error> {
    let settings = &ctx.production.niche.settings;
    let characters = ctx
        .studio
        .recurring_characters(ctx.production.niche.id)
        .await?
        .into_iter()
        .map(|character| CharacterBrief {
            name: character.name,
            look: character.look,
            role: character.role,
        })
        .collect();
    Ok(StoryBrief {
        idea: ctx.production.idea.clone(),
        content_direction: settings.content_direction.clone(),
        language: settings.language.code().to_owned(),
        duration_seconds: ctx.production.format.duration_seconds,
        word_budget: ctx.production.format.word_budget(settings.language),
        beats: settings
            .story_template
            .iter()
            .map(|beat| BeatBrief {
                name: beat.name.clone(),
                description: beat.description.clone(),
                optional: beat.optional,
            })
            .collect(),
        avoid: settings.avoid_list.clone(),
        characters,
        sound_effects: ctx.production.niche.sound_effects,
        revision,
    })
}

/// A Story the pipeline can produce: at least one Scene, each with Lines.
fn usable(story: &StoryDraft) -> Result<(), ProviderError> {
    let empty = story.scenes.is_empty()
        || story
            .scenes
            .iter()
            .any(|scene| scene.lines.iter().all(|line| line.text.trim().is_empty()));
    if empty {
        return Err(ProviderError::retryable(
            "the writer returned a Story with an empty Scene",
        ));
    }
    Ok(())
}

async fn has_story(ctx: &StepContext<'_>) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM stories WHERE production_id = $1)")
        .bind(ctx.production.id.get())
        .fetch_one(ctx.pool())
        .await
}

async fn is_checked(ctx: &StepContext<'_>) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM stories WHERE production_id = $1 \
         AND checked_at IS NOT NULL)",
    )
    .bind(ctx.production.id.get())
    .fetch_one(ctx.pool())
    .await
}

async fn save(ctx: &StepContext<'_>, billed: &Billed<StoryDraft>) -> Result<(), StepError> {
    let story = &billed.value;
    let mut tx = ctx.begin().await?;
    sqlx::query(
        "INSERT INTO stories (production_id, title, mood, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $4)",
    )
    .bind(ctx.production.id.get())
    .bind(story.title.trim())
    .bind(story.mood.trim())
    .bind(ctx.now())
    .execute(&mut *tx)
    .await?;
    story_gate::replace_scenes(&mut tx, ctx.production.id, story).await?;
    ctx.charge(&mut tx, Capability::Writing, billed, "Story")
        .await?;
    tx.commit().await?;
    ctx.log(format!(
        "Story ditulis: {} · {} Scene",
        story.title,
        story.scenes.len()
    ))
    .await?;
    Ok(())
}

async fn pending_revision(ctx: &StepContext<'_>) -> Result<Option<(i32, String)>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT number, feedback FROM story_revisions \
         WHERE production_id = $1 AND state = 'pending'",
    )
    .bind(ctx.production.id.get())
    .fetch_optional(ctx.pool())
    .await?;
    row.map(|row| Ok((row.try_get("number")?, row.try_get("feedback")?)))
        .transpose()
}

/// Revises the Story with the Operator's feedback. The revised Story
/// replaces the old one unless the Operator cancelled the revision
/// meanwhile; the call is charged either way.
async fn revise(ctx: &StepContext<'_>, number: i32, feedback: String) -> Result<(), StepError> {
    let mut conn = ctx.pool().acquire().await?;
    let previous = story_gate::load_draft(&mut conn, ctx.production.id)
        .await?
        .ok_or_else(|| crate::Error::Internal("a revision without a Story".into()))?;
    drop(conn);
    let revision = StoryRevision { previous, feedback };
    let billed = ctx
        .paid(Provider::Anthropic)
        .await?
        .writer
        .write_story(&brief(ctx, Some(revision)).await?)
        .await?;
    usable(&billed.value)?;

    let id = ctx.production.id;
    let now = ctx.now();
    let mut tx = ctx.begin().await?;
    let state: Option<String> = sqlx::query_scalar(
        "SELECT state FROM story_revisions WHERE production_id = $1 AND number = $2 FOR UPDATE",
    )
    .bind(id.get())
    .bind(number)
    .fetch_optional(&mut *tx)
    .await?;
    let used = state.as_deref() == Some("pending");
    if used {
        let story = &billed.value;
        story_gate::replace_scenes(&mut tx, id, story).await?;
        sqlx::query(
            "UPDATE stories SET title = $2, mood = $3, updated_at = $4, checked_at = NULL, \
             rule_violations = NULL, factual_claims = NULL, edited_after_check = false \
             WHERE production_id = $1",
        )
        .bind(id.get())
        .bind(story.title.trim())
        .bind(story.mood.trim())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE story_revisions SET state = 'done', finished_at = $3 \
             WHERE production_id = $1 AND number = $2",
        )
        .bind(id.get())
        .bind(number)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    }
    ctx.charge(
        &mut tx,
        Capability::Writing,
        &billed,
        format!("Revisi Story #{number}"),
    )
    .await?;
    tx.commit().await?;
    if used {
        ctx.log(format!("Story direvisi (revisi #{number})"))
            .await?;
    }
    Ok(())
}

/// Re-checks the Story against the Content Rules and lists its factual
/// claims; records the result with its cost.
async fn check(ctx: &StepContext<'_>) -> Result<(), StepError> {
    let mut conn = ctx.pool().acquire().await?;
    let story = story_gate::load_draft(&mut conn, ctx.production.id)
        .await?
        .ok_or_else(|| crate::Error::Internal("no Story to check".into()))?;
    drop(conn);
    let settings = &ctx.production.niche.settings;
    let brief = StoryCheckBrief {
        language: settings.language.code().to_owned(),
        story,
        avoid: settings.avoid_list.clone(),
        // A researched Idea's Trend Evidence; none for a manual Idea.
        evidence: ctx.production.evidence.clone(),
    };
    let billed = ctx
        .paid(Provider::Anthropic)
        .await?
        .writer
        .check_story(&brief)
        .await?;
    let found = &billed.value;
    let mut tx = ctx.begin().await?;
    sqlx::query(
        "UPDATE stories SET rule_violations = $2, factual_claims = $3, checked_at = $4, \
         edited_after_check = false WHERE production_id = $1",
    )
    .bind(ctx.production.id.get())
    .bind(&found.rule_violations)
    .bind(claims_to_json(&found.factual_claims))
    .bind(ctx.now())
    .execute(&mut *tx)
    .await?;
    ctx.charge(&mut tx, Capability::Writing, &billed, "Pemeriksaan Story")
        .await?;
    tx.commit().await?;
    let message = match found.rule_violations.len() {
        0 => "Story diperiksa: tidak ada pelanggaran Content Rules".to_owned(),
        n => format!("Story diperiksa: {n} pelanggaran Content Rules"),
    };
    ctx.log(message).await?;
    Ok(())
}
