//! Narrator voices are listed from ElevenLabs for a Niche's language
//! (spec #1, US 13), with the Operator's saved ElevenLabs key. Driven
//! through Studio with a stand-in voice catalog; the real adapter is tested
//! at Seam 2 in `providers`.

use db::testing::TestDb;
use providers::keys::StandInKeyValidator;
use providers::voices::{StandInVoiceCatalog, Voice, VoiceListError};
use studio::{Language, MasterKey, NarratorVoicesError, Provider, Studio};

struct Setup {
    _db: TestDb,
    catalog: StandInVoiceCatalog,
    studio: Studio,
}

async fn setup() -> Setup {
    let (test_db, pool) = TestDb::migrated().await;
    let catalog = StandInVoiceCatalog::new();
    let studio = Studio::new(pool)
        .with_master_key(MasterKey::generate())
        .with_key_validator(StandInKeyValidator::new())
        .with_voice_catalog(catalog.clone());
    Setup {
        _db: test_db,
        catalog,
        studio,
    }
}

async fn with_elevenlabs_key(setup: &Setup) {
    setup
        .studio
        .save_api_key(Provider::ElevenLabs, "sk_5e1f0c9a8b7d6e5f4a3b2c1d0e9f8a7b")
        .await
        .unwrap();
}

fn voice(id: &str, name: &str) -> Voice {
    Voice {
        id: id.into(),
        name: name.into(),
        description: "Berat, pelan, berwibawa".into(),
        preview_url: Some(format!("https://example.test/{id}.mp3")),
    }
}

#[tokio::test]
async fn voices_are_listed_for_the_niches_language() {
    let s = setup().await;
    with_elevenlabs_key(&s).await;
    s.catalog
        .set_voices("id", vec![voice("budi", "Budi"), voice("sari", "Sari")]);
    s.catalog.set_voices("en", vec![voice("adam", "Adam")]);

    let indonesian = s
        .studio
        .narrator_voices(Language::Indonesian)
        .await
        .unwrap();
    let english = s.studio.narrator_voices(Language::English).await.unwrap();

    assert_eq!(
        indonesian,
        vec![voice("budi", "Budi"), voice("sari", "Sari")]
    );
    assert_eq!(english, vec![voice("adam", "Adam")]);
}

#[tokio::test]
async fn without_an_elevenlabs_key_no_voices_can_be_listed() {
    let s = setup().await;
    s.catalog.set_voices("id", vec![voice("budi", "Budi")]);

    let result = s.studio.narrator_voices(Language::Indonesian).await;

    assert!(
        matches!(result, Err(NarratorVoicesError::NoApiKey)),
        "{result:?}"
    );
}

#[tokio::test]
async fn an_elevenlabs_failure_is_reported() {
    let s = setup().await;
    with_elevenlabs_key(&s).await;
    s.catalog.fail_with(Some(VoiceListError::Unavailable {
        reason: "503 Service Unavailable".into(),
    }));

    let result = s.studio.narrator_voices(Language::Indonesian).await;

    match result {
        Err(NarratorVoicesError::Provider(error)) => assert!(error.is_retryable()),
        other => panic!("expected an ElevenLabs failure, got {other:?}"),
    }
}
