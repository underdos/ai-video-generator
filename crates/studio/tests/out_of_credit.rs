//! Seam 1: a provider out of credit stops the Production as "Kredit habis"
//! (spec #54, US 23–25). The refusal is never retried automatically; the
//! failure names the provider, the active account, and the provider's
//! message; Telegram sends one `failed` notification; and Coba lagi, after
//! the Operator activates another account, goes on from the same Scene
//! without making finished Scenes again.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio_with};
use providers::keys::StandInKeyValidator;
use providers::stand_in::StandInImages;
use providers::telegram::{Chat, StandInTelegram};
use providers::{Cost, Provider, ProviderError, Providers};
use studio::{
    Capability, ChatLink, MasterKey, OutOfCredit, ProductionId, ProductionStatus, ProviderAccount,
    StartProduction, Step, StepState, Studio,
};

const IDEA: &str = "Penunggu Jembatan Ancol yang tak pernah pulang";
const LOCKED: &str = "fal.ai: 403 Forbidden: User is locked. Reason: Exhausted balance.";

/// Studio with stand-in images that pass `made` stills and then refuse
/// for lack of credit with the key of fal.ai account "Pribadi", the only
/// one, and a linked Telegram chat.
async fn setup(made: u32) -> (Harness, StandInImages, StandInTelegram) {
    let (harness, images, telegram, pribadi) = studio_with_pribadi().await;
    images.script().pass_next(made);
    images.script().fail_next(1, locked(&pribadi));
    (harness, images, telegram)
}

/// fal.ai's refusal of a call made with `account`'s key.
fn locked(account: &ProviderAccount) -> ProviderError {
    ProviderError::out_of_credit(Provider::Fal, LOCKED).on_account(Some(account.id))
}

/// Studio with stand-in images charging 3 cents a still, a fal.ai account
/// "Pribadi", and a linked Telegram chat.
async fn studio_with_pribadi() -> (Harness, StandInImages, StandInTelegram, ProviderAccount) {
    let images = StandInImages::new();
    images.script().charge(Cost::from_cents(3));
    let mut harness = studio_with(Providers {
        images: Arc::new(images.clone()),
        ..Providers::stand_ins()
    })
    .await;
    let telegram = StandInTelegram::new();
    harness.studio = harness
        .studio
        .clone()
        .with_master_key(MasterKey::generate())
        .with_key_validator(StandInKeyValidator::new())
        .with_telegram(Arc::new(telegram.clone()));
    let studio = &harness.studio;
    let pribadi = studio
        .add_provider_account(Provider::Fal, "Pribadi", "fal-pribadi-3f9a1c0d", None)
        .await
        .unwrap();
    let code = studio.telegram_link_code().await.unwrap().code;
    let chat = Chat {
        id: 51_234_567,
        private: true,
        name: "Rina Operator".into(),
    };
    assert_eq!(
        studio.link_telegram_chat(&chat, &code).await.unwrap(),
        ChatLink::Linked
    );
    (harness, images, telegram, pribadi)
}

async fn add_kantor(studio: &Studio) -> ProviderAccount {
    studio
        .add_provider_account(Provider::Fal, "Kantor", "fal-kantor-8b7d6e5f", None)
        .await
        .unwrap()
}

