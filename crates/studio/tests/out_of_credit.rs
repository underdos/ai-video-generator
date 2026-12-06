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
    Capability, ChatLink, MasterKey, OutOfCredit, ProductionId, ProductionStatus, StartProduction,
    Step, StepState, Studio,
};

const IDEA: &str = "Penunggu Jembatan Ancol yang tak pernah pulang";
const LOCKED: &str = "fal.ai: 403 Forbidden: User is locked. Reason: Exhausted balance.";

/// Studio with stand-in images that pass `made` stills and then refuse
/// for lack of credit, a fal.ai account "Pribadi", and a linked Telegram
/// chat.
async fn setup(made: u32) -> (Harness, StandInImages, StandInTelegram) {
    let images = StandInImages::new();
    images.script().charge(Cost::from_cents(3));
    images.script().pass_next(made);
    images
        .script()
        .fail_next(1, ProviderError::out_of_credit(Provider::Fal, LOCKED));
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
    studio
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
    (harness, images, telegram)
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

    let kantor = studio
        .add_provider_account(Provider::Fal, "Kantor", "fal-kantor-8b7d6e5f", None)
        .await
        .unwrap();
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
