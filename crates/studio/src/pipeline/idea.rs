//! Step 1, idea selection. A Production of the Operator's own Idea has it
//! from the start and moves on. A Production started from research runs
//! trend research here (US 23–27): every trend source in turn, then the
//! writer turns their signals into scored Ideas, those below the Niche's
//! Novelty threshold are discarded, and the best five wait at the Idea Gate.
//!
//! Each stage records its result before the next one starts, so a retried
//! run never asks (or pays) a source twice.

use providers::research::{IdeaBrief, IdeaDraft, TrendBrief, TrendSignal, TrendSourceKind};
use providers::{Capability, ProviderError};
use serde_json::json;
use sqlx::{PgConnection, Row};
use time::OffsetDateTime;

use super::gates::{self, Gate};
use super::{StepContext, StepError, StepOutcome, set_step_state};
use crate::Provider;
use crate::{Language, ProductionId, StepState};

/// How many Ideas a research run offers at the Idea Gate.
const IDEAS_PER_RESEARCH: usize = 5;
/// How many Ideas the writer proposes, so that five remain after the
/// Novelty threshold.
const IDEA_CANDIDATES: u32 = 8;
/// What counts as trending now: the last week.
const TREND_WINDOW: time::Duration = time::Duration::days(7);
/// How many of the Niche's past videos Novelty is judged against.
const PAST_VIDEOS: i64 = 50;

/// Where a research run is, as `idea_research.stage` records it.
pub(crate) const STAGE_SCORING: &str = "scoring";
pub(crate) const STAGE_COMPOSING: &str = "composing";
pub(crate) const STAGE_DONE: &str = "done";

pub(super) async fn run(ctx: &StepContext<'_>) -> Result<StepOutcome, StepError> {
    if ctx.production.has_idea {
        // An Idea researched for another Production came from the backlog.
        let from_backlog: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM productions p JOIN ideas i ON i.id = p.idea_id \
             WHERE p.id = $1 AND i.production_id <> p.id)",
        )
        .bind(ctx.production.id.get())
        .fetch_one(ctx.pool())
        .await?;
        ctx.log(format!("Idea dipilih: {}", ctx.production.idea))
            .await?;
        return Ok(StepOutcome::Advance {
            detail: if from_backlog {
                "Cadangan Ide"
            } else {
                "Manual"
            }
            .into(),
        });
    }
    let row = sqlx::query(
        "SELECT round, guidance, finished_at FROM idea_research \
         WHERE production_id = $1 ORDER BY round DESC LIMIT 1",
    )
    .bind(ctx.production.id.get())
    .fetch_optional(ctx.pool())
    .await?
    .ok_or_else(|| crate::Error::Internal("the Production has no research run".into()))?;
    let round: i32 = row.try_get("round")?;
    let guidance: Option<String> = row.try_get("guidance")?;
    let finished_at: Option<OffsetDateTime> = row.try_get("finished_at")?;
    let finished_at = match finished_at {
        Some(at) => at,
        None => research(ctx, round, guidance).await?,
    };
    let offered: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ideas WHERE production_id = $1 AND research_round = $2 \
         AND state = 'proposed'",
    )
    .bind(ctx.production.id.get())
    .bind(round)
    .fetch_one(ctx.pool())
    .await?;
    let detail = format!(
        "{offered} Idea · riset {:02}:{:02}",
        finished_at.hour(),
        finished_at.minute()
    );
    gates::review(ctx, Gate::Idea, detail).await
}