async fn start(studio: &Studio) -> ProductionId {
    let niche = short_niche(studio).await;
    studio
        .start_production(StartProduction {
            niche,
            idea: IDEA.into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap()
}

async fn image_charges(studio: &Studio, id: ProductionId) -> Vec<String> {
    studio
        .production_spending(id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.charge.capability == Capability::Image)
        .map(|entry| entry.charge.note)
        .collect()
}

#[tokio::test]
async fn out_of_credit_stops_the_production_at_once_naming_provider_and_account() {
    let (harness, images, telegram) = setup(1).await;
    let studio = &harness.studio;
    let id = start(studio).await;

    common::work_through_gates(studio, id).await;

    let stopped = studio.production(id).await.unwrap().unwrap();
    assert_eq!(stopped.status, ProductionStatus::Failed);
    assert_eq!(stopped.step, Step::Storyboard);
    // Refused once, never retried automatically.
    assert_eq!(images.script().calls(), 2);
    let scenes = studio.storyboard(id).await.unwrap().unwrap().scenes.len();
    assert_eq!(
        stopped.out_of_credit,
        Some(OutOfCredit {
            provider: Provider::Fal,
            account: Some("Pribadi".into()),
            message: "403 Forbidden: User is locked. Reason: Exhausted balance.".into(),
            scene: Some(2),
            scenes: u32::try_from(scenes).unwrap(),
        })
    );
    let reason = "Kredit habis · fal.ai, akun “Pribadi”: \
                  403 Forbidden: User is locked. Reason: Exhausted balance.";
    assert_eq!(stopped.error.as_deref(), Some(reason));
    let storyboard = stopped
        .steps
        .iter()
        .find(|progress| progress.step == Step::Storyboard)
        .unwrap();
    assert_eq!(storyboard.state, StepState::Failed);
    assert_eq!(storyboard.retries, 0);
    assert_eq!(storyboard.detail.as_deref(), Some(reason));
    let activity = studio.production_activity(id).await.unwrap();
    assert_eq!(activity[0].message, reason);

    studio.deliver_notifications().await.unwrap();
    studio.deliver_notifications().await.unwrap();
    let sent = telegram.sent();
    let failed: Vec<_> = sent
        .iter()
        .filter(|sent| sent.message.title.starts_with('⛔'))
        .collect();
    assert_eq!(failed.len(), 1, "{sent:#?}");
    assert_eq!(failed[0].message.title, "⛔ Kredit habis");
    assert_eq!(
        failed[0].message.lines[1],
        format!("“{IDEA}” · Storyboard ({reason})")
    );
}

#[tokio::test]
async fn retry_after_activating_another_account_goes_on_from_the_same_scene() {
    let (harness, images, _telegram) = setup(1).await;
    let studio = &harness.studio;
    let id = start(studio).await;
    common::work_through_gates(studio, id).await;
    assert_eq!(image_charges(studio, id).await.len(), 1);

    let kantor = add_kantor(studio).await;
    studio.activate_provider_account(kantor.id).await.unwrap();
    studio.retry_production(id).await.expect("retried");

    let retrying = studio.production(id).await.unwrap().unwrap();
    assert_eq!(retrying.out_of_credit, None);
    assert_eq!(retrying.error, None);

    common::work_through_gates(studio, id).await;
    let done = studio.production(id).await.unwrap().unwrap();
    assert_eq!(done.status, ProductionStatus::Done, "{:?}", done.error);
    let scenes = studio.storyboard(id).await.unwrap().unwrap().scenes.len();
    // Scene 1 was not drawn again: the retry asked for Scene 2 first.
    let requests = images.requests();
    assert_eq!(requests.len(), scenes + 1);
    assert_eq!(requests[1].prompt, requests[2].prompt);
    assert_ne!(requests[0].prompt, requests[2].prompt);
    let charges = image_charges(studio, id).await;
    assert_eq!(charges.len(), scenes);
    assert_eq!(charges[..2], ["Scene 1 · still", "Scene 2 · still"]);
}

#[tokio::test]
async fn out_of_credit_names_the_account_the_call_used_after_a_switch_mid_call() {
    let (harness, images, _telegram) = setup(1).await;
    let studio = &harness.studio;
    let id = start(studio).await;
    // Scene 2's call reads Pribadi's key; the Operator activates Kantor
    // before fal.ai's refusal comes back.
    let kantor = add_kantor(studio).await;
    studio.activate_provider_account(kantor.id).await.unwrap();

    common::work_through_gates(studio, id).await;

    assert_eq!(images.script().calls(), 2);
    let stopped = studio.production(id).await.unwrap().unwrap();
    assert_eq!(stopped.status, ProductionStatus::Failed);
    let stop = stopped.out_of_credit.expect("Kredit habis");
    assert_eq!(stop.account.as_deref(), Some("Pribadi"));
    assert_eq!(
        stopped.error.as_deref(),
        Some(
            "Kredit habis · fal.ai, akun “Pribadi”: \
             403 Forbidden: User is locked. Reason: Exhausted balance."
        )
    );
}

#[tokio::test]
async fn out_of_credit_while_regenerating_at_the_storyboard_gate_is_reported_there() {
    let (harness, images, telegram, pribadi) = studio_with_pribadi().await;
    let studio = &harness.studio;
    let id = start(studio).await;
    common::work_to_storyboard_gate(studio, id).await;
    let before = studio.storyboard(id).await.unwrap().unwrap();
    let target = before.scenes[1].clone();
    images.script().fail_next(1, locked(&pribadi));

    studio.regenerate_still(id, target.id, None).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let reason = "Kredit habis · fal.ai, akun “Pribadi”: \
                  403 Forbidden: User is locked. Reason: Exhausted balance.";
    let after = studio.storyboard(id).await.unwrap().unwrap();
    assert!(!after.scenes[1].regenerating);
    assert_eq!(after.scenes[1].still, target.still, "the old still stays");
    assert_eq!(after.scenes[1].regenerate_error.as_deref(), Some(reason));
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Storyboard),
        "still at the Storyboard Gate"
    );
    let activity = studio.production_activity(id).await.unwrap();
    assert!(activity[0].message.contains(reason), "{activity:?}");

    studio.deliver_notifications().await.unwrap();
    studio.deliver_notifications().await.unwrap();
    let sent = telegram.sent();
    let out_of_credit: Vec<_> = sent
        .iter()
        .filter(|sent| sent.message.title == "⛔ Kredit habis")
        .collect();
    assert_eq!(out_of_credit.len(), 1, "{sent:#?}");
    assert!(
        out_of_credit[0].message.lines[1].contains(reason),
        "{:?}",
        out_of_credit[0].message
    );

    // After switching account, the Operator regenerates again.
    let kantor = add_kantor(studio).await;
    studio.activate_provider_account(kantor.id).await.unwrap();
    studio.regenerate_still(id, target.id, None).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let again = studio.storyboard(id).await.unwrap().unwrap();
    assert_eq!(again.scenes[1].regenerate_error, None);
    assert_ne!(again.scenes[1].still, target.still, "a new still");
}

