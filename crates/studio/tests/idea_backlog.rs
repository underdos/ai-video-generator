//! Seam 1: the Idea Backlog (US 29–31). The researched Ideas the Operator
//! (or Autopilot) did not choose stay in their Niche's Idea Backlog until
//! the Niche's number of days runs out. The Operator starts a Production
//! from one, or discards it.

mod common;

use common::{Harness, short_niche};
use studio::{
    BacklogError, Clock, EXPIRED_BACKLOG_SHOWN_FOR, GateMode, IdeaId, NicheId, ProductionId,
    ProductionStatus, ReviewGateSettings, StartResearch, Step, Studio,
};
use time::Duration;

fn research(niche: NicheId) -> StartResearch {
    StartResearch {
        niche,
        format: None,
        video_budget: None,
        dry_run: false,
        narrator_voice: None,
    }
}

/// Researches in `niche` until the Idea Gate waits.
async fn researched(studio: &Studio, niche: NicheId) -> ProductionId {
    let id = studio.start_research(research(niche)).await.unwrap();
    studio.work_until_idle().await.unwrap();
    id
}

/// Researches in a new Niche and chooses the top Idea at the Idea Gate:
/// the other four go to the Idea Backlog.
async fn shelved() -> (Harness, NicheId, ProductionId) {
    let harness = common::studio().await;
    let niche = short_niche(&harness.studio).await;
    let id = researched(&harness.studio, niche).await;
    let gate = harness.studio.idea_gate(id).await.unwrap().unwrap();
    harness
        .studio
        .choose_idea(id, gate.ideas[0].id)
        .await
        .unwrap();
    (harness, niche, id)
}

async fn backlog_ids(studio: &Studio, niche: Option<NicheId>) -> Vec<IdeaId> {
    studio
        .idea_backlog(niche)
        .await
        .unwrap()
        .into_iter()
        .map(|entry| entry.id)
        .collect()
}

#[tokio::test]
async fn the_ideas_not_chosen_at_the_idea_gate_go_to_the_niches_idea_backlog_for_seven_days() {
    let harness = common::studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = researched(studio, niche).await;
    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    assert!(
        studio.idea_backlog(None).await.unwrap().is_empty(),
        "Ideas still offered at the gate are not in the backlog"
    );
    let chosen_at = harness.clock.now();

    studio.choose_idea(id, gate.ideas[2].id).await.unwrap();

    let backlog = studio.idea_backlog(Some(niche)).await.unwrap();
    let mut shelved: Vec<IdeaId> = backlog.iter().map(|entry| entry.id).collect();
    shelved.sort();
    let mut unchosen: Vec<IdeaId> = gate
        .ideas
        .iter()
        .filter(|idea| idea.id != gate.ideas[2].id)
        .map(|idea| idea.id)
        .collect();
    unchosen.sort();
    assert_eq!(shelved, unchosen);
    for entry in &backlog {
        let offered = gate.ideas.iter().find(|idea| idea.id == entry.id).unwrap();
        assert_eq!(entry.niche, niche);
        assert_eq!(entry.niche_name, "Horor Urban Legend");
        assert_eq!(entry.title, offered.title);
        assert_eq!(entry.score, offered.score);
        assert_eq!(entry.source_label, offered.source_label);
        assert_eq!(entry.expires_at, chosen_at + Duration::days(7));
        assert_eq!(entry.remaining, Duration::days(7));
        assert_eq!(entry.lifetime, Duration::days(7));
        assert!(!entry.expired);
    }
}

#[tokio::test]
async fn autopilot_leaves_the_other_ideas_in_the_backlog_for_the_niches_number_of_days() {
    let harness = common::studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_review_gates(
            niche,
            ReviewGateSettings {
                idea: GateMode::Autopilot,
                idea_backlog_days: 3,
                ..ReviewGateSettings::default()
            },
        )
        .await
        .unwrap();
    let started_at = harness.clock.now();

    let id = researched(studio, niche).await;

    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Story)
    );
    let backlog = studio.idea_backlog(Some(niche)).await.unwrap();
    assert_eq!(backlog.len(), 4);
    assert!(backlog.iter().all(|entry| entry.title != production.idea));
    assert!(
        backlog
            .iter()
            .all(|entry| entry.expires_at == started_at + Duration::days(3))
    );
}

#[tokio::test]
async fn backlog_ideas_expire_by_the_clock_and_can_no_longer_be_produced() {
    let (harness, niche, _) = shelved().await;
    let studio = &harness.studio;
    let first = studio.idea_backlog(Some(niche)).await.unwrap()[0].id;

    harness.clock.advance(Duration::days(6));
    let backlog = studio.idea_backlog(Some(niche)).await.unwrap();
    assert!(backlog.iter().all(|entry| !entry.expired));
    assert!(
        backlog
            .iter()
            .all(|entry| entry.remaining == Duration::days(1))
    );

    harness.clock.advance(Duration::days(1));
    let backlog = studio.idea_backlog(Some(niche)).await.unwrap();
    assert_eq!(
        backlog.len(),
        4,
        "expired Ideas are still listed, greyed out"
    );
    assert!(backlog.iter().all(|entry| entry.expired));
    assert!(
        backlog
            .iter()
            .all(|entry| entry.remaining == Duration::ZERO)
    );
    assert!(matches!(
        studio.start_from_backlog(first, false).await,
        Err(BacklogError::Expired)
    ));
}