/// Autopilot at the Idea Gate (US 41): chooses the top-scored Idea of the
/// latest research run as the Production's Idea; the others stay proposed
/// for the Idea Backlog. `false` when the run kept no Idea, so the gate
/// waits for the Operator after all.
pub(super) async fn choose_top_idea(
    ctx: &StepContext<'_>,
    gate_label: &str,
) -> Result<bool, StepError> {
    let production = ctx.production.id;
    let mut tx = ctx.begin().await?;
    let rows = sqlx::query(
        "SELECT id, text, trend_score, niche_fit_score, novelty_score FROM ideas \
         WHERE production_id = $1 AND state = 'proposed' AND research_round = \
         (SELECT MAX(round) FROM idea_research WHERE production_id = $1) ORDER BY id",
    )
    .bind(production.get())
    .fetch_all(&mut *tx)
    .await?;
    let mut top: Option<(u8, i64, String)> = None;
    for row in &rows {
        let score = |column: &str| -> Result<u8, sqlx::Error> {
            let score: Option<i16> = row.try_get(column)?;
            Ok(u8::try_from(score.unwrap_or(0)).unwrap_or(0))
        };
        let score = total_score(
            score("trend_score")?,
            score("niche_fit_score")?,
            score("novelty_score")?,
        );
        // Ties go to the Idea listed first.
        if top.as_ref().is_none_or(|(best, _, _)| score > *best) {
            top = Some((score, row.try_get("id")?, row.try_get("text")?));
        }
    }
    let Some((_, idea, title)) = top else {
        drop(tx);
        ctx.log(format!(
            "Autopilot menahan {gate_label}: tidak ada Idea yang bisa dipilih"
        ))
        .await?;
        return Ok(false);
    };
    sqlx::query("UPDATE ideas SET state = 'chosen' WHERE id = $1")
        .bind(idea)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE productions SET idea_id = $2 WHERE id = $1")
        .bind(production.get())
        .bind(idea)
        .execute(&mut *tx)
        .await?;
    crate::idea_backlog::shelve_unchosen(&mut tx, production, ctx.now()).await?;
    let message = format!("{gate_label} lolos otomatis (Autopilot) · Idea dipilih: {title}");
    super::log_event(&mut tx, production, ctx.step, &message, ctx.now()).await?;
    tx.commit().await?;
    Ok(true)
}

/// Starts research run number one more than the last of `production`
/// (the first when there is none), with the Operator's `guidance`.
pub(crate) async fn begin_research(
    tx: &mut PgConnection,
    production: ProductionId,
    guidance: Option<&str>,
    now: OffsetDateTime,
) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO idea_research (production_id, round, guidance, started_at) \
         VALUES ($1, COALESCE((SELECT MAX(round) FROM idea_research WHERE production_id = $1), \
         0) + 1, $2, $3) RETURNING round",
    )
    .bind(production.get())
    .bind(guidance)
    .bind(now)
    .fetch_one(tx)
    .await
}

/// The total score of an Idea: the mean of its three scores, rounded.
pub(crate) fn total_score(trend: u8, niche_fit: u8, novelty: u8) -> u8 {
    let sum = u32::from(trend) + u32::from(niche_fit) + u32::from(novelty);
    u8::try_from((sum + 1) / 3).unwrap_or(u8::MAX)
}

/// `Web search`, `YouTube`: a source as the activity log names it.
pub(crate) fn source_label(kind: TrendSourceKind) -> &'static str {
    match kind {
        TrendSourceKind::WebSearch => "Web search",
        TrendSourceKind::YouTube => "YouTube",
    }
}

/// The provider a trend source calls.
fn source_provider(kind: TrendSourceKind) -> Provider {
    match kind {
        TrendSourceKind::WebSearch => Provider::Anthropic,
        TrendSourceKind::YouTube => Provider::YouTube,
    }
}

