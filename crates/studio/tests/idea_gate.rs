//! Seam 1: trend research and the Idea Gate (US 23–27, 37–40). A Production
//! started from research gathers trend signals, proposes five scored Ideas
//! with Trend Evidence, and waits for the Operator to pick, edit, or reject
//! them.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche, studio_with};
use providers::research::{SignalKind, TrendSignal, TrendSourceKind};
use providers::stand_in::{StandInTrends, StandInWriter};
use providers::{Capability, Cost, Provider, ProviderError, Providers};
use studio::{
    IdeaEdit, IdeaGateError, IdeaGateState, IdeaId, NicheId, ProductionId, ProductionStatus,
    ResearchStageKind, StageState, StartProduction, StartResearch, Step, StepState,
};

/// Real providers (scripted stand-ins) whose research costs money.
struct Scripted {
    writer: StandInWriter,
    web: StandInTrends,
    youtube: StandInTrends,
}

impl Scripted {
    fn new() -> Self {
        let scripted = Self {
            writer: StandInWriter::new(),
            web: StandInTrends::web_search(),
            youtube: StandInTrends::youtube(),
        };
        scripted.writer.script().charge(Cost::from_cents(4));
        scripted.web.script().charge(Cost::from_cents(6));
        scripted
    }

    fn providers(&self) -> Providers {
        Providers {
            writer: Arc::new(self.writer.clone()),
            trends: vec![Arc::new(self.web.clone()), Arc::new(self.youtube.clone())],
            ..Providers::stand_ins()
        }
    }
}

fn research(niche: NicheId) -> StartResearch {
    StartResearch {
        niche,
        format: None,
        video_budget: None,
        dry_run: false,
        narrator_voice: None,
    }
}

/// A real Production started from research, run until it stops.
async fn researched(scripted: &Scripted) -> (Harness, NicheId, ProductionId) {
    let harness = studio_with(scripted.providers()).await;
    let niche = short_niche(&harness.studio).await;
    let id = harness
        .studio
        .start_research(research(niche))
        .await
        .unwrap();
    harness.studio.work_until_idle().await.unwrap();
    (harness, niche, id)
}

fn signal(kind: SignalKind, title: &str) -> TrendSignal {
    TrendSignal {
        kind,
        title: title.into(),
        url: Some(format!("https://example.com/{}", title.len())),
        note: "Ramai dibahas".into(),
    }
}

#[tokio::test]
async fn research_proposes_five_ideas_with_trend_evidence_sorted_by_score_and_waits_at_the_idea_gate()
 {
    let scripted = Scripted::new();
    let (harness, _niche, id) = researched(&scripted).await;
    let studio = &harness.studio;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Waiting);
    assert_eq!(production.step, Step::Idea);
    assert_eq!(production.steps[0].state, StepState::Waiting);

    let gate = studio
        .idea_gate(id)
        .await
        .unwrap()
        .expect("a research Production");
    assert_eq!(gate.state, IdeaGateState::Waiting);
    assert_eq!(gate.round, 1);
    assert_eq!(gate.ideas.len(), 5);
    let scores: Vec<u8> = gate.ideas.iter().map(|idea| idea.score).collect();
    let mut sorted = scores.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(scores, sorted, "highest total score first");
    for idea in &gate.ideas {
        assert!(!idea.title.is_empty());
        assert!(
            !idea.evidence.is_empty(),
            "{} has Trend Evidence",
            idea.title
        );
        assert!(
            idea.evidence
                .iter()
                .all(|evidence| !evidence.text.is_empty())
        );
        assert!(!idea.reasoning.is_empty());
        let mean =
            (u32::from(idea.trend) + u32::from(idea.niche_fit) + u32::from(idea.novelty) + 1) / 3;
        assert_eq!(
            u32::from(idea.score),
            mean,
            "the score is the mean of three"
        );
    }

    // Every stage of the run is done, with what it looked at.
    let stages: Vec<(ResearchStageKind, StageState, Option<u32>)> = gate
        .stages
        .iter()
        .map(|stage| (stage.kind, stage.state, stage.count))
        .collect();
    assert_eq!(
        stages,
        vec![
            (
                ResearchStageKind::Source(TrendSourceKind::WebSearch),
                StageState::Done,
                Some(4)
            ),
            (
                ResearchStageKind::Source(TrendSourceKind::YouTube),
                StageState::Done,
                Some(3)
            ),
            (ResearchStageKind::Scoring, StageState::Done, Some(0)),
            (ResearchStageKind::Composing, StageState::Done, Some(5)),
        ]
    );

    // Research is paid once: web search, then the Ideas.
    let spending = studio.production_spending(id).await.unwrap();
    let research: Vec<(Capability, Provider, Cost)> = spending
        .iter()
        .map(|entry| {
            (
                entry.charge.capability,
                entry.charge.provider,
                entry.charge.cost,
            )
        })
        .collect();
    assert_eq!(
        research,
        vec![
            (
                Capability::Research,
                Provider::Anthropic,
                Cost::from_cents(6)
            ),
            (Capability::Research, Provider::YouTube, Cost::ZERO),
            (
                Capability::Writing,
                Provider::Anthropic,
                Cost::from_cents(4)
            ),
        ]
    );
    assert_eq!(scripted.web.briefs().len(), 1);
    assert_eq!(scripted.web.briefs()[0].region, "ID");
}

