//! Seam 1: the language model per task (spec #64, US 14–21; ADR-0008).
//! Penulisan goes to Claude or to the active LLM Custom account as Settings
//! → Claude & LLM says when each step runs; Riset always goes to Claude.
//! LLM Custom calls are charged $0 with their tokens, a Claude usage limit
//! never pauses them, and the last LLM Custom account can't be deleted
//! while a task uses it.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio_with, work_through_gates};
use providers::keys::StandInKeyValidator;
use providers::language_models::{LanguageModels, Routes};
use providers::stand_in::{StandInSpeech, StandInTrends, StandInWriter};
use providers::{Cost, Provider, ProviderError, Providers, Tokens};
use studio::{
    Capability, Clock, CustomLlmFields, LanguageModel, LanguageModelError, LanguageTask, MasterKey,
    NicheId, ProductionId, ProductionStatus, ProviderAccount, ProviderAccountError,
    StartProduction, StartResearch, Step, Studio,
};

const IDEA: &str = "Jembatan yang runtuh tiga kali di malam yang sama";
const TOKENS: Tokens = Tokens {
    prompt: 1_830,
    completion: 412,
};

/// Studio with stand-in Claude and stand-in LLM Custom writers behind the
/// real router, which reads the Operator's choice from Studio.
struct Setup {
    harness: Harness,
    claude: StandInWriter,
    custom: StandInWriter,
    speech: StandInSpeech,
}

async fn setup() -> Setup {
    let claude = StandInWriter::new();
    let custom = StandInWriter::new();
    custom.script().bill_as(Provider::CustomLlm, None);
    custom.script().report_tokens(TOKENS);
    let speech = StandInSpeech::new();
    let mut harness = studio_with(Providers::stand_ins()).await;
    harness.studio = harness
        .studio
        .clone()
        .with_master_key(MasterKey::generate())
        .with_key_validator(StandInKeyValidator::new());
    let models = LanguageModels::new(harness.studio.key_store()).writing(Routes {
        claude: Arc::new(claude.clone()),
        custom_llm: Arc::new(custom.clone()),
    });
    harness.studio = harness.studio.clone().with_providers(Providers {
        writer: Arc::new(models),
        speech: Arc::new(speech.clone()),
        trends: vec![Arc::new(StandInTrends::web_search())],
        ..Providers::stand_ins()
    });
    Setup {
        harness,
        claude,
        custom,
        speech,
    }
}

impl Setup {
    fn studio(&self) -> &Studio {
        &self.harness.studio
    }

    async fn add_account(&self, label: &str) -> ProviderAccount {
        self.studio()
            .add_custom_llm_account(CustomLlmFields {
                label,
                base_url: "http://10.0.0.5:8000",
                model: "qwen3-32b",
                api_key: None,
            })
            .await
            .unwrap()
    }

    async fn writing_on(&self, model: LanguageModel) {
        self.studio()
            .set_language_model(LanguageTask::Writing, model)
            .await
            .unwrap();
    }