/// Google's Free Tier refusal as `providers::google` passes it on (spec
/// #64, US 22): Google's message recorded in production, then the hint.
const FREE_TIER: &str = "Google Gemini: 429 Too Many Requests: Rate limit exceeded for model \
                         gemini-3.1-flash-image (limit: 0 requests per day on Free Tier). \
                         Please upgrade your tier at https://ai.dev/rate-limit \
                         Upgrade tier Google di https://ai.dev/rate-limit (perlu billing aktif).";

#[tokio::test]
async fn the_google_free_tier_stops_the_production_without_retries_until_the_tier_is_upgraded() {
    let (harness, images, telegram, _fal) = studio_with_pribadi().await;
    let studio = &harness.studio;
    let google = studio
        .add_provider_account(Provider::Google, "Gratis", "AIzaSy-gratis-0123456789", None)
        .await
        .unwrap();
    images.script().pass_next(1);
    images.script().fail_next(
        1,
        ProviderError::out_of_credit(Provider::Google, FREE_TIER).on_account(Some(google.id)),
    );
    let id = start(studio).await;

    common::work_through_gates(studio, id).await;

    let stopped = studio.production(id).await.unwrap().unwrap();
    assert_eq!(stopped.status, ProductionStatus::Failed);
    // Refused once, never retried automatically.
    assert_eq!(images.script().calls(), 2);
    let message = FREE_TIER.strip_prefix("Google Gemini: ").unwrap();
    let reason = format!("Kredit habis · Google Gemini, akun “Gratis”: {message}");
    assert_eq!(stopped.error.as_deref(), Some(reason.as_str()));
    let stop = stopped.out_of_credit.expect("Kredit habis");
    assert_eq!(stop.provider, Provider::Google);
    assert_eq!(stop.message, message);
    let storyboard = stopped
        .steps
        .iter()
        .find(|progress| progress.step == Step::Storyboard)
        .unwrap();
    assert_eq!(storyboard.retries, 0);

    studio.deliver_notifications().await.unwrap();
    studio.deliver_notifications().await.unwrap();
    let sent = telegram.sent();
    let failed: Vec<_> = sent
        .iter()
        .filter(|sent| sent.message.title.starts_with('⛔'))
        .collect();
    assert_eq!(failed.len(), 1, "{sent:#?}");
    assert_eq!(failed[0].message.title, "⛔ Kredit habis");

    // The Operator upgrades the tier in AI Studio (same key), then Coba lagi.
    studio.retry_production(id).await.expect("retried");
    common::work_through_gates(studio, id).await;
    let done = studio.production(id).await.unwrap().unwrap();
    assert_eq!(done.status, ProductionStatus::Done, "{:?}", done.error);
    assert_eq!(done.out_of_credit, None);
}
