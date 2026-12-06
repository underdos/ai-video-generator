//! Seam 1: Claude through the Operator's subscription (ADR-0007, US 6–10).
//! The backend choice and the subscription token in Settings → Claude; a
//! Production that hits the subscription's usage limit pauses until the
//! reset time and resumes by itself, with one Telegram notification; and
//! subscription calls are charged $0 with the CLI's estimate kept.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio, studio_with};
use providers::claude::{ClaudeBackend, TokenCheck};
use providers::stand_in::{StandInTokenChecker, StandInWriter};
use providers::telegram::{Chat, StandInTelegram};
use providers::{Cost, Provider, ProviderError, Providers};
use studio::{
    Capability, ChatLink, ClaudeTokenStatus, Clock, MasterKey, ProductionId, ProductionStatus,
    SaveClaudeTokenError, StartProduction, Step, StepState, Studio, Usd,
};

const TOKEN: &str = "sk-ant-oat01-Zq3vB7nM2kL9pX4tR8wY1cF6hJ0sD5gA2eU7iO3lK9mN4bV8xC1zQ8vZ";

async fn start(studio: &Studio) -> ProductionId {
    let niche = short_niche(studio).await;
    studio
        .start_production(StartProduction {
            niche,
            idea: "Jembatan yang runtuh tiga kali di malam yang sama".into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap()
}

async fn linked(mut harness: Harness) -> (Harness, StandInTelegram) {
    let telegram = StandInTelegram::new();
    harness.studio = harness
        .studio
        .clone()
        .with_telegram(Arc::new(telegram.clone()));
    let code = harness.studio.telegram_link_code().await.unwrap().code;
    let operator = Chat {
        id: 51_234_567,
        private: true,
        name: "Rina Operator".into(),
    };
    assert_eq!(
        harness
            .studio
            .link_telegram_chat(&operator, &code)
            .await
            .unwrap(),
        ChatLink::Linked
    );
    harness
        .studio
        .set_telegram_web_url("https://studio.example.com")
        .await
        .unwrap();
    (harness, telegram)
}

fn limit_titles(telegram: &StandInTelegram) -> usize {
    telegram
        .sent()
        .iter()
        .filter(|sent| sent.message.title.contains("Kuota Claude"))
        .count()
}

#[tokio::test]
async fn a_production_at_the_usage_limit_pauses_until_the_reset_and_resumes_by_itself() {
    let writer = StandInWriter::new();
    let providers = Providers {
        writer: Arc::new(writer.clone()),
        ..Providers::stand_ins()
    };
    let mut harness = studio_with(providers).await;
    with_checker(&mut harness, &StandInTokenChecker::new());
    let (harness, telegram) = linked(harness).await;
    let Harness { studio, clock, .. } = &harness;
    studio.save_claude_token(TOKEN).await.unwrap();
    let resets_at = clock.now() + time::Duration::hours(2);
    writer.script().fail_next(
        1,
        ProviderError::usage_limit(
            "Claude subscription usage limit reached: You've hit your session limit",
            resets_at,
        ),
    );
    let id = start(studio).await;

    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Running);
    assert_eq!(production.step, Step::Story);
    assert_eq!(production.claude_paused_until, Some(resets_at));
    let story = &production.steps[1];
    assert_eq!(story.state, StepState::Pending);
    assert_eq!(story.retries, 0, "the pause uses no retry");
    assert!(
        story
            .detail
            .as_deref()
            .is_some_and(|detail| detail.starts_with("Dijeda · kuota Claude, lanjut pukul ")),
        "{story:?}"
    );
    assert_eq!(production.error, None);
    let activity = studio.production_activity(id).await.unwrap();
    assert!(
        activity[0].message.contains("kuota langganan Claude"),
        "{activity:?}"
    );
    assert_eq!(
        studio.claude_settings().await.unwrap().status,
        ClaudeTokenStatus::LimitReached { until: resets_at }
    );

    studio.deliver_notifications().await.unwrap();
    assert_eq!(limit_titles(&telegram), 1);

    // Before the reset nothing runs, and no API key is tried.
    clock.advance(time::Duration::hours(1));
    studio.work_until_idle().await.unwrap();
    assert_eq!(writer.script().calls(), 1);
    assert_eq!(
        studio
            .production(id)
            .await
            .unwrap()
            .unwrap()
            .claude_paused_until,
        Some(resets_at)
    );

    // After it, the step runs again on its own.
    clock.advance(time::Duration::hours(1) + time::Duration::seconds(1));
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        production.status,
        ProductionStatus::Waiting,
        "at the Story Gate"
    );
    assert_eq!(production.step, Step::Story);
    assert_eq!(production.claude_paused_until, None);
    assert!(
        !production.steps[1]
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains("kuota"),
        "{:?}",
        production.steps[1]
    );
    studio.deliver_notifications().await.unwrap();
    assert_eq!(limit_titles(&telegram), 1, "notified once");
}

