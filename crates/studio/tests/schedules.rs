//! Seam 1: Schedules per Niche (US 33–36). A Niche's Schedule (days, a
//! start time in WIB, videos per day) starts research Productions on its
//! own; with every Review Gate on Autopilot they run hands-off, and those
//! beyond the two running Productions wait in line. The Schedule ticker is
//! `studio.run_schedules()`, driven here by the manual clock.

mod common;

use std::sync::Arc;

use common::{Harness, short_niche};
use providers::research::{SignalKind, TrendSignal};
use providers::stand_in::{StandInTrends, StandInWriter};
use providers::{Cost, Providers};
use studio::{
    Days, GateMode, ManualClock, NicheId, ProductionStatus, ReviewGateSettings, SaveScheduleError,
    Schedule, ScheduleProblem, ScheduledRun, SkipReason, StartProduction, Step, Studio, Usd,
    Weekday,
};
use time::{Date, Duration, Month, OffsetDateTime, Time, UtcOffset};

/// Western Indonesian Time, the zone Schedules are set in.
fn wib() -> UtcOffset {
    UtcOffset::from_hms(7, 0, 0).unwrap()
}

/// `hour:minute` WIB on `day` December 2026 (the 7th is a Monday).
fn december(day: u8, hour: u8, minute: u8) -> OffsetDateTime {
    Date::from_calendar_date(2026, Month::December, day)
        .unwrap()
        .with_time(Time::from_hms(hour, minute, 0).unwrap())
        .assume_offset(wib())
}

fn at_six(days: Days, videos_per_day: u8) -> Schedule {
    Schedule {
        enabled: true,
        days,
        start: Time::from_hms(6, 0, 0).unwrap(),
        videos_per_day,
    }
}

fn weekdays() -> Days {
    Days::of([
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
    ])
}

/// Studio with stand-in providers, its clock at `start`.
async fn studio_at(start: OffsetDateTime) -> Harness {
    studio_at_with(start, Providers::stand_ins()).await
}

/// Studio whose real providers are `providers`, its clock at `start`.
async fn studio_at_with(start: OffsetDateTime, providers: Providers) -> Harness {
    let mut harness = common::studio_with(providers).await;
    harness.clock = ManualClock::new(start);
    harness.studio = harness.studio.with_clock(harness.clock.clone());
    harness
}

async fn productions_of(studio: &Studio, niche: NicheId) -> Vec<studio::ProductionSummary> {
    studio.productions(Some(niche)).await.unwrap()
}

