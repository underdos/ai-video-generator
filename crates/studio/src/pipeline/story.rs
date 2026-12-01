//! Step 2, story writing: the writer turns the Idea into a Story of Scenes
//! and Lines, sized by the Word Budget, ending at the Story Gate.

use providers::writer::{BeatBrief, StoryBrief, StoryDraft};
use providers::{Capability, ProviderError};

use super::gates::{self, Gate};
use super::{StepContext, StepError, StepOutcome};

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    if !has_story(ctx).await? {
        let settings = &ctx.production.niche.settings;
        let brief = StoryBrief {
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
        };
        let billed = ctx.providers().writer.write_story(&brief).await?;
        check(&billed.value)?;
        save(ctx, &billed).await?;
    }
    let (scenes, words) = summary(ctx).await?;
    gates::review(ctx, Gate::Story, format!("{scenes} Scene · {words} kata")).await
}

/// A Story the pipeline can produce: at least one Scene, each with Lines.
fn check(story: &StoryDraft) -> Result<(), ProviderError> {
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

async fn save(
    ctx: &StepContext<'_>,
    billed: &providers::Billed<StoryDraft>,
) -> Result<(), StepError> {
    let story = &billed.value;
    let production = ctx.production.id.get();
    let now = ctx.now();
    let mut tx = ctx.begin().await?;
    sqlx::query(
        "INSERT INTO stories (production_id, title, mood, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $4)",
    )
    .bind(production)
    .bind(&story.title)
    .bind(&story.mood)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    for (position, scene) in (0i32..).zip(&story.scenes) {
        let scene_id: i64 = sqlx::query_scalar(
            "INSERT INTO scenes (production_id, position, visual_description) \
             VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(production)
        .bind(position)
        .bind(&scene.visual_description)
        .fetch_one(&mut *tx)
        .await?;
        let lines = scene
            .lines
            .iter()
            .filter(|line| !line.text.trim().is_empty());
        for (position, line) in (0i32..).zip(lines) {
            sqlx::query(
                "INSERT INTO lines (scene_id, position, character, text) VALUES ($1, $2, $3, $4)",
            )
            .bind(scene_id)
            .bind(position)
            .bind(&line.character)
            .bind(line.text.trim())
            .execute(&mut *tx)
            .await?;
        }
    }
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

/// Scene count and word count of the saved Story.
async fn summary(ctx: &StepContext<'_>) -> Result<(i64, usize), sqlx::Error> {
    let texts: Vec<String> = sqlx::query_scalar(
        "SELECT l.text FROM lines l JOIN scenes s ON s.id = l.scene_id \
         WHERE s.production_id = $1",
    )
    .bind(ctx.production.id.get())
    .fetch_all(ctx.pool())
    .await?;
    let scenes: i64 = sqlx::query_scalar("SELECT count(*) FROM scenes WHERE production_id = $1")
        .bind(ctx.production.id.get())
        .fetch_one(ctx.pool())
        .await?;
    let words = texts
        .iter()
        .map(|text| text.split_whitespace().count())
        .sum();
    Ok((scenes, words))
}