#[tokio::test]
async fn ideas_below_the_niches_novelty_threshold_are_discarded() {
    let scripted = Scripted::new();
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    // The Niche already made a video of this Idea.
    studio
        .start_production(StartProduction {
            niche,
            idea: "Bus hantu jurusan Bekasi".into(),
            format: None,
            video_budget: None,
            dry_run: true,
            narrator_voice: None,
        })
        .await
        .unwrap();
    scripted.web.set_signals(vec![
        signal(SignalKind::Web, "Bus hantu jurusan Bekasi"),
        signal(
            SignalKind::Discussion,
            "Suara gamelan dari gedung kosong Kota Tua",
        ),
        signal(SignalKind::Web, "Pintu ketiga belas di kos Jogja"),
        signal(SignalKind::Web, "Penumpang KRL terakhir tak pernah tap out"),
    ]);
    scripted.youtube.set_signals(vec![
        signal(SignalKind::Video, "Kuntilanak di CCTV minimarket Depok"),
        signal(SignalKind::Video, "Rumah kosong di Menteng bersuara malam"),
        signal(SignalKind::Video, "Lift apartemen berhenti di lantai empat"),
    ]);

    let id = studio.start_research(research(niche)).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.novelty_threshold, 40);
    assert_eq!(gate.ideas.len(), 5);
    assert!(
        gate.ideas
            .iter()
            .all(|idea| !idea.title.contains("Bus hantu jurusan Bekasi")),
        "{:?}",
        gate.ideas
    );
    assert!(gate.ideas.iter().all(|idea| idea.novelty >= 40));
    assert!(gate.discarded >= 1);
    let scoring = gate
        .stages
        .iter()
        .find(|stage| stage.kind == ResearchStageKind::Scoring)
        .unwrap();
    assert_eq!(scoring.count, Some(1), "judged against the one past video");
}

#[tokio::test]
async fn a_novelty_threshold_of_zero_keeps_repeats() {
    let scripted = Scripted::new();
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio.set_novelty_threshold(niche, 0).await.unwrap();
    studio
        .start_production(StartProduction {
            niche,
            idea: "Bus hantu jurusan Bekasi".into(),
            format: None,
            video_budget: None,
            dry_run: true,
            narrator_voice: None,
        })
        .await
        .unwrap();
    // The only trend is the video the Niche already made.
    scripted
        .web
        .set_signals(vec![signal(SignalKind::Web, "Bus hantu jurusan Bekasi")]);
    scripted.youtube.set_signals(Vec::new());

    let id = studio.start_research(research(niche)).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.discarded, 0);
    assert_eq!(gate.ideas.len(), 5);
    assert!(
        gate.ideas
            .iter()
            .all(|idea| idea.title.starts_with("Bus hantu jurusan Bekasi") && idea.novelty < 40)
    );
    assert!(matches!(
        studio.set_novelty_threshold(niche, 101).await,
        Err(studio::SaveNicheError::Invalid(_))
    ));
}