#[tokio::test]
async fn subscription_calls_count_zero_and_keep_the_cli_estimate() {
    let writer = StandInWriter::new();
    writer.script().bill_as(
        Provider::ClaudeSubscription,
        Some(Cost::from_micros(420_000)),
    );
    let providers = Providers {
        writer: Arc::new(writer.clone()),
        ..Providers::stand_ins()
    };
    let harness = studio_with(providers).await;
    let studio = &harness.studio;
    let id = start(studio).await;

    studio.work_until_idle().await.unwrap();

    let writing: Vec<_> = studio
        .production_spending(id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.charge.capability == Capability::Writing)
        .collect();
    assert!(!writing.is_empty());
    for entry in &writing {
        assert_eq!(entry.charge.provider, Provider::ClaudeSubscription);
        assert_eq!(entry.charge.cost, Cost::ZERO);
        assert_eq!(entry.charge.estimate, Some(Cost::from_micros(420_000)));
    }
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.spent, Cost::ZERO, "estimates are not spending");
    assert_eq!(studio.monthly_spending().await.unwrap().spent, Cost::ZERO);
    let settings = studio.claude_settings().await.unwrap();
    assert_eq!(
        settings.estimate_this_month,
        Cost::from_micros(420_000) * writing.len() as i64
    );
}

/// Puts this month's spending over a 1¢ Monthly Spending Limit.
async fn reach_spending_limit(harness: &Harness) {
    harness
        .studio
        .set_monthly_spending_limit(Usd::from_cents(1))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO spending (provider, capability, step, cost_micros, note, recorded_at) \
         VALUES ('fal', 'image', 'storyboard', 20000, 'earlier', $1)",
    )
    .bind(harness.clock.now())
    .execute(&harness.pool)
    .await
    .unwrap();
    assert!(harness.studio.monthly_spending().await.unwrap().reached);
}

#[tokio::test]
async fn the_monthly_spending_limit_does_not_hold_subscription_claude_steps() {
    let writer = StandInWriter::new();
    writer.script().bill_as(Provider::ClaudeSubscription, None);
    let harness = studio_with(Providers {
        writer: Arc::new(writer.clone()),
        ..Providers::stand_ins()
    })
    .await;
    let studio = &harness.studio;
    reach_spending_limit(&harness).await;

    let id = start(studio).await;
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Story),
        "the Story is written at $0 although the limit is reached"
    );
    assert!(writer.script().calls() > 0);

    // Voicing spends money: past the gate, the limit holds the Production.
    studio.approve_story(id).await.unwrap();
    studio.work_until_idle().await.unwrap();
    let held = studio.production(id).await.unwrap().unwrap();
    assert!(held.paused, "paused by the Monthly Spending Limit");
    assert_eq!(held.step, Step::Recording);
}

#[tokio::test]
async fn with_the_api_key_the_monthly_spending_limit_holds_claude_steps() {
    let writer = StandInWriter::new();
    let harness = studio_with(Providers {
        writer: Arc::new(writer.clone()),
        ..Providers::stand_ins()
    })
    .await;
    let studio = &harness.studio;
    studio
        .set_claude_backend(ClaudeBackend::ApiKey)
        .await
        .unwrap();
    reach_spending_limit(&harness).await;

    let id = start(studio).await;
    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert!(production.paused, "paused by the Monthly Spending Limit");
    assert_eq!(writer.script().calls(), 0, "no Story was written");
}