/// Runs research run `round` to the end and returns when it finished.
async fn research(
    ctx: &StepContext<'_>,
    round: i32,
    guidance: Option<String>,
) -> Result<OffsetDateTime, StepError> {
    let production = ctx.production.id;
    let settings = &ctx.production.niche.settings;
    let brief = TrendBrief {
        content_direction: settings.content_direction.clone(),
        language: settings.language.code().to_owned(),
        region: match settings.language {
            Language::Indonesian => "ID",
            Language::English => "US",
        }
        .to_owned(),
        guidance: guidance.clone(),
        avoid: settings.avoid_list.clone(),
        since: rfc3339(ctx.now() - TREND_WINDOW),
    };

    // A run that no source answered failed the Production. Running it again
    // (the Operator retried, typically after saving a key) asks every source
    // afresh instead of replaying the recorded failures. While any source
    // has answered, failed sources stay skipped so nothing is paid twice.
    sqlx::query(
        "DELETE FROM research_sources \
         WHERE production_id = $1 AND round = $2 AND error IS NOT NULL \
         AND NOT EXISTS (SELECT 1 FROM research_sources \
             WHERE production_id = $1 AND round = $2 AND error IS NULL)",
    )
    .bind(production.get())
    .bind(round)
    .execute(ctx.pool())
    .await?;

    for source in &ctx.providers().trends {
        let kind = source.kind();
        let asked: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM research_sources \
             WHERE production_id = $1 AND round = $2 AND source = $3)",
        )
        .bind(production.get())
        .bind(round)
        .bind(kind.slug())
        .fetch_one(ctx.pool())
        .await?;
        if asked {
            continue;
        }
        progress(
            ctx,
            round,
            kind.slug(),
            &format!("Riset · {}", source_label(kind)),
        )
        .await?;
        let paid = ctx.paid(source_provider(kind)).await?;
        let gathered = source.gather(&brief).await;
        drop(paid);
        match gathered {
            Ok(billed) => {
                let signals: Vec<serde_json::Value> =
                    billed.value.signals.iter().map(signal_json).collect();
                let mut tx = ctx.begin().await?;
                sqlx::query(
                    "INSERT INTO research_sources (production_id, round, source, signals, \
                     sources_read, recorded_at) VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(production.get())
                .bind(round)
                .bind(kind.slug())
                .bind(serde_json::Value::Array(signals))
                .bind(i32::try_from(billed.value.sources_read).unwrap_or(i32::MAX))
                .bind(ctx.now())
                .execute(&mut *tx)
                .await?;
                let note = format!("Riset tren · {}", source_label(kind));
                ctx.charge(&mut tx, Capability::Research, &billed, note)
                    .await?;
                tx.commit().await?;
                ctx.log(format!(
                    "{} · {} sumber dibaca",
                    source_label(kind),
                    billed.value.sources_read
                ))
                .await?;
            }
            Err(error) if error.retryable => return Err(error.into()),
            Err(error) => {
                sqlx::query(
                    "INSERT INTO research_sources (production_id, round, source, error, \
                     recorded_at) VALUES ($1, $2, $3, $4, $5)",
                )
                .bind(production.get())
                .bind(round)
                .bind(kind.slug())
                .bind(&error.message)
                .bind(ctx.now())
                .execute(ctx.pool())
                .await?;
                ctx.log(format!(
                    "{} dilewati: {}",
                    source_label(kind),
                    error.message
                ))
                .await?;
            }
        }
    }

    let found = sqlx::query(
        "SELECT signals, error FROM research_sources \
         WHERE production_id = $1 AND round = $2 ORDER BY recorded_at, source",
    )
    .bind(production.get())
    .bind(round)
    .fetch_all(ctx.pool())
    .await?;
    let mut signals: Vec<TrendSignal> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut answered = false;
    for row in &found {
        match row.try_get::<Option<String>, _>("error")? {
            Some(error) => errors.push(error),
            None => {
                answered = true;
                let list: serde_json::Value = row.try_get("signals")?;
                signals.extend(
                    list.as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(signal_from_json),
                );
            }
        }
    }
    if !answered {
        let why = if errors.is_empty() {
            "no trend source is available".to_owned()
        } else {
            errors.join("; ")
        };
        return Err(ProviderError::fatal(format!("Riset tren gagal: {why}")).into());
    }

    let past_videos: Vec<String> = sqlx::query_scalar(
        "SELECT i.text FROM productions p JOIN ideas i ON i.id = p.idea_id \
         WHERE p.niche_id = $1 AND p.id <> $2 AND p.status NOT IN ('rejected', 'cancelled') \
         ORDER BY p.id DESC LIMIT $3",
    )
    .bind(ctx.production.niche.id.get())
    .bind(production.get())
    .bind(PAST_VIDEOS)
    .fetch_all(ctx.pool())
    .await?;
    let rejected: Vec<String> = sqlx::query_scalar(
        "SELECT text FROM ideas WHERE production_id = $1 AND state = 'rejected' ORDER BY id",
    )
    .bind(production.get())
    .fetch_all(ctx.pool())
    .await?;
    sqlx::query(
        "UPDATE idea_research SET past_videos = $3 WHERE production_id = $1 AND round = $2",
    )
    .bind(production.get())
    .bind(round)
    .bind(i32::try_from(past_videos.len()).unwrap_or(i32::MAX))
    .execute(ctx.pool())
    .await?;
    progress(ctx, round, STAGE_SCORING, "Riset · menilai Idea").await?;
    let brief = IdeaBrief {
        content_direction: settings.content_direction.clone(),
        language: settings.language.code().to_owned(),
        avoid: settings.avoid_list.clone(),
        signals,
        past_videos,
        rejected,
        guidance,
        count: IDEA_CANDIDATES,
    };
    let billed = ctx
        .paid(Provider::Anthropic)
        .await?
        .writer
        .propose_ideas(&brief)
        .await?;

    progress(ctx, round, STAGE_COMPOSING, "Riset · menyusun Idea").await?;
    let threshold = ctx.production.niche.review_gates.novelty_threshold;
    let (mut kept, dropped): (Vec<&IdeaDraft>, Vec<&IdeaDraft>) = billed
        .value
        .iter()
        .partition(|idea| idea.novelty >= threshold);
    kept.sort_by_key(|idea| {
        std::cmp::Reverse(total_score(idea.trend, idea.niche_fit, idea.novelty))
    });
    kept.truncate(IDEAS_PER_RESEARCH);

    let now = ctx.now();
    let mut tx = ctx.begin().await?;
    for idea in &kept {
        insert_idea(&mut tx, ctx, round, idea, now).await?;
    }
    ctx.charge(
        &mut tx,
        Capability::Writing,
        &billed,
        "Idea dari riset tren",
    )
    .await?;
    sqlx::query(
        "UPDATE idea_research SET stage = $3, discarded = $4, finished_at = $5 \
         WHERE production_id = $1 AND round = $2",
    )
    .bind(production.get())
    .bind(round)
    .bind(STAGE_DONE)
    .bind(i32::try_from(dropped.len()).unwrap_or(i32::MAX))
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut message = format!("{} Idea dari riset tren", kept.len());
    if !dropped.is_empty() {
        message.push_str(&format!(
            " · {} dibuang karena Novelty di bawah {threshold}",
            dropped.len()
        ));
    }
    ctx.log(message).await?;
    Ok(now)
}

