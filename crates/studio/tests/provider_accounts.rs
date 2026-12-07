//! Provider Accounts (spec #54, US 1–6; ADR-0005 as amended): several
//! named keys per provider, exactly one active, switched only by the
//! Operator. Driven through Studio with a stand-in key validator and a
//! voice catalog that records the key each call used.

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use aes_gcm::{Aes256Gcm, Key};
use db::testing::TestDb;
use providers::keys::{KeyCheck, StandInKeyValidator};
use providers::voices::StandInVoiceCatalog;
use studio::{
    Language, MAIN_ACCOUNT_LABEL, MasterKey, Provider, ProviderAccount, ProviderAccountError,
    Studio,
};

const FAL_PRIBADI: &str = "fal-pribadi-3f9a1c0d2e4b-c0de";
const FAL_KANTOR: &str = "fal-kantor-8b7d6e5f4a3b-7a41";
const ELEVENLABS_PRIBADI: &str = "sk_pribadi_5e1f0c9a8b7d6e5f";
const ELEVENLABS_KANTOR: &str = "sk_kantor_0e9f8a7b6c5d4e3f";

struct Setup {
    _db: TestDb,
    validator: StandInKeyValidator,
    catalog: StandInVoiceCatalog,
    studio: Studio,
}

async fn setup() -> Setup {
    let (test_db, pool) = TestDb::migrated().await;
    let validator = StandInKeyValidator::new();
    let catalog = StandInVoiceCatalog::new();
    let studio = Studio::new(pool)
        .with_master_key(MasterKey::generate())
        .with_key_validator(validator.clone())
        .with_voice_catalog(catalog.clone());
    Setup {
        _db: test_db,
        validator,
        catalog,
        studio,
    }
}

impl Setup {
    async fn add(&self, provider: Provider, label: &str, key: &str) -> ProviderAccount {
        self.studio
            .add_provider_account(provider, label, key, None)
            .await
            .unwrap()
    }

    async fn labels(&self, provider: Provider) -> Vec<(String, bool)> {
        self.studio
            .provider_accounts(provider)
            .await
            .unwrap()
            .into_iter()
            .map(|account| (account.label, account.active))
            .collect()
    }

    async fn fal_key(&self) -> Option<String> {
        self.studio
            .key_store()
            .api_key(Provider::Fal)
            .await
            .unwrap()
    }
}

/// Seals `key` the way keys were sealed before Provider Accounts: the
/// provider slug alone as associated data.
fn seal_like_before(master_key: &MasterKey, slug: &str, key: &str) -> (Vec<u8>, Vec<u8>) {
    let bytes: Vec<u8> = (0..32)
        .map(|i| u8::from_str_radix(&master_key.to_hex()[i * 2..i * 2 + 2], 16).unwrap())
        .collect();
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&bytes));
    let nonce = Aes256Gcm::generate_nonce(OsRng);
    let ciphertext = cipher
        .encrypt(
            &nonce,
            Payload {
                msg: key.as_bytes(),
                aad: slug.as_bytes(),
            },
        )
        .unwrap();
    (nonce.to_vec(), ciphertext)
}