fn with_checker(harness: &mut Harness, checker: &StandInTokenChecker) {
    harness.studio = harness
        .studio
        .clone()
        .with_master_key(MasterKey::generate())
        .with_claude_token_checker(Arc::new(checker.clone()));
}

#[tokio::test]
async fn the_backend_defaults_to_the_subscription_and_can_be_switched() {
    let harness = studio().await;
    let studio = &harness.studio;
    let keys = studio.key_store();

    assert_eq!(
        studio.claude_settings().await.unwrap().backend,
        ClaudeBackend::Subscription
    );
    assert_eq!(
        keys.claude_backend().await.unwrap(),
        ClaudeBackend::Subscription
    );

    studio
        .set_claude_backend(ClaudeBackend::ApiKey)
        .await
        .unwrap();

    assert_eq!(
        studio.claude_settings().await.unwrap().backend,
        ClaudeBackend::ApiKey
    );
    assert_eq!(keys.claude_backend().await.unwrap(), ClaudeBackend::ApiKey);
}

#[tokio::test]
async fn a_subscription_token_is_tested_on_save_stored_encrypted_and_shown_masked() {
    let mut harness = studio().await;
    let checker = StandInTokenChecker::new();
    with_checker(&mut harness, &checker);
    let studio = &harness.studio;
    assert_eq!(studio.claude_settings().await.unwrap().token, None);
    assert_eq!(
        studio.claude_settings().await.unwrap().status,
        ClaudeTokenStatus::Missing
    );

    let settings = studio
        .save_claude_token(&format!("  {TOKEN}\n"))
        .await
        .unwrap();

    assert_eq!(checker.checked(), [TOKEN]);
    assert_eq!(settings.token.as_deref(), Some("••••••••Q8vZ"));
    assert_eq!(
        settings.status,
        ClaudeTokenStatus::Valid {
            checked_at: harness.clock.now()
        }
    );
    assert_eq!(
        studio
            .key_store()
            .api_key(Provider::ClaudeSubscription)
            .await
            .unwrap()
            .as_deref(),
        Some(TOKEN)
    );
}

#[tokio::test]
async fn a_rejected_token_is_not_saved_and_a_limited_one_shows_its_reset() {
    let mut harness = studio().await;
    let checker = StandInTokenChecker::new();
    with_checker(&mut harness, &checker);
    let studio = &harness.studio;

    checker.answer(TokenCheck::Rejected {
        reason: "Failed to authenticate. API Error: 401 OAuth access token is invalid.".into(),
    });
    assert!(matches!(
        studio.save_claude_token(TOKEN).await,
        Err(SaveClaudeTokenError::Rejected { reason }) if reason.contains("401")
    ));
    assert_eq!(studio.claude_settings().await.unwrap().token, None);

    checker.answer(TokenCheck::Unavailable {
        reason: "Claude (CLI) did not answer in time".into(),
    });
    assert!(matches!(
        studio.save_claude_token(TOKEN).await,
        Err(SaveClaudeTokenError::Unavailable { .. })
    ));
    assert!(matches!(
        studio.save_claude_token("   ").await,
        Err(SaveClaudeTokenError::Empty)
    ));

    let resets_at = harness.clock.now() + time::Duration::hours(3);
    checker.answer(TokenCheck::LimitReached { resets_at });
    let settings = studio.save_claude_token(TOKEN).await.unwrap();
    assert!(
        settings.token.is_some(),
        "the token works; only the quota is out"
    );
    assert_eq!(
        settings.status,
        ClaudeTokenStatus::LimitReached { until: resets_at }
    );

    harness.clock.advance(time::Duration::hours(3));
    assert!(matches!(
        studio.claude_settings().await.unwrap().status,
        ClaudeTokenStatus::Valid { .. }
    ));
}
