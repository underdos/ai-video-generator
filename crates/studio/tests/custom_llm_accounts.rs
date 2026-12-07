//! LLM Custom accounts (spec #64, US 11–13): the Operator's own
//! OpenAI-compatible endpoints, saved as Provider Accounts with a base URL,
//! a model and an optional API key, each tested before it is saved. Driven
//! through Studio with a stand-in key validator.

use db::testing::TestDb;
use providers::keys::StandInKeyValidator;
use providers::openai_compat::EndpointCheck;
use studio::{CustomLlmFields, MasterKey, Provider, ProviderAccount, ProviderAccountError, Studio};

const KEY: &str = "sk-gpu-kantor-9a8b7c6d5e4f-Lk7Q";

struct Setup {
    _db: TestDb,
    pool: sqlx::PgPool,
    validator: StandInKeyValidator,
    studio: Studio,
}

async fn setup() -> Setup {
    let (test_db, pool) = TestDb::migrated().await;
    let validator = StandInKeyValidator::new();
    let studio = Studio::new(pool.clone())
        .with_master_key(MasterKey::generate())
        .with_key_validator(validator.clone());
    Setup {
        _db: test_db,
        pool,
        validator,
        studio,
    }
}

fn fields<'a>(
    label: &'a str,
    base_url: &'a str,
    model: &'a str,
    api_key: Option<&'a str>,
) -> CustomLlmFields<'a> {
    CustomLlmFields {
        label,
        base_url,
        model,
        api_key,
    }
}

impl Setup {
    async fn add(&self, fields: CustomLlmFields<'_>) -> ProviderAccount {
        self.studio.add_custom_llm_account(fields).await.unwrap()
    }

    async fn accounts(&self) -> Vec<ProviderAccount> {
        self.studio
            .provider_accounts(Provider::CustomLlm)
            .await
            .unwrap()
    }

    /// (base URL, model, key) of every endpoint checked so far.
    fn checked(&self) -> Vec<(String, String, Option<String>)> {
        self.validator
            .endpoints_checked()
            .into_iter()
            .map(|endpoint| {
                (
                    endpoint.base_url().to_owned(),
                    endpoint.model().to_owned(),
                    endpoint.api_key().map(str::to_owned),
                )
            })
            .collect()
    }
}

#[tokio::test]
async fn the_migration_adds_base_url_and_model_and_leaves_other_accounts_as_they_were() {
    let (_db, pool) = TestDb::migrated_before("custom llm accounts").await;
    for (provider, label, region, active) in [
        ("fal", "Utama", None, true),
        ("fal", "Kantor", None, false),
        ("azure", "Utama", Some("southeastasia"), true),
        ("claude_subscription", "Utama", None, true),
    ] {
        sqlx::query(
            "INSERT INTO provider_accounts (provider, label, nonce, ciphertext, region, \
             checked_at, active) VALUES ($1, $2, '\\x01', '\\x02', $3, now(), $4)",
        )
        .bind(provider)
        .bind(label)
        .bind(region)
        .bind(active)
        .execute(&pool)
        .await
        .unwrap();
    }
    let rows = "SELECT to_jsonb(a) - 'base_url' - 'model' FROM provider_accounts a ORDER BY id";
    let before: Vec<serde_json::Value> = sqlx::query_scalar(rows).fetch_all(&pool).await.unwrap();

    db::migrate(&pool).await.unwrap();

    let columns: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT column_name::TEXT, data_type::TEXT, is_nullable::TEXT \
         FROM information_schema.columns \
         WHERE table_name = 'provider_accounts' AND column_name IN ('base_url', 'model') \
         ORDER BY column_name",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        columns,
        [
            ("base_url".into(), "text".into(), "YES".into()),
            ("model".into(), "text".into(), "YES".into()),
        ]
    );
    let after: Vec<serde_json::Value> = sqlx::query_scalar(rows).fetch_all(&pool).await.unwrap();
    assert_eq!(after, before);
    let endpoints: Vec<(Option<String>, Option<String>)> =
        sqlx::query_as("SELECT base_url, model FROM provider_accounts")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert!(endpoints.iter().all(|endpoint| *endpoint == (None, None)));
}

#[tokio::test]
async fn an_account_without_a_key_is_tested_and_saved_with_its_base_url_and_model() {
    let s = setup().await;

    let account = s
        .add(fields(
            "Server rumah",
            " http://10.0.0.5:8000/ ",
            "qwen3-vl-32b",
            None,
        ))
        .await;

    assert_eq!(
        s.checked(),
        [(
            "http://10.0.0.5:8000/v1".to_owned(),
            "qwen3-vl-32b".to_owned(),
            None
        )]
    );
    assert_eq!(account.provider, Provider::CustomLlm);
    assert_eq!(account.label, "Server rumah");
    assert!(account.active);
    assert_eq!(account.base_url.as_deref(), Some("http://10.0.0.5:8000/v1"));
    assert_eq!(account.model.as_deref(), Some("qwen3-vl-32b"));
    assert!(account.keyless);
    assert_eq!(account.masked, None);
    assert_eq!(s.accounts().await, [account]);
    let key = s
        .studio
        .key_store()
        .api_key(Provider::CustomLlm)
        .await
        .unwrap();
    assert_eq!(key.as_deref(), Some(""));
}