#[tokio::test]
async fn the_migration_turns_every_saved_key_into_an_active_account_named_utama() {
    let (_db, pool) = TestDb::migrated_before("provider accounts").await;
    let master_key = MasterKey::generate();
    let saved = [
        ("fal", FAL_PRIBADI, None, Some(40_i16)),
        (
            "azure",
            "4f1c0d2e3b5a69788c1d2e3f4a5b9fA3",
            Some("southeastasia"),
            None,
        ),
        (
            "claude_subscription",
            "sk-ant-oat01-subscription-token-T0kn",
            None,
            None,
        ),
    ];
    for (slug, key, region, quota) in saved {
        let (nonce, ciphertext) = seal_like_before(&master_key, slug, key);
        sqlx::query(
            "INSERT INTO provider_keys (provider, nonce, ciphertext, quota_used_percent, \
             checked_at, region) VALUES ($1, $2, $3, $4, now(), $5)",
        )
        .bind(slug)
        .bind(nonce)
        .bind(ciphertext)
        .bind(quota)
        .bind(region)
        .execute(&pool)
        .await
        .unwrap();
    }

    db::migrate(&pool).await.unwrap();

    let studio = Studio::new(pool.clone()).with_master_key(master_key.clone());
    for (provider, key, region, quota) in [
        (Provider::Fal, FAL_PRIBADI, None, Some(40)),
        (
            Provider::AzureSpeech,
            "4f1c0d2e3b5a69788c1d2e3f4a5b9fA3",
            Some("southeastasia"),
            None,
        ),
        (
            Provider::ClaudeSubscription,
            "sk-ant-oat01-subscription-token-T0kn",
            None,
            None,
        ),
    ] {
        let accounts = studio.provider_accounts(provider).await.unwrap();
        assert_eq!(accounts.len(), 1, "{provider:?}");
        let account = &accounts[0];
        assert_eq!(account.label, MAIN_ACCOUNT_LABEL);
        assert_eq!(account.label, "Utama");
        assert!(account.active);
        assert_eq!(account.region.as_deref(), region);
        assert_eq!(account.quota_used_percent, quota);
        let used = studio.key_store().api_key(provider).await.unwrap();
        assert_eq!(used.as_deref(), Some(key), "{provider:?}");
    }
    assert!(
        studio
            .provider_accounts(Provider::YouTube)
            .await
            .unwrap()
            .is_empty()
    );

    // Read again by a fresh Studio: the key is now sealed to its account and
    // still decrypts.
    let again = Studio::new(pool.clone()).with_master_key(master_key);
    assert_eq!(
        again
            .api_key(Provider::Fal)
            .await
            .unwrap()
            .unwrap()
            .expose(),
        FAL_PRIBADI
    );
    let old_table: Option<String> = sqlx::query_scalar("SELECT to_regclass('provider_keys')::text")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(old_table, None, "provider_keys is dropped");
}

#[tokio::test]
async fn the_first_account_of_a_provider_becomes_active_and_later_ones_are_added_inactive() {
    let s = setup().await;

    let first = s.add(Provider::Fal, "Pribadi", FAL_PRIBADI).await;
    let second = s.add(Provider::Fal, " Kantor ", FAL_KANTOR).await;

    assert!(first.active);
    assert!(!second.active);
    assert_eq!(second.label, "Kantor");
    assert_eq!(second.masked.as_deref(), Some("••••••••7a41"));
    assert_eq!(
        s.labels(Provider::Fal).await,
        vec![("Pribadi".into(), true), ("Kantor".into(), false)]
    );
    assert_eq!(s.fal_key().await.as_deref(), Some(FAL_PRIBADI));
    assert_eq!(
        s.studio
            .active_account(Provider::Fal)
            .await
            .unwrap()
            .map(|a| a.label),
        Some("Pribadi".into())
    );
    assert_eq!(s.validator.checks(), vec![Provider::Fal, Provider::Fal]);
}

#[tokio::test]
async fn an_account_the_provider_rejects_is_not_saved_and_the_reason_is_given() {
    let s = setup().await;
    s.add(Provider::Fal, "Pribadi", FAL_PRIBADI).await;
    s.validator.answer(
        Provider::Fal,
        KeyCheck::Rejected {
            reason: "401 Unauthorized: invalid key".into(),
        },
    );

    let refused = s
        .studio
        .add_provider_account(Provider::Fal, "Kantor", FAL_KANTOR, None)
        .await;

    match refused {
        Err(ProviderAccountError::Rejected { reason }) => {
            assert_eq!(reason, "401 Unauthorized: invalid key");
        }
        other => panic!("expected Rejected, got {other:?}"),
    }
    assert_eq!(
        s.labels(Provider::Fal).await,
        vec![("Pribadi".into(), true)]
    );
}

#[tokio::test]
async fn activating_an_account_makes_the_next_call_to_its_provider_use_its_key() {
    let s = setup().await;
    s.add(Provider::ElevenLabs, "Pribadi", ELEVENLABS_PRIBADI)
        .await;
    let kantor = s
        .add(Provider::ElevenLabs, "Kantor", ELEVENLABS_KANTOR)
        .await;
    s.studio
        .narrator_voices(Language::Indonesian)
        .await
        .unwrap();

    let activated = s.studio.activate_provider_account(kantor.id).await.unwrap();
    s.studio
        .narrator_voices(Language::Indonesian)
        .await
        .unwrap();

    assert!(activated.active);
    assert_eq!(
        s.catalog.keys_used(),
        vec![ELEVENLABS_PRIBADI.to_owned(), ELEVENLABS_KANTOR.to_owned()]
    );
    assert_eq!(
        s.labels(Provider::ElevenLabs).await,
        vec![("Pribadi".into(), false), ("Kantor".into(), true)]
    );
    let active = s
        .studio
        .key_store()
        .active_account(Provider::ElevenLabs)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(active.label, "Kantor");
    assert_eq!(active.id, kantor.id);
}