#[tokio::test]
async fn a_schedule_starts_a_research_production_at_its_time() {
    let harness = studio_at(december(7, 5, 58)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_schedule(niche, at_six(weekdays(), 1))
        .await
        .unwrap();

    harness.clock.advance(Duration::minutes(1));
    assert!(studio.run_schedules().await.unwrap().is_empty(), "05:59");
    assert!(productions_of(studio, niche).await.is_empty());

    harness.clock.advance(Duration::minutes(1));
    let runs = studio.run_schedules().await.unwrap();

    let productions = productions_of(studio, niche).await;
    assert_eq!(productions.len(), 1);
    assert_eq!(
        runs,
        vec![ScheduledRun::Started {
            niche,
            at: december(7, 6, 0),
            productions: vec![productions[0].id],
        }]
    );
    let production = studio.production(productions[0].id).await.unwrap().unwrap();
    assert_eq!(production.status, ProductionStatus::Running);
    assert_eq!(production.step, Step::Idea, "it researches its Idea");
    assert!(!production.dry_run);
    let activity = studio.production_activity(production.id).await.unwrap();
    assert!(
        activity
            .iter()
            .any(|entry| entry.message.contains("Jadwal 06:00") && entry.message.contains("riset")),
        "{activity:?}"
    );

    // The run happens once, however often the ticker looks.
    harness.clock.advance(Duration::seconds(30));
    assert!(studio.run_schedules().await.unwrap().is_empty());
    assert_eq!(productions_of(studio, niche).await.len(), 1);
}

#[tokio::test]
async fn a_niche_has_no_schedule_until_the_operator_sets_one() {
    let harness = studio_at(december(7, 5, 0)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let schedule = studio.schedule(niche).await.unwrap().expect("Niche exists");

    assert!(!schedule.schedule.enabled);
    assert!(schedule.upcoming.is_empty());
    harness.clock.advance(Duration::days(3));
    assert!(studio.run_schedules().await.unwrap().is_empty());
    assert!(productions_of(studio, niche).await.is_empty());
}

#[tokio::test]
async fn the_upcoming_runs_skip_days_off() {
    // Friday 4 December, after 06:00.
    let harness = studio_at(december(4, 9, 30)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_schedule(niche, at_six(weekdays(), 2))
        .await
        .unwrap();

    let schedule = studio.schedule(niche).await.unwrap().unwrap();

    assert_eq!(schedule.schedule, at_six(weekdays(), 2));
    assert_eq!(
        schedule.upcoming,
        vec![
            december(7, 6, 0),
            december(8, 6, 0),
            december(9, 6, 0),
            december(10, 6, 0),
        ]
    );
}

#[tokio::test]
async fn a_schedule_does_not_run_on_its_days_off_or_while_switched_off() {
    // Saturday 5 December.
    let harness = studio_at(december(5, 5, 0)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_schedule(niche, at_six(weekdays(), 1))
        .await
        .unwrap();

    harness.clock.advance(Duration::hours(2));
    assert!(studio.run_schedules().await.unwrap().is_empty(), "Saturday");
    harness.clock.advance(Duration::days(1));
    assert!(studio.run_schedules().await.unwrap().is_empty(), "Sunday");

    let off = Schedule {
        enabled: false,
        ..at_six(weekdays(), 1)
    };
    studio.edit_schedule(niche, off).await.unwrap();
    harness.clock.advance(Duration::days(1));
    assert!(studio.run_schedules().await.unwrap().is_empty(), "off");
    assert!(
        studio
            .schedule(niche)
            .await
            .unwrap()
            .unwrap()
            .upcoming
            .is_empty()
    );
    assert!(productions_of(studio, niche).await.is_empty());
}

#[tokio::test]
async fn a_run_whose_time_passed_before_the_schedule_was_saved_does_not_start() {
    let harness = studio_at(december(7, 6, 30)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_schedule(niche, at_six(Days::EVERY_DAY, 1))
        .await
        .unwrap();

    assert!(studio.run_schedules().await.unwrap().is_empty());

    harness.clock.advance(Duration::days(1));
    let runs = studio.run_schedules().await.unwrap();
    assert!(
        matches!(&runs[..], [ScheduledRun::Started { at, .. }] if *at == december(8, 6, 0)),
        "{runs:?}"
    );
}

#[tokio::test]
async fn runs_missed_while_nothing_ticked_start_only_the_latest() {
    let harness = studio_at(december(7, 5, 0)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_schedule(niche, at_six(Days::EVERY_DAY, 1))
        .await
        .unwrap();

    // Nothing ticked from Monday morning to Thursday noon.
    harness
        .clock
        .advance(Duration::days(3) + Duration::hours(7));
    let runs = studio.run_schedules().await.unwrap();

    assert_eq!(runs.len(), 1, "{runs:?}");
    assert!(matches!(&runs[0], ScheduledRun::Started { at, .. } if *at == december(10, 6, 0)));
    assert_eq!(productions_of(studio, niche).await.len(), 1);
}

#[tokio::test]
async fn videos_beyond_the_two_running_productions_wait_in_line() {
    let harness = studio_at(december(7, 5, 59)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_schedule(niche, at_six(weekdays(), 3))
        .await
        .unwrap();

    harness.clock.advance(Duration::minutes(1));
    let runs = studio.run_schedules().await.unwrap();

    let [ScheduledRun::Started { productions, .. }] = &runs[..] else {
        panic!("one run started: {runs:?}");
    };
    assert_eq!(productions.len(), 3);
    let mut statuses = Vec::new();
    for id in productions {
        statuses.push(studio.production(*id).await.unwrap().unwrap().status);
    }
    assert_eq!(
        statuses,
        vec![
            ProductionStatus::Running,
            ProductionStatus::Running,
            ProductionStatus::Queued,
        ]
    );
}

#[tokio::test]
async fn a_schedule_skips_its_run_while_the_monthly_spending_limit_is_reached() {
    // Writing costs 2¢ a call.
    let writer = StandInWriter::new();
    writer.script().charge(Cost::from_cents(2));
    let providers = Providers {
        writer: Arc::new(writer),
        ..Providers::stand_ins()
    };
    let harness = studio_at_with(december(7, 5, 59), providers).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_schedule(niche, at_six(Days::EVERY_DAY, 1))
        .await
        .unwrap();
    // A Production that spends past a 1-cent limit.
    let spender = studio
        .start_production(StartProduction {
            niche,
            idea: "Penunggu Jembatan Ancol".into(),
            format: None,
            video_budget: None,
            dry_run: false,
            narrator_voice: None,
        })
        .await
        .unwrap();
    studio
        .set_monthly_spending_limit(Usd::from_cents(1))
        .await
        .unwrap();
    studio.work_until_idle().await.unwrap();
    assert!(studio.monthly_spending().await.unwrap().reached);

    harness.clock.advance(Duration::minutes(1));
    let runs = studio.run_schedules().await.unwrap();

    assert_eq!(
        runs,
        vec![ScheduledRun::Skipped {
            niche,
            at: december(7, 6, 0),
            reason: SkipReason::MonthlySpendingLimit,
        }]
    );
    let started: Vec<_> = productions_of(studio, niche)
        .await
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(started, vec![spender], "nothing new started");

    // Raising the limit does not catch the skipped run up; the next one
    // starts.
    studio
        .set_monthly_spending_limit(Usd::from_cents(50_000))
        .await
        .unwrap();
    harness.clock.advance(Duration::hours(1));
    assert!(studio.run_schedules().await.unwrap().is_empty());
    harness.clock.advance(Duration::days(1));
    assert_eq!(studio.run_schedules().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_schedule_needs_a_day_and_one_to_five_videos_per_day() {
    let harness = studio_at(december(7, 5, 0)).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;

    let no_days = studio.edit_schedule(niche, at_six(Days::NONE, 1)).await;
    let too_many = studio.edit_schedule(niche, at_six(weekdays(), 6)).await;
    let none = studio.edit_schedule(niche, at_six(weekdays(), 0)).await;

    assert!(
        matches!(&no_days, Err(SaveScheduleError::Invalid(p)) if p == &[ScheduleProblem::NoDays]),
        "{no_days:?}"
    );
    let range = ScheduleProblem::VideosPerDayOutOfRange { min: 1, max: 5 };
    assert!(
        matches!(&too_many, Err(SaveScheduleError::Invalid(p)) if p == std::slice::from_ref(&range))
    );
    assert!(
        matches!(&none, Err(SaveScheduleError::Invalid(p)) if p == std::slice::from_ref(&range))
    );
    assert!(
        !studio
            .schedule(niche)
            .await
            .unwrap()
            .unwrap()
            .schedule
            .enabled
    );

    // Switched off, no day is needed.
    let off = Schedule {
        enabled: false,
        ..at_six(Days::NONE, 1)
    };
    studio.edit_schedule(niche, off).await.unwrap();

    let unknown = NicheId::from(niche.get() + 1000);
    let saved = studio.edit_schedule(unknown, at_six(weekdays(), 1)).await;
    assert!(matches!(saved, Err(SaveScheduleError::NotFound)));
    assert!(studio.schedule(unknown).await.unwrap().is_none());
}

#[tokio::test]
async fn with_every_review_gate_on_autopilot_scheduled_productions_run_hands_off() {
    // Trends with nothing in common, so each Production finds an Idea
    // novel next to the ones made before it.
    let web = StandInTrends::web_search();
    web.set_signals(
        [
            "Kuntilanak Pohon Beringin",
            "Tuyul Pasar Malam",
            "Genderuwo Stasiun Tua",
            "Pocong Jalan Tol",
            "Wewe Gombel Sekolah",
        ]
        .into_iter()
        .map(|title| TrendSignal {
            kind: SignalKind::Web,
            title: title.into(),
            url: None,
            note: "ramai dibahas".into(),
        })
        .collect(),
    );
    let youtube = StandInTrends::youtube();
    youtube.set_signals(Vec::new());
    let providers = Providers {
        trends: vec![Arc::new(web), Arc::new(youtube)],
        ..Providers::stand_ins()
    };
    let harness = studio_at_with(december(7, 5, 59), providers).await;
    let studio = &harness.studio;
    let niche = short_niche(studio).await;
    studio
        .edit_review_gates(
            niche,
            ReviewGateSettings {
                idea: GateMode::Autopilot,
                story: GateMode::Autopilot,
                storyboard: GateMode::Autopilot,
                ..ReviewGateSettings::default()
            },
        )
        .await
        .unwrap();
    studio
        .edit_schedule(niche, at_six(Days::EVERY_DAY, 3))
        .await
        .unwrap();

    harness.clock.advance(Duration::minutes(1));
    studio.run_schedules().await.unwrap();
    // Nobody answers anything: the worker alone takes all three to the end.
    studio.work_until_idle().await.unwrap();

    let productions = productions_of(studio, niche).await;
    assert_eq!(productions.len(), 3);
    for production in productions {
        assert_eq!(production.status, ProductionStatus::Done, "{production:?}");
        let video = studio.final_video(production.id).await.unwrap();
        assert!(video.is_some(), "a Final Video was made");
    }
}
