//! Provider API keys: entered by the Operator, tested against the provider
//! before saving, stored encrypted under the master key, shown only masked
//! (spec #1, US 3–7; ADR-0005). Driven through Studio with a stand-in
//! validator; the real validators are tested at Seam 2 in `providers`.

use db::testing::TestDb;
use providers::keys::{KeyCheck, StandInKeyValidator};
use studio::{ApiKeyState, MasterKey, Provider, SaveApiKeyError, Studio};

const ANTHROPIC_KEY: &str = "sk-ant-api03-k9X2mPq7Lr4vTz8Wn1Yc5Hb3Jd6Fg0Sa-7Qx2";

struct Setup {
    _db: TestDb,
    pool: db::PgPool,
    master_key: MasterKey,
    validator: StandInKeyValidator,
    studio: Studio,
}

async fn setup() -> Setup {
    let (test_db, pool) = TestDb::migrated().await;
    let master_key = MasterKey::generate();
    let validator = StandInKeyValidator::new();
    let studio = Studio::new(pool.clone())
        .with_master_key(master_key.clone())
        .with_key_validator(validator.clone());
    Setup {
        _db: test_db,
        pool,
        master_key,
        validator,
        studio,
    }
}

fn state_of(statuses: &[studio::ApiKeyStatus], provider: Provider) -> ApiKeyState {
    statuses
        .iter()
        .find(|status| status.provider == provider)
        .map(|status| status.state.clone())
        .expect("every provider is listed")
}

#[tokio::test]
async fn first_run_has_every_provider_key_empty() {
    let s = setup().await;

    let statuses = s.studio.api_keys().await.unwrap();

    let providers: Vec<_> = statuses.iter().map(|status| status.provider).collect();
    assert_eq!(providers, Provider::ALL);
    assert!(
        statuses
            .iter()
            .all(|status| status.state == ApiKeyState::Empty)
    );
}

#[tokio::test]
async fn a_valid_key_is_saved_and_shown_masked_to_its_last_four_characters() {
    let s = setup().await;

    let saved = s
        .studio
        .save_api_key(Provider::Anthropic, ANTHROPIC_KEY)
        .await
        .unwrap();

    let expected = ApiKeyState::Saved {
        masked: "••••••••7Qx2".into(),
        quota_used_percent: None,
        region: None,
    };
    assert_eq!(saved.state, expected);
    let statuses = s.studio.api_keys().await.unwrap();
    assert_eq!(state_of(&statuses, Provider::Anthropic), expected);
    assert_eq!(state_of(&statuses, Provider::Fal), ApiKeyState::Empty);
    assert_eq!(s.validator.checks(), vec![Provider::Anthropic]);
}

#[tokio::test]
async fn a_key_rejected_by_its_provider_is_not_saved() {
    let s = setup().await;
    s.validator.answer(
        Provider::ElevenLabs,
        KeyCheck::Rejected {
            reason: "401 Unauthorized: Invalid API key".into(),
        },
    );

    let result = s
        .studio
        .save_api_key(Provider::ElevenLabs, "sk_9f2c4e1b7a6d")
        .await;

    match result {
        Err(SaveApiKeyError::Rejected { reason }) => {
            assert_eq!(reason, "401 Unauthorized: Invalid API key");
        }
        other => panic!("expected Rejected, got {other:?}"),
    }
    let statuses = s.studio.api_keys().await.unwrap();
    assert_eq!(
        state_of(&statuses, Provider::ElevenLabs),
        ApiKeyState::Empty
    );
}

#[tokio::test]
async fn a_key_is_not_saved_while_its_provider_cannot_be_reached() {
    let s = setup().await;
    s.validator.answer(
        Provider::Fal,
        KeyCheck::Unavailable {
            reason: "could not connect to the provider".into(),
        },
    );

    let result = s.studio.save_api_key(Provider::Fal, "fal-key-c0de").await;

    assert!(matches!(
        result,
        Err(SaveApiKeyError::ProviderUnavailable { reason }) if reason == "could not connect to the provider"
    ));
    let statuses = s.studio.api_keys().await.unwrap();
    assert_eq!(state_of(&statuses, Provider::Fal), ApiKeyState::Empty);
}