#[tokio::test]
async fn labels_are_unique_within_a_provider_but_not_across_providers() {
    let s = setup().await;
    s.add(Provider::Fal, "Pribadi", FAL_PRIBADI).await;

    let taken = s
        .studio
        .add_provider_account(Provider::Fal, "pribadi", FAL_KANTOR, None)
        .await;
    let other_provider = s
        .studio
        .add_provider_account(Provider::ElevenLabs, "Pribadi", ELEVENLABS_PRIBADI, None)
        .await;
    let empty = s
        .studio
        .add_provider_account(Provider::Fal, "  ", FAL_KANTOR, None)
        .await;

    assert!(
        matches!(taken, Err(ProviderAccountError::LabelTaken)),
        "{taken:?}"
    );
    assert!(other_provider.is_ok());
    assert!(matches!(empty, Err(ProviderAccountError::LabelMissing)));
    // Neither refusal asked fal.ai.
    assert_eq!(
        s.validator.checks(),
        vec![Provider::Fal, Provider::ElevenLabs]
    );
}

#[tokio::test]
async fn renaming_keeps_the_key_and_refuses_a_label_already_taken() {
    let s = setup().await;
    let pribadi = s.add(Provider::Fal, "Pribadi", FAL_PRIBADI).await;
    s.add(Provider::Fal, "Kantor", FAL_KANTOR).await;

    let renamed = s
        .studio
        .rename_provider_account(pribadi.id, "Rumah")
        .await
        .unwrap();
    let taken = s.studio.rename_provider_account(pribadi.id, "KANTOR").await;

    assert_eq!(renamed.label, "Rumah");
    assert!(matches!(taken, Err(ProviderAccountError::LabelTaken)));
    assert_eq!(s.fal_key().await.as_deref(), Some(FAL_PRIBADI));
}

#[tokio::test]
async fn replacing_an_accounts_key_tests_it_first_and_a_rejected_key_keeps_the_old_one() {
    let s = setup().await;
    s.add(Provider::Fal, "Pribadi", FAL_PRIBADI).await;
    let kantor = s.add(Provider::Fal, "Kantor", FAL_KANTOR).await;
    s.studio.activate_provider_account(kantor.id).await.unwrap();

    let replaced = s
        .studio
        .replace_provider_account_key(kantor.id, "fal-kantor-rotated-0000-ZZ99", None)
        .await
        .unwrap();
    s.validator.answer(
        Provider::Fal,
        KeyCheck::Rejected {
            reason: "401 Unauthorized".into(),
        },
    );
    let refused = s
        .studio
        .replace_provider_account_key(kantor.id, "fal-typo", None)
        .await;

    assert_eq!(replaced.masked.as_deref(), Some("••••••••ZZ99"));
    assert!(matches!(
        refused,
        Err(ProviderAccountError::Rejected { .. })
    ));
    assert_eq!(
        s.fal_key().await.as_deref(),
        Some("fal-kantor-rotated-0000-ZZ99")
    );
}

#[tokio::test]
async fn the_active_account_cannot_be_deleted_while_the_provider_has_others() {
    let s = setup().await;
    let pribadi = s.add(Provider::Fal, "Pribadi", FAL_PRIBADI).await;
    let kantor = s.add(Provider::Fal, "Kantor", FAL_KANTOR).await;

    let refused = s.studio.delete_provider_account(pribadi.id).await;
    assert!(
        matches!(refused, Err(ProviderAccountError::ActiveAccountInUse)),
        "{refused:?}"
    );

    s.studio.delete_provider_account(kantor.id).await.unwrap();
    assert_eq!(
        s.labels(Provider::Fal).await,
        vec![("Pribadi".into(), true)]
    );

    // The only account can go; the provider is then without a key.
    s.studio.delete_provider_account(pribadi.id).await.unwrap();
    assert!(s.labels(Provider::Fal).await.is_empty());
    assert_eq!(s.fal_key().await, None);
    assert!(matches!(
        s.studio.delete_provider_account(pribadi.id).await,
        Err(ProviderAccountError::NotFound)
    ));
}