#[tokio::test]
async fn choosing_an_idea_passes_the_idea_gate_and_the_story_is_written_for_it() {
    let scripted = Scripted::new();
    let (harness, _niche, id) = researched(&scripted).await;
    let studio = &harness.studio;
    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    let chosen = gate.ideas[1].clone();

    studio.choose_idea(id, chosen.id).await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.idea, chosen.title);
    assert_eq!(production.steps[0].state, StepState::Done);
    assert_eq!(
        studio.idea_gate(id).await.unwrap().unwrap().state,
        IdeaGateState::Chosen
    );
    assert!(
        matches!(
            studio.choose_idea(id, chosen.id).await,
            Err(IdeaGateError::NotWaiting)
        ),
        "the gate is answered once"
    );

    studio.work_until_idle().await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Story)
    );
    let story = studio.story_review(id).await.unwrap().unwrap();
    assert!(
        story.title.starts_with(&chosen.title),
        "{} is written for {}",
        story.title,
        chosen.title
    );
}

#[tokio::test]
async fn an_idea_can_be_reworded_before_it_is_chosen() {
    let scripted = Scripted::new();
    let (harness, _niche, id) = researched(&scripted).await;
    let studio = &harness.studio;
    let idea = studio.idea_gate(id).await.unwrap().unwrap().ideas[0].clone();

    assert!(matches!(
        studio
            .edit_idea(
                id,
                idea.id,
                IdeaEdit {
                    title: "  ".into(),
                    angle: "x".into(),
                },
            )
            .await,
        Err(IdeaGateError::TitleMissing)
    ));
    studio
        .edit_idea(
            id,
            idea.id,
            IdeaEdit {
                title: " Bus terakhir ke Bekasi ".into(),
                angle: "Sopir yang tidak pernah pulang.".into(),
            },
        )
        .await
        .unwrap();

    let edited = studio.idea_gate(id).await.unwrap().unwrap();
    let reworded = edited.ideas.iter().find(|i| i.id == idea.id).unwrap();
    assert_eq!(reworded.title, "Bus terakhir ke Bekasi");
    assert_eq!(reworded.angle, "Sopir yang tidak pernah pulang.");
    assert!(reworded.edited);
    assert_eq!(reworded.score, idea.score, "scores stay");

    studio.choose_idea(id, idea.id).await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.idea, "Bus terakhir ke Bekasi");
}

#[tokio::test]
async fn rejecting_the_ideas_with_guidance_runs_research_again() {
    let scripted = Scripted::new();
    let (harness, _niche, id) = researched(&scripted).await;
    let studio = &harness.studio;
    let first: Vec<(IdeaId, String)> = studio
        .idea_gate(id)
        .await
        .unwrap()
        .unwrap()
        .ideas
        .into_iter()
        .map(|idea| (idea.id, idea.title))
        .collect();

    studio
        .research_again(id, Some(" lebih ke legenda kota "))
        .await
        .unwrap();

    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.state, IdeaGateState::Researching);
    assert_eq!(gate.round, 2);
    assert_eq!(gate.guidance.as_deref(), Some("lebih ke legenda kota"));
    assert!(gate.ideas.is_empty());
    assert!(matches!(
        studio.choose_idea(id, first[0].0).await,
        Err(IdeaGateError::NotWaiting)
    ));

    studio.work_until_idle().await.unwrap();
    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.state, IdeaGateState::Waiting);
    assert_eq!(gate.ideas.len(), 5);
    for idea in &gate.ideas {
        assert!(
            first.iter().all(|(_, title)| *title != idea.title),
            "{} was rejected before",
            idea.title
        );
    }
    let briefs = scripted.web.briefs();
    assert_eq!(briefs.len(), 2);
    assert_eq!(briefs[1].guidance.as_deref(), Some("lebih ke legenda kota"));

    // An Idea of the rejected run can no longer be chosen.
    assert!(matches!(
        studio.choose_idea(id, first[0].0).await,
        Err(IdeaGateError::IdeaNotFound)
    ));
}

#[tokio::test]
async fn rejecting_every_idea_ends_the_production() {
    let scripted = Scripted::new();
    let (harness, _niche, id) = researched(&scripted).await;
    let studio = &harness.studio;

    studio.reject_ideas(id).await.unwrap();

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Rejected);
    assert_eq!(production.steps[0].state, StepState::Failed);
    assert_eq!(
        studio.idea_gate(id).await.unwrap().unwrap().state,
        IdeaGateState::Rejected
    );
    assert!(matches!(
        studio.reject_ideas(id).await,
        Err(IdeaGateError::NotWaiting)
    ));
}