#[tokio::test]
async fn expired_ideas_drop_off_the_backlog_a_week_after_they_expire() {
    let (harness, niche, _) = shelved().await;
    let studio = &harness.studio;

    harness
        .clock
        .advance(Duration::days(7) + EXPIRED_BACKLOG_SHOWN_FOR);
    assert_eq!(backlog_ids(studio, Some(niche)).await.len(), 4);

    harness.clock.advance(Duration::seconds(1));
    assert!(backlog_ids(studio, Some(niche)).await.is_empty());
}

#[tokio::test]
async fn a_production_started_from_a_backlog_idea_skips_the_idea_gate() {
    let (harness, niche, _) = shelved().await;
    let studio = &harness.studio;
    let entry = studio.idea_backlog(Some(niche)).await.unwrap()[1].clone();

    let id = studio.start_from_backlog(entry.id, false).await.unwrap();

    assert!(!backlog_ids(studio, Some(niche)).await.contains(&entry.id));
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(production.niche, niche);
    assert_eq!(production.idea, entry.title);
    assert!(!production.dry_run);
    studio.work_until_idle().await.unwrap();
    let production = studio.production(id).await.unwrap().unwrap();
    assert_eq!(
        (production.status, production.step),
        (ProductionStatus::Waiting, Step::Story)
    );
    let story = studio.story_review(id).await.unwrap().unwrap();
    assert!(
        story.title.starts_with(&entry.title),
        "{} is written for {}",
        story.title,
        entry.title
    );
    assert!(matches!(
        studio.start_from_backlog(entry.id, false).await,
        Err(BacklogError::NotInBacklog)
    ));
}

#[tokio::test]
async fn a_backlog_idea_can_be_produced_as_a_dry_run() {
    let (harness, niche, _) = shelved().await;
    let studio = &harness.studio;
    let entry = studio.idea_backlog(Some(niche)).await.unwrap()[0].clone();

    let id = studio.start_from_backlog(entry.id, true).await.unwrap();

    assert!(studio.production(id).await.unwrap().unwrap().dry_run);
}

#[tokio::test]
async fn a_discarded_idea_leaves_the_backlog() {
    let (harness, niche, _) = shelved().await;
    let studio = &harness.studio;
    let entry = studio.idea_backlog(Some(niche)).await.unwrap()[0].clone();

    studio.discard_backlog_idea(entry.id).await.unwrap();

    let left = backlog_ids(studio, Some(niche)).await;
    assert_eq!(left.len(), 3);
    assert!(!left.contains(&entry.id));
    assert!(matches!(
        studio.discard_backlog_idea(entry.id).await,
        Err(BacklogError::NotInBacklog)
    ));
    assert!(matches!(
        studio.start_from_backlog(entry.id, false).await,
        Err(BacklogError::NotInBacklog)
    ));
}

#[tokio::test]
async fn rejected_ideas_and_ideas_still_at_the_gate_are_not_in_the_backlog() {
    let harness = common::studio().await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    let id = researched(studio, niche).await;
    let offered = studio.idea_gate(id).await.unwrap().unwrap().ideas;

    studio
        .research_again(id, Some("lebih lokal"))
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    assert!(studio.idea_backlog(None).await.unwrap().is_empty());

    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    studio.choose_idea(id, gate.ideas[0].id).await.unwrap();
    let backlog = backlog_ids(studio, None).await;
    assert_eq!(backlog.len(), gate.ideas.len() - 1);
    assert!(offered.iter().all(|idea| !backlog.contains(&idea.id)));

    let other = researched(studio, niche).await;
    studio.reject_ideas(other).await.unwrap();
    assert_eq!(backlog_ids(studio, None).await, backlog);
    assert!(matches!(
        studio.start_from_backlog(offered[0].id, false).await,
        Err(BacklogError::NotInBacklog)
    ));
}

#[tokio::test]
async fn the_backlog_lists_every_niche_or_one_and_ideas_with_most_time_left_first() {
    let (harness, niche, _) = shelved().await;
    let studio = &harness.studio;
    harness.clock.advance(Duration::days(2));
    let other = short_niche(studio).await;
    let id = researched(studio, other).await;
    let gate = studio.idea_gate(id).await.unwrap().unwrap();
    studio.choose_idea(id, gate.ideas[0].id).await.unwrap();

    let all = studio.idea_backlog(None).await.unwrap();
    assert_eq!(all.len(), 8);
    assert!(all[..4].iter().all(|entry| entry.niche == other));
    assert!(all[4..].iter().all(|entry| entry.niche == niche));
    for pair in all[..4].windows(2) {
        assert!(
            pair[0].score >= pair[1].score,
            "same expiry: higher score first"
        );
    }
    assert_eq!(studio.idea_backlog(Some(other)).await.unwrap().len(), 4);
}