/// Records where research run `round` is, and shows it on the step.
async fn progress(
    ctx: &StepContext<'_>,
    round: i32,
    stage: &str,
    detail: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = ctx.begin().await?;
    sqlx::query("UPDATE idea_research SET stage = $3 WHERE production_id = $1 AND round = $2")
        .bind(ctx.production.id.get())
        .bind(round)
        .bind(stage)
        .execute(&mut *tx)
        .await?;
    set_step_state(
        &mut tx,
        ctx.production.id,
        ctx.step,
        StepState::Running,
        Some(detail),
        ctx.now(),
    )
    .await?;
    tx.commit().await
}

async fn insert_idea(
    tx: &mut PgConnection,
    ctx: &StepContext<'_>,
    round: i32,
    idea: &IdeaDraft,
    now: OffsetDateTime,
) -> Result<(), sqlx::Error> {
    let evidence: Vec<serde_json::Value> = idea
        .evidence
        .iter()
        .map(|evidence| {
            json!({ "kind": evidence.kind.slug(), "text": evidence.text, "url": evidence.url })
        })
        .collect();
    sqlx::query(
        "INSERT INTO ideas (niche_id, text, origin, created_at, production_id, research_round, \
         angle, source_label, trend_score, niche_fit_score, novelty_score, evidence, reasoning, \
         state) VALUES ($1, $2, 'research', $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, \
         'proposed')",
    )
    .bind(ctx.production.niche.id.get())
    .bind(idea.title.trim())
    .bind(now)
    .bind(ctx.production.id.get())
    .bind(round)
    .bind(idea.angle.trim())
    .bind(idea.source_label.trim())
    .bind(i16::from(idea.trend.min(100)))
    .bind(i16::from(idea.niche_fit.min(100)))
    .bind(i16::from(idea.novelty.min(100)))
    .bind(serde_json::Value::Array(evidence))
    .bind(idea.reasoning.trim())
    .execute(tx)
    .await?;
    Ok(())
}

fn signal_json(signal: &TrendSignal) -> serde_json::Value {
    json!({
        "kind": signal.kind.slug(),
        "title": signal.title,
        "url": signal.url,
        "note": signal.note,
    })
}

fn signal_from_json(value: &serde_json::Value) -> Option<TrendSignal> {
    Some(TrendSignal {
        kind: providers::research::SignalKind::from_slug(value.get("kind")?.as_str()?)?,
        title: value.get("title")?.as_str()?.to_owned(),
        url: value
            .get("url")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        note: value
            .get("note")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
    })
}

/// `2026-11-25T06:00:00Z`
fn rfc3339(at: OffsetDateTime) -> String {
    let at = at.to_offset(time::UtcOffset::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    )
}

#[cfg(test)]
mod tests {
    use super::{rfc3339, total_score};

    #[test]
    fn the_total_score_is_the_rounded_mean_of_the_three() {
        assert_eq!(total_score(92, 88, 74), 85);
        assert_eq!(total_score(90, 90, 91), 90);
        assert_eq!(total_score(90, 91, 91), 91);
        assert_eq!(total_score(100, 100, 100), 100);
    }

    #[test]
    fn times_are_written_in_utc() {
        let at = time::Date::from_calendar_date(2026, time::Month::November, 25)
            .unwrap()
            .with_hms(13, 0, 0)
            .unwrap()
            .assume_offset(time::UtcOffset::from_hms(7, 0, 0).unwrap());
        assert_eq!(rfc3339(at), "2026-11-25T06:00:00Z");
    }
}