#[tokio::test]
async fn an_empty_key_is_refused_without_asking_the_provider() {
    let s = setup().await;

    let result = s.studio.save_api_key(Provider::YouTube, "  \n").await;

    assert!(matches!(result, Err(SaveApiKeyError::Empty)));
    assert!(s.validator.checks().is_empty());
}

#[tokio::test]
async fn replacing_a_key_overwrites_it_and_a_rejected_replacement_keeps_the_old_one() {
    let s = setup().await;
    s.studio
        .save_api_key(Provider::Anthropic, ANTHROPIC_KEY)
        .await
        .unwrap();

    s.studio
        .save_api_key(Provider::Anthropic, "  sk-ant-api03-rotated-key-ZZ99\n")
        .await
        .unwrap();
    s.validator.answer(
        Provider::Anthropic,
        KeyCheck::Rejected {
            reason: "401 Unauthorized: invalid x-api-key".into(),
        },
    );
    let refused = s
        .studio
        .save_api_key(Provider::Anthropic, "sk-ant-typo-0000")
        .await;

    assert!(matches!(refused, Err(SaveApiKeyError::Rejected { .. })));
    let statuses = s.studio.api_keys().await.unwrap();
    assert_eq!(
        state_of(&statuses, Provider::Anthropic),
        ApiKeyState::Saved {
            masked: "••••••••ZZ99".into(),
            quota_used_percent: None,
            region: None,
        }
    );
    let key = s
        .studio
        .api_key(Provider::Anthropic)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(key.expose(), "sk-ant-api03-rotated-key-ZZ99");
}

#[tokio::test]
async fn the_plaintext_key_never_reaches_the_database() {
    let s = setup().await;
    s.studio
        .save_api_key(Provider::Anthropic, ANTHROPIC_KEY)
        .await
        .unwrap();

    // Every column of every stored key, as text and as raw bytes.
    let rows: Vec<String> = sqlx::query_scalar("SELECT t::text FROM provider_accounts t")
        .fetch_all(&s.pool)
        .await
        .unwrap();
    let bytes: Vec<Vec<u8>> = sqlx::query_scalar("SELECT ciphertext FROM provider_accounts")
        .fetch_all(&s.pool)
        .await
        .unwrap();

    assert_eq!(rows.len(), 1);
    assert!(!rows[0].contains(ANTHROPIC_KEY), "{}", rows[0]);
    assert!(!rows[0].contains("7Qx2"), "not even the masked suffix");
    let plaintext = ANTHROPIC_KEY.as_bytes();
    assert!(
        !bytes[0]
            .windows(plaintext.len())
            .any(|window| window == plaintext)
    );
    let key = s
        .studio
        .api_key(Provider::Anthropic)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(key.expose(), ANTHROPIC_KEY);
}

#[tokio::test]
async fn keys_saved_under_another_master_key_must_be_entered_again() {
    let s = setup().await;
    s.studio
        .save_api_key(Provider::Anthropic, ANTHROPIC_KEY)
        .await
        .unwrap();

    let restored = Studio::new(s.pool.clone())
        .with_master_key(MasterKey::generate())
        .with_key_validator(s.validator.clone());

    let statuses = restored.api_keys().await.unwrap();
    assert_eq!(state_of(&statuses, Provider::Anthropic), ApiKeyState::Empty);
    assert!(
        restored
            .api_key(Provider::Anthropic)
            .await
            .unwrap()
            .is_none()
    );

    // The original master key still reads it.
    let same = Studio::new(s.pool.clone()).with_master_key(s.master_key.clone());
    assert!(same.api_key(Provider::Anthropic).await.unwrap().is_some());
}