#[tokio::test]
async fn an_account_with_a_key_is_tested_with_it_and_keeps_it_encrypted() {
    let s = setup().await;

    let account = s
        .add(fields(
            "GPU kantor",
            "https://llm.kantor.example/v1",
            "llama-3.1-8b-instruct",
            Some(KEY),
        ))
        .await;

    assert_eq!(
        s.checked(),
        [(
            "https://llm.kantor.example/v1".to_owned(),
            "llama-3.1-8b-instruct".to_owned(),
            Some(KEY.to_owned())
        )]
    );
    assert!(!account.keyless);
    assert_eq!(account.masked.as_deref(), Some("••••••••Lk7Q"));
    let key = s
        .studio
        .key_store()
        .api_key(Provider::CustomLlm)
        .await
        .unwrap();
    assert_eq!(key.as_deref(), Some(KEY));
    let stored: Vec<u8> = sqlx::query_scalar("SELECT ciphertext FROM provider_accounts")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert!(!String::from_utf8_lossy(&stored).contains(KEY));
}

#[tokio::test]
async fn an_endpoint_that_fails_its_test_is_refused_with_why_and_not_saved() {
    let s = setup().await;
    let cases = [
        (
            EndpointCheck::Rejected {
                reason: "401 Unauthorized".into(),
            },
            "Rejected",
        ),
        (
            EndpointCheck::Unreachable {
                reason: "Connection refused (os error 111)".into(),
            },
            "Unreachable",
        ),
        (
            EndpointCheck::ModelMissing {
                model: "qwen3-vl-8b".into(),
                available: vec!["qwen3-vl-32b".into(), "llama-3.1-8b-instruct".into()],
            },
            "ModelMissing",
        ),
        (
            EndpointCheck::NoJsonSchema {
                reason: "the answer is not the JSON asked for".into(),
            },
            "NoJsonSchema",
        ),
    ];
    for (answer, case) in cases {
        s.validator.answer_endpoint(answer);

        let error = s
            .studio
            .add_custom_llm_account(fields(
                "Server rumah",
                "http://10.0.0.5:8000/v1",
                "qwen3-vl-8b",
                Some(KEY),
            ))
            .await
            .unwrap_err();

        match (case, &error) {
            ("Rejected", ProviderAccountError::Rejected { reason }) => {
                assert_eq!(reason, "401 Unauthorized");
            }
            ("Unreachable", ProviderAccountError::ProviderUnavailable { reason }) => {
                assert_eq!(reason, "Connection refused (os error 111)");
            }
            ("ModelMissing", ProviderAccountError::ModelMissing { model, available }) => {
                assert_eq!(model, "qwen3-vl-8b");
                assert_eq!(available, &["qwen3-vl-32b", "llama-3.1-8b-instruct"]);
            }
            ("NoJsonSchema", ProviderAccountError::NoJsonSchema { reason }) => {
                assert_eq!(reason, "the answer is not the JSON asked for");
            }
            _ => panic!("{case}: {error:?}"),
        }
        assert_eq!(s.accounts().await, [], "{case}");
    }
}

#[tokio::test]
async fn a_base_url_that_is_not_http_or_an_empty_model_is_refused_before_testing() {
    let s = setup().await;

    let bad_url = s
        .studio
        .add_custom_llm_account(fields("Server", "10.0.0.5:8000", "qwen3", None))
        .await
        .unwrap_err();
    let no_model = s
        .studio
        .add_custom_llm_account(fields("Server", "http://10.0.0.5:8000", "  ", None))
        .await
        .unwrap_err();

    assert!(
        matches!(bad_url, ProviderAccountError::BaseUrl),
        "{bad_url:?}"
    );
    assert!(
        matches!(no_model, ProviderAccountError::ModelEmpty),
        "{no_model:?}"
    );
    assert_eq!(s.checked(), []);
    assert_eq!(s.accounts().await, []);
}

