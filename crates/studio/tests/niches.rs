//! Niches: create, edit, and list (spec #1, US 9–11, 14, 15, 17, 43).
//! Driven through Studio only.

use db::testing::TestDb;
use studio::{
    AspectRatio, Format, Language, NicheId, NicheProblem, NicheSettings, SaveNicheError, StoryBeat,
    Studio, Usd,
};

async fn studio() -> (TestDb, Studio) {
    let (test_db, pool) = TestDb::migrated().await;
    (test_db, Studio::new(pool))
}

fn horror() -> NicheSettings {
    NicheSettings {
        name: "Horor Urban Legend".into(),
        content_direction: "Kisah horor dan urban legend Indonesia, narasi mencekam.".into(),
        ..NicheSettings::default()
    }
}

#[tokio::test]
async fn there_are_no_niches_at_first() {
    let (_db, studio) = studio().await;

    assert!(studio.niches().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_created_niche_is_listed_with_its_settings() {
    let (_db, studio) = studio().await;

    let id = studio.create_niche(horror()).await.unwrap();

    let niches = studio.niches().await.unwrap();
    assert_eq!(niches.len(), 1);
    assert_eq!(niches[0].id, id);
    assert_eq!(niches[0].settings, horror());
    assert_eq!(niches[0].settings.language, Language::Indonesian);
    assert_eq!(
        niches[0].settings.format.aspect_ratio,
        AspectRatio::Vertical
    );
}

#[tokio::test]
async fn editing_a_niche_replaces_its_settings() {
    let (_db, studio) = studio().await;
    let id = studio.create_niche(horror()).await.unwrap();

    let mut edited = horror();
    edited.name = "Horor Nusantara".into();
    edited.language = Language::English;
    edited.format = Format {
        aspect_ratio: AspectRatio::Horizontal,
        duration_seconds: 180,
    };
    edited.story_template.reverse();
    edited.story_template.pop();
    edited.avoid_list = vec!["politik".into()];
    edited.video_budget = Usd::from_cents(450);
    studio.edit_niche(id, edited.clone()).await.unwrap();

    assert_eq!(studio.niche(id).await.unwrap().unwrap().settings, edited);
    assert_eq!(studio.niches().await.unwrap().len(), 1);
}

#[tokio::test]
async fn editing_an_unknown_niche_is_refused() {
    let (_db, studio) = studio().await;

    let result = studio.edit_niche(NicheId::from(42), horror()).await;

    assert!(matches!(result, Err(SaveNicheError::NotFound)));
    assert_eq!(studio.niche(NicheId::from(42)).await.unwrap(), None);
}

fn problems(result: Result<impl std::fmt::Debug, SaveNicheError>) -> Vec<NicheProblem> {
    match result {
        Err(SaveNicheError::Invalid(problems)) => problems,
        other => panic!("expected an invalid Niche, got {other:?}"),
    }
}

#[tokio::test]
async fn the_format_duration_runs_from_15_seconds_to_3_minutes() {
    let (_db, studio) = studio().await;
    let with_duration = |duration_seconds| NicheSettings {
        format: Format {
            aspect_ratio: AspectRatio::Horizontal,
            duration_seconds,
        },
        ..horror()
    };

    for accepted in [15, 180] {
        studio.create_niche(with_duration(accepted)).await.unwrap();
    }
    for refused in [14, 181] {
        assert_eq!(
            problems(studio.create_niche(with_duration(refused)).await),
            [NicheProblem::DurationOutOfRange {
                min_seconds: 15,
                max_seconds: 180
            }],
        );
    }
    assert_eq!(studio.niches().await.unwrap().len(), 2);
}

#[test]
fn the_aspect_ratio_is_9_16_or_16_9() {
    assert_eq!("9:16".parse(), Ok(AspectRatio::Vertical));
    assert_eq!("16:9".parse(), Ok(AspectRatio::Horizontal));
    assert!("4:3".parse::<AspectRatio>().is_err());
    assert_eq!(AspectRatio::Vertical.to_string(), "9:16");
}

#[tokio::test]
async fn every_problem_with_a_niche_is_reported_and_nothing_is_saved() {
    let (_db, studio) = studio().await;
    let id = studio.create_niche(horror()).await.unwrap();

    let broken = NicheSettings {
        name: "  ".into(),
        content_direction: String::new(),
        story_template: vec![
            StoryBeat {
                name: "Hook".into(),
                description: String::new(),
                optional: false,
            },
            StoryBeat {
                name: " ".into(),
                description: "tanpa nama".into(),
                optional: false,
            },
        ],
        video_budget: Usd::from_cents(0),
        ..horror()
    };

    assert_eq!(
        problems(studio.edit_niche(id, broken.clone()).await),
        [
            NicheProblem::NameMissing,
            NicheProblem::ContentDirectionMissing,
            NicheProblem::StoryBeatNameMissing { index: 1 },
            NicheProblem::VideoBudgetNotPositive,
        ],
    );
    assert_eq!(studio.niche(id).await.unwrap().unwrap().settings, horror());
    assert_eq!(
        problems(studio.create_niche(broken).await).len(),
        4,
        "create checks the same rules"
    );
}

#[tokio::test]
async fn a_story_template_needs_at_least_one_beat() {
    let (_db, studio) = studio().await;

    let result = studio
        .create_niche(NicheSettings {
            story_template: Vec::new(),
            ..horror()
        })
        .await;

    assert_eq!(problems(result), [NicheProblem::StoryTemplateEmpty]);
}

#[tokio::test]
async fn a_new_niche_starts_with_hook_build_payoff_and_an_optional_cta() {
    let beats = NicheSettings::default().story_template;

    let names: Vec<_> = beats
        .iter()
        .map(|b| (b.name.as_str(), b.optional))
        .collect();
    assert_eq!(
        names,
        [
            ("Hook", false),
            ("Build", false),
            ("Payoff", false),
            ("CTA", true)
        ]
    );
}

#[tokio::test]
async fn the_avoid_list_is_kept_tidy() {
    let (_db, studio) = studio().await;

    let id = studio
        .create_niche(NicheSettings {
            avoid_list: vec![
                " politik ".into(),
                String::new(),
                "bunuh diri".into(),
                "Politik".into(),
            ],
            ..horror()
        })
        .await
        .unwrap();

    let niche = studio.niche(id).await.unwrap().unwrap();
    assert_eq!(niche.settings.avoid_list, ["politik", "bunuh diri"]);
}

#[tokio::test]
async fn names_and_directions_are_trimmed() {
    let (_db, studio) = studio().await;

    let id = studio
        .create_niche(NicheSettings {
            name: "  Sains Anak ".into(),
            content_direction: "\nPenjelasan sains sederhana. ".into(),
            ..horror()
        })
        .await
        .unwrap();

    let settings = studio.niche(id).await.unwrap().unwrap().settings;
    assert_eq!(settings.name, "Sains Anak");
    assert_eq!(settings.content_direction, "Penjelasan sains sederhana.");
}

#[test]
fn a_video_budget_is_entered_in_dollars_and_cents() {
    assert_eq!("3.00".parse(), Ok(Usd::from_cents(300)));
    assert_eq!("3".parse(), Ok(Usd::from_cents(300)));
    assert_eq!("4.5".parse(), Ok(Usd::from_cents(450)));
    assert_eq!(" 0.75 ".parse(), Ok(Usd::from_cents(75)));
    assert_eq!("$12,50".parse(), Ok(Usd::from_cents(1250)));
    for invalid in ["", "abc", "-1", "3.005", "1.2.3"] {
        assert!(invalid.parse::<Usd>().is_err(), "{invalid:?}");
    }
    assert_eq!(Usd::from_cents(300).to_string(), "$3.00");
    assert_eq!(Usd::from_cents(1250).amount(), "12.50");
}

#[test]
fn the_word_budget_follows_the_target_duration_and_language() {
    let format = |duration_seconds| Format {
        aspect_ratio: AspectRatio::Vertical,
        duration_seconds,
    };

    // About 2.5 words per second for Indonesian.
    assert_eq!(format(60).word_budget(Language::Indonesian), 150);
    assert_eq!(format(15).word_budget(Language::Indonesian), 38);
    assert_eq!(format(180).word_budget(Language::Indonesian), 450);
    // English narration runs a little faster.
    assert_eq!(format(60).word_budget(Language::English), 156);
}