#[tokio::test]
async fn a_key_near_its_quota_shows_a_quota_warning() {
    let s = setup().await;
    s.validator.answer(
        Provider::ElevenLabs,
        KeyCheck::Valid {
            quota_used_percent: Some(82),
        },
    );
    s.validator.answer(
        Provider::YouTube,
        KeyCheck::Valid {
            quota_used_percent: Some(40),
        },
    );

    let elevenlabs = s
        .studio
        .save_api_key(Provider::ElevenLabs, "sk_live_elevenlabs_a1b2")
        .await
        .unwrap();
    let youtube = s
        .studio
        .save_api_key(Provider::YouTube, "AIzaSyD-youtube-key-Y7tt")
        .await
        .unwrap();

    assert!(elevenlabs.quota_warning());
    assert!(!youtube.quota_warning());
    assert_eq!(
        elevenlabs.state,
        ApiKeyState::Saved {
            masked: "••••••••a1b2".into(),
            quota_used_percent: Some(82),
            region: None,
        }
    );
}

#[test]
fn master_key_is_32_bytes_of_hex() {
    let hex = "00112233445566778899aabbccddeeff00112233445566778899AABBCCDDEEFF";
    assert!(MasterKey::from_hex(hex).is_ok());
    assert!(MasterKey::from_hex(&format!("  {hex}\n")).is_ok());
    assert!(MasterKey::from_hex("abcd").is_err());
    assert!(MasterKey::from_hex(&"zz".repeat(32)).is_err());
    assert_eq!(
        format!("{:?}", MasterKey::from_hex(hex).unwrap()),
        "MasterKey(..)"
    );
}

const AZURE_KEY: &str = "4f1c0d2e3b5a69788c1d2e3f4a5b6c7d9fA3";

#[tokio::test]
async fn an_azure_speech_key_is_saved_with_its_region_and_shown_masked() {
    let s = setup().await;

    let saved = s
        .studio
        .save_api_key_in_region(Provider::AzureSpeech, AZURE_KEY, Some(" SouthEastAsia "))
        .await
        .unwrap();

    let expected = ApiKeyState::Saved {
        masked: "••••••••9fA3".into(),
        quota_used_percent: None,
        region: Some("southeastasia".into()),
    };
    assert_eq!(saved.state, expected);
    let statuses = s.studio.api_keys().await.unwrap();
    assert_eq!(state_of(&statuses, Provider::AzureSpeech), expected);
    assert_eq!(
        s.studio
            .api_key(Provider::AzureSpeech)
            .await
            .unwrap()
            .map(|key| key.expose().to_owned()),
        Some(AZURE_KEY.to_owned())
    );
    // The key is encrypted; the region is plain config next to it.
    let (ciphertext, region): (Vec<u8>, Option<String>) =
        sqlx::query_as("SELECT ciphertext, region FROM provider_accounts WHERE provider = 'azure'")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert!(
        !ciphertext
            .windows(AZURE_KEY.len())
            .any(|window| window == AZURE_KEY.as_bytes())
    );
    assert_eq!(region.as_deref(), Some("southeastasia"));
}

#[tokio::test]
async fn an_azure_speech_key_without_a_valid_region_is_not_checked_or_saved() {
    let s = setup().await;

    for region in [
        None,
        Some(""),
        Some("south east asia"),
        Some("evil.example.com"),
    ] {
        let result = s
            .studio
            .save_api_key_in_region(Provider::AzureSpeech, AZURE_KEY, region)
            .await;
        assert!(
            matches!(result, Err(SaveApiKeyError::Region)),
            "{region:?}: {result:?}"
        );
    }

    assert!(s.validator.checks().is_empty());
    let statuses = s.studio.api_keys().await.unwrap();
    assert_eq!(
        state_of(&statuses, Provider::AzureSpeech),
        ApiKeyState::Empty
    );
}

#[tokio::test]
async fn a_region_is_ignored_for_providers_whose_keys_work_everywhere() {
    let s = setup().await;

    let saved = s
        .studio
        .save_api_key_in_region(Provider::Anthropic, ANTHROPIC_KEY, Some("southeastasia"))
        .await
        .unwrap();

    assert!(matches!(
        saved.state,
        ApiKeyState::Saved { region: None, .. }
    ));
}