#[tokio::test]
async fn editing_the_name_alone_is_not_tested_but_a_new_endpoint_or_key_is() {
    let s = setup().await;
    let account = s
        .add(fields(
            "GPU kantor",
            "http://10.0.0.7:8000/v1",
            "qwen3-vl-32b",
            Some(KEY),
        ))
        .await;
    let checks = || s.checked().len();
    assert_eq!(checks(), 1);

    let renamed = s
        .studio
        .edit_custom_llm_account(
            account.id,
            fields(
                "GPU lantai 2",
                "http://10.0.0.7:8000/v1",
                "qwen3-vl-32b",
                None,
            ),
        )
        .await
        .unwrap();
    assert_eq!(renamed.label, "GPU lantai 2");
    assert_eq!(checks(), 1);

    // A new model is tested with the key the account already has.
    let edited = s
        .studio
        .edit_custom_llm_account(
            account.id,
            fields("GPU lantai 2", "http://10.0.0.7:8000", "qwen3-vl-8b", None),
        )
        .await
        .unwrap();
    assert_eq!(
        s.checked().last().cloned(),
        Some((
            "http://10.0.0.7:8000/v1".to_owned(),
            "qwen3-vl-8b".to_owned(),
            Some(KEY.to_owned())
        ))
    );
    assert_eq!(edited.model.as_deref(), Some("qwen3-vl-8b"));
    assert_eq!(edited.masked.as_deref(), Some("••••••••Lk7Q"));

    // A new key is tested, then replaces the old one.
    const NEW_KEY: &str = "sk-gpu-kantor-baru-0f1e2d3c4b5a-Nw2Z";
    s.studio
        .edit_custom_llm_account(
            account.id,
            fields(
                "GPU lantai 2",
                "http://10.0.0.7:8000/v1",
                "qwen3-vl-8b",
                Some(NEW_KEY),
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        s.checked().last().map(|checked| checked.2.clone()),
        Some(Some(NEW_KEY.to_owned()))
    );
    let key = s
        .studio
        .key_store()
        .api_key(Provider::CustomLlm)
        .await
        .unwrap();
    assert_eq!(key.as_deref(), Some(NEW_KEY));
}

#[tokio::test]
async fn an_edit_that_fails_its_test_keeps_the_account_as_it_was() {
    let s = setup().await;
    let account = s
        .add(fields(
            "Server rumah",
            "http://10.0.0.5:8000/v1",
            "qwen3-vl-32b",
            None,
        ))
        .await;
    s.validator.answer_endpoint(EndpointCheck::Unreachable {
        reason: "Connection refused (os error 111)".into(),
    });

    let error = s
        .studio
        .edit_custom_llm_account(
            account.id,
            fields(
                "Server baru",
                "http://10.0.0.9:8000/v1",
                "qwen3-vl-32b",
                None,
            ),
        )
        .await
        .unwrap_err();

    assert!(
        matches!(error, ProviderAccountError::ProviderUnavailable { .. }),
        "{error:?}"
    );
    assert_eq!(s.accounts().await, [account]);
}

#[tokio::test]
async fn several_accounts_are_kept_and_the_operator_activates_one() {
    let s = setup().await;
    let rumah = s
        .add(fields(
            "Server rumah",
            "http://10.0.0.5:8000/v1",
            "qwen3-vl-32b",
            None,
        ))
        .await;
    let kantor = s
        .add(fields(
            "GPU kantor",
            "http://10.0.0.7:8000/v1",
            "llama-3.1-8b-instruct",
            Some(KEY),
        ))
        .await;
    assert!(rumah.active);
    assert!(!kantor.active);

    s.studio.activate_provider_account(kantor.id).await.unwrap();

    let active: Vec<_> = s
        .accounts()
        .await
        .into_iter()
        .map(|account| (account.label, account.active))
        .collect();
    assert_eq!(
        active,
        [("Server rumah".into(), false), ("GPU kantor".into(), true)]
    );
    let key = s
        .studio
        .key_store()
        .api_key(Provider::CustomLlm)
        .await
        .unwrap();
    assert_eq!(key.as_deref(), Some(KEY));

    s.studio.delete_provider_account(rumah.id).await.unwrap();
    assert_eq!(s.accounts().await.len(), 1);
}

#[tokio::test]
async fn the_api_keys_tab_lists_llm_custom_before_elevenlabs() {
    let s = setup().await;

    let providers: Vec<_> = s
        .studio
        .all_provider_accounts()
        .await
        .unwrap()
        .into_iter()
        .map(|list| list.provider)
        .collect();

    let custom = providers.iter().position(|p| *p == Provider::CustomLlm);
    let elevenlabs = providers.iter().position(|p| *p == Provider::ElevenLabs);
    assert_eq!(custom.map(|i| i + 1), elevenlabs);
    assert!(!Provider::ALL.contains(&Provider::CustomLlm));
}

#[tokio::test]
async fn an_llm_custom_account_is_not_added_as_a_plain_key() {
    let s = setup().await;

    let error = s
        .studio
        .add_provider_account(Provider::CustomLlm, "Server", KEY, None)
        .await
        .unwrap_err();

    assert!(matches!(error, ProviderAccountError::BaseUrl), "{error:?}");
    assert_eq!(s.accounts().await, []);
}