    async fn start(&self, niche: NicheId) -> ProductionId {
        self.studio()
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
}

#[tokio::test]
async fn both_tasks_default_to_claude_and_need_an_llm_custom_account_to_move() {
    let setup = setup().await;
    let studio = setup.studio();

    let settings = studio.claude_settings().await.unwrap();
    assert_eq!(settings.writer_model, LanguageModel::Claude);
    assert_eq!(settings.quality_model, LanguageModel::Claude);
    assert_eq!(settings.custom_llm, None);

    let refused = studio
        .set_language_model(LanguageTask::Writing, LanguageModel::CustomLlm)
        .await
        .unwrap_err();
    assert!(
        matches!(refused, LanguageModelError::NoCustomLlmAccount),
        "{refused:?}"
    );
    assert_eq!(
        studio.claude_settings().await.unwrap().writer_model,
        LanguageModel::Claude
    );

    setup.add_account("Server rumah").await;
    setup.writing_on(LanguageModel::CustomLlm).await;

    let settings = studio.claude_settings().await.unwrap();
    assert_eq!(settings.writer_model, LanguageModel::CustomLlm);
    assert_eq!(settings.quality_model, LanguageModel::Claude);
    let account = settings.custom_llm.expect("the active LLM Custom account");
    assert_eq!(account.label, "Server rumah");
    assert_eq!(account.model.as_deref(), Some("qwen3-32b"));
}

#[tokio::test]
async fn the_key_store_hands_adapters_the_active_llm_custom_account_and_the_choice() {
    let setup = setup().await;
    let account = setup.add_account("Server rumah").await;
    let keys = setup.studio().key_store();
    assert_eq!(
        keys.language_model(LanguageTask::Writing).await.unwrap(),
        LanguageModel::Claude
    );

    setup.writing_on(LanguageModel::CustomLlm).await;

    assert_eq!(
        keys.language_model(LanguageTask::Writing).await.unwrap(),
        LanguageModel::CustomLlm
    );
    assert_eq!(
        keys.language_model(LanguageTask::Quality).await.unwrap(),
        LanguageModel::Claude
    );
    let active = keys.custom_llm().await.unwrap().expect("an account");
    assert_eq!(active.id, account.id);
    assert_eq!(active.label, "Server rumah");
    assert_eq!(active.endpoint.base_url(), "http://10.0.0.5:8000/v1");
    assert_eq!(active.endpoint.model(), "qwen3-32b");
    assert_eq!(active.endpoint.api_key(), None, "a keyless account");
}

#[tokio::test]
async fn with_penulisan_on_llm_custom_every_writing_step_goes_there_at_zero_cost_with_tokens() {
    let setup = setup().await;
    setup.claude.script().charge(Cost::from_cents(3));
    // 15% slower than the Word Budget assumes, so the Story is fitted.
    setup.speech.set_ms_per_word(460);
    let studio = setup.studio();
    setup.add_account("Server rumah").await;
    setup.writing_on(LanguageModel::CustomLlm).await;
    let niche = short_niche(studio).await;
    let id = setup.start(niche).await;

    work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
    let tasks = setup.custom.tasks();
    for task in [
        "write_story",
        "check_story",
        "fit_story",
        "write_publish_kit",
    ] {
        assert!(tasks.contains(&task), "{task} on LLM Custom: {tasks:?}");
    }
    assert_eq!(
        setup.claude.tasks(),
        Vec::<&str>::new(),
        "nothing on Claude"
    );

    let writing: Vec<_> = studio
        .production_spending(id)
        .await
        .unwrap()
        .into_iter()
        .filter(|entry| entry.charge.capability == Capability::Writing)
        .collect();
    assert_eq!(writing.len(), tasks.len(), "one entry per call");
    for entry in &writing {
        assert_eq!(entry.charge.provider, Provider::CustomLlm);
        assert_eq!(entry.charge.cost, Cost::ZERO);
        assert_eq!(entry.charge.estimate, None);
        assert_eq!(entry.charge.tokens, Some(TOKENS));
    }
    assert_eq!(studio.monthly_spending().await.unwrap().spent, Cost::ZERO);
}

#[tokio::test]
async fn research_stays_on_claude_while_penulisan_is_on_llm_custom() {
    let setup = setup().await;
    let studio = setup.studio();
    setup.add_account("Server rumah").await;
    setup.writing_on(LanguageModel::CustomLlm).await;
    let niche = short_niche(studio).await;
    let id = studio
        .start_research(StartResearch {
            niche,
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    let gate = studio.idea_gate(id).await.unwrap().expect("researched");
    studio.choose_idea(id, gate.ideas[0].id).await.unwrap();
    studio.work_until_idle().await.unwrap();

    assert_eq!(setup.claude.tasks(), vec!["propose_ideas"]);
    let tasks = setup.custom.tasks();
    assert!(!tasks.contains(&"propose_ideas"), "{tasks:?}");
    assert!(tasks.contains(&"write_story"), "{tasks:?}");
}

#[tokio::test]
async fn switching_penulisan_back_sends_the_next_step_to_claude() {
    let setup = setup().await;
    let studio = setup.studio();
    setup.add_account("Server rumah").await;
    setup.writing_on(LanguageModel::CustomLlm).await;
    let niche = short_niche(studio).await;
    let id = setup.start(niche).await;
    studio.work_until_idle().await.unwrap();
    assert_eq!(setup.custom.tasks(), vec!["write_story", "check_story"]);

    setup.writing_on(LanguageModel::Claude).await;
    studio
        .request_story_revision(id, "Buat lebih seram")
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();

    assert_eq!(
        setup.custom.tasks(),
        vec!["write_story", "check_story"],
        "nothing more on LLM Custom"
    );
    assert_eq!(setup.claude.tasks(), vec!["write_story", "check_story"]);
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Story)
    );
}

#[tokio::test]
async fn a_claude_usage_limit_does_not_pause_a_step_on_llm_custom() {
    let setup = setup().await;
    let studio = setup.studio();
    let resets_at = setup.harness.clock.now() + time::Duration::hours(2);
    setup.claude.script().fail_next(
        5,
        ProviderError::usage_limit("Claude subscription usage limit reached", resets_at),
    );
    setup.add_account("Server rumah").await;
    setup.writing_on(LanguageModel::CustomLlm).await;
    let niche = short_niche(studio).await;
    let id = setup.start(niche).await;

    studio.work_until_idle().await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.claude_paused_until, None);
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Story),
        "at the Story Gate"
    );
    assert_eq!(setup.claude.script().calls(), 0);
}