#[tokio::test]
async fn an_azure_account_is_tested_and_saved_in_its_own_region() {
    let s = setup().await;
    s.studio
        .add_provider_account(
            Provider::AzureSpeech,
            "Pribadi",
            "4f1c0d2e3b5a69788c1d2e3f4a5b9fA3",
            Some("southeastasia"),
        )
        .await
        .unwrap();

    let second = s
        .studio
        .add_provider_account(
            Provider::AzureSpeech,
            "Kantor",
            "9c8b7a6f5e4d3c2b1a0f9e8d7c6b5a4f",
            Some(" WestEurope "),
        )
        .await
        .unwrap();
    let no_region = s
        .studio
        .add_provider_account(Provider::AzureSpeech, "Lain", "0a1b2c3d4e5f6a7b8c9d", None)
        .await;

    assert_eq!(second.region.as_deref(), Some("westeurope"));
    assert!(matches!(no_region, Err(ProviderAccountError::Region)));
    assert_eq!(
        s.studio
            .key_store()
            .region(Provider::AzureSpeech)
            .await
            .unwrap()
            .as_deref(),
        Some("southeastasia")
    );
}

#[tokio::test]
async fn the_telegram_bot_stays_a_single_account() {
    let s = setup().await;
    s.studio
        .save_api_key(Provider::Telegram, "123456:bot-token-first-ABCD")
        .await
        .unwrap();

    let second = s
        .studio
        .add_provider_account(Provider::Telegram, "Kedua", "654321:bot-token-other", None)
        .await;

    assert!(matches!(second, Err(ProviderAccountError::SingleAccount)));
}

#[tokio::test]
async fn the_setup_wizard_saves_each_key_as_the_providers_active_utama_account() {
    let s = setup().await;

    s.studio
        .save_api_key(Provider::Fal, FAL_PRIBADI)
        .await
        .unwrap();
    s.studio
        .save_api_key(Provider::ElevenLabs, ELEVENLABS_PRIBADI)
        .await
        .unwrap();
    // Entering a key again in the wizard replaces the active account's key.
    s.studio
        .save_api_key(Provider::Fal, FAL_KANTOR)
        .await
        .unwrap();

    assert_eq!(s.labels(Provider::Fal).await, vec![("Utama".into(), true)]);
    assert_eq!(
        s.labels(Provider::ElevenLabs).await,
        vec![("Utama".into(), true)]
    );
    assert_eq!(s.fal_key().await.as_deref(), Some(FAL_KANTOR));
    let lists = s.studio.all_provider_accounts().await.unwrap();
    let providers: Vec<_> = lists
        .iter()
        .map(|list| list.provider)
        .filter(|provider| *provider != Provider::CustomLlm)
        .collect();
    assert_eq!(providers, Provider::ALL);
}

#[tokio::test]
async fn runware_accounts_are_tested_activated_and_listed_and_a_rejected_key_is_not_saved() {
    const RUNWARE_PRIBADI: &str = "rw-pribadi-1a2b3c4d5e6f-rW9t";
    const RUNWARE_KANTOR: &str = "rw-kantor-6f5e4d3c2b1a-k4N7";
    const RUNWARE_REVOKED: &str = "rw-revoked-000000000000-dead";
    let s = setup().await;
    s.add(Provider::Runware, "Pribadi", RUNWARE_PRIBADI).await;
    let kantor = s.add(Provider::Runware, "Kantor", RUNWARE_KANTOR).await;
    s.validator.answer(
        Provider::Runware,
        KeyCheck::Rejected {
            reason: "401 Unauthorized: Invalid API key. Get one at https://runware.ai/signup"
                .into(),
        },
    );

    let refused = s
        .studio
        .add_provider_account(Provider::Runware, "Lama", RUNWARE_REVOKED, None)
        .await;
    s.studio.activate_provider_account(kantor.id).await.unwrap();

    assert!(
        matches!(refused, Err(ProviderAccountError::Rejected { .. })),
        "{refused:?}"
    );
    assert_eq!(
        s.validator.checks(),
        vec![Provider::Runware, Provider::Runware, Provider::Runware]
    );
    assert_eq!(
        s.labels(Provider::Runware).await,
        vec![("Pribadi".into(), false), ("Kantor".into(), true)]
    );
    assert_eq!(
        s.studio
            .key_store()
            .api_key(Provider::Runware)
            .await
            .unwrap()
            .as_deref(),
        Some(RUNWARE_KANTOR)
    );
    // Listed on the API Keys tab right after Google Gemini (S8-01).
    let listed = s.studio.all_provider_accounts().await.unwrap();
    let google = listed
        .iter()
        .position(|list| list.provider == Provider::Google)
        .unwrap();
    assert_eq!(listed[google + 1].provider, Provider::Runware);
    assert_eq!(listed[google + 1].accounts.len(), 2);
}