#[tokio::test]
async fn a_trend_source_that_cannot_answer_is_skipped() {
    let scripted = Scripted::new();
    scripted
        .youtube
        .script()
        .fail_next(1, ProviderError::fatal("no YouTube API key is saved"));
    let (harness, _niche, id) = researched(&scripted).await;

    let gate = harness.studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.state, IdeaGateState::Waiting);
    assert_eq!(gate.ideas.len(), 5);
    let youtube = &gate.stages[1];
    assert_eq!(youtube.state, StageState::Failed);
    assert_eq!(
        youtube.error.as_deref(),
        Some("no YouTube API key is saved")
    );
}

#[tokio::test]
async fn a_retried_research_run_asks_no_source_twice() {
    let scripted = Scripted::new();
    scripted
        .youtube
        .script()
        .fail_next(1, ProviderError::retryable("YouTube is busy"));
    let (harness, _niche, id) = researched(&scripted).await;
    let studio = &harness.studio;
    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.state, IdeaGateState::Researching, "retrying later");

    harness.clock.advance(time::Duration::minutes(1));
    studio.work_until_idle().await.unwrap();

    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.state, IdeaGateState::Waiting);
    assert_eq!(scripted.web.briefs().len(), 1, "web search is paid once");
    assert_eq!(scripted.youtube.briefs().len(), 2);
}

#[tokio::test]
async fn research_fails_when_no_trend_source_answers() {
    let scripted = Scripted::new();
    for source in [&scripted.web, &scripted.youtube] {
        source
            .script()
            .fail_next(1, ProviderError::fatal("refused"));
    }
    let (harness, _niche, id) = researched(&scripted).await;

    let production = harness.studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Failed);
    assert_eq!(
        harness.studio.idea_gate(id).await.unwrap().unwrap().state,
        IdeaGateState::Failed
    );
}

#[tokio::test]
async fn retrying_research_that_no_source_answered_asks_every_source_again() {
    // Keys were missing, so every source failed; the Operator saves them
    // and retries. The recorded failures must not be replayed.
    let scripted = Scripted::new();
    for source in [&scripted.web, &scripted.youtube] {
        source
            .script()
            .fail_next(1, ProviderError::fatal("no API key is saved"));
    }
    let (harness, _niche, id) = researched(&scripted).await;
    let studio = &harness.studio;
    assert_eq!(
        studio.production(id).await.unwrap().unwrap().status,
        ProductionStatus::Failed
    );

    studio.retry_production(id).await.unwrap();
    studio.work_until_idle().await.unwrap();

    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    assert_eq!(gate.state, IdeaGateState::Waiting);
    assert_eq!(gate.ideas.len(), 5);
    assert!(
        gate.stages.iter().all(|stage| stage.error.is_none()),
        "no stale failure is shown"
    );
    assert_eq!(scripted.web.briefs().len(), 2);
    assert_eq!(scripted.youtube.briefs().len(), 2);
}

#[tokio::test]
async fn the_idea_gate_answers_only_a_production_waiting_there() {
    let scripted = Scripted::new();
    let (harness, _niche, id) = researched(&scripted).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let manual = studio
        .start_production(StartProduction {
            niche,
            idea: "Penunggu Jembatan Ancol".into(),
            format: None,
            video_budget: None,
            dry_run: true,
            narrator_voice: None,
        })
        .await
        .unwrap();

    assert!(
        studio.idea_gate(manual).await.unwrap().is_none(),
        "a manual Idea has no Idea Gate"
    );
    assert!(matches!(
        studio.choose_idea(manual, IdeaId::from(1)).await,
        Err(IdeaGateError::NotWaiting)
    ));
    assert!(matches!(
        studio.choose_idea(id, IdeaId::from(999_999)).await,
        Err(IdeaGateError::IdeaNotFound)
    ));
    assert!(matches!(
        studio
            .research_again(ProductionId::from(999_999), None)
            .await,
        Err(IdeaGateError::NotFound)
    ));
}

#[tokio::test]
async fn a_dry_run_researches_with_stand_ins_and_spends_nothing() {
    let scripted = Scripted::new();
    let harness = studio_with(scripted.providers()).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let id = studio
        .start_research(StartResearch {
            dry_run: true,
            ..research(niche)
        })
        .await
        .unwrap();
    common::work_through_gates(studio, id).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Done);
    assert_eq!(production.spent, Cost::ZERO);
    assert!(scripted.web.briefs().is_empty(), "real sources untouched");
}