#[tokio::test]
async fn an_unreachable_llm_custom_server_is_retried_then_stops_the_production_with_its_message() {
    let setup = setup().await;
    let studio = setup.studio();
    let unreachable = ProviderError::retryable(
        "LLM Custom “Server rumah” tidak bisa dihubungi: Connection refused (os error 111)",
    );
    setup.custom.script().fail_next(50, unreachable.clone());
    setup.add_account("Server rumah").await;
    setup.writing_on(LanguageModel::CustomLlm).await;
    let niche = short_niche(studio).await;
    let id = setup.start(niche).await;

    for _ in 0..10 {
        studio.work_until_idle().await.unwrap();
        setup.harness.clock.advance(time::Duration::minutes(15));
    }

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Failed);
    assert_eq!(production.claude_paused_until, None);
    let error = production.error.unwrap_or_default();
    assert!(error.contains(&unreachable.message), "{error}");
    assert!(setup.custom.script().calls() > 1, "retried first");
    assert_eq!(setup.claude.script().calls(), 0, "never Claude instead");
}

#[tokio::test]
async fn the_last_llm_custom_account_cannot_be_deleted_while_a_task_uses_it() {
    let setup = setup().await;
    let studio = setup.studio();
    let account = setup.add_account("Server rumah").await;
    setup.writing_on(LanguageModel::CustomLlm).await;

    let refused = studio
        .delete_provider_account(account.id)
        .await
        .unwrap_err();
    assert!(
        matches!(refused, ProviderAccountError::LanguageModelInUse),
        "{refused:?}"
    );
    assert_eq!(
        studio
            .provider_accounts(Provider::CustomLlm)
            .await
            .unwrap()
            .len(),
        1
    );

    // Quality Check on LLM Custom holds it too.
    setup.writing_on(LanguageModel::Claude).await;
    studio
        .set_language_model(LanguageTask::Quality, LanguageModel::CustomLlm)
        .await
        .unwrap();
    let refused = studio
        .delete_provider_account(account.id)
        .await
        .unwrap_err();
    assert!(
        matches!(refused, ProviderAccountError::LanguageModelInUse),
        "{refused:?}"
    );

    studio
        .set_language_model(LanguageTask::Quality, LanguageModel::Claude)
        .await
        .unwrap();
    studio.delete_provider_account(account.id).await.unwrap();
    assert!(
        studio
            .provider_accounts(Provider::CustomLlm)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn an_inactive_llm_custom_account_can_be_deleted_while_penulisan_uses_the_active_one() {
    let setup = setup().await;
    let studio = setup.studio();
    setup.add_account("Server rumah").await;
    let spare = setup.add_account("GPU kantor").await;
    setup.writing_on(LanguageModel::CustomLlm).await;

    studio.delete_provider_account(spare.id).await.unwrap();

    assert_eq!(
        studio
            .provider_accounts(Provider::CustomLlm)
            .await
            .unwrap()
            .len(),
        1
    );
}
