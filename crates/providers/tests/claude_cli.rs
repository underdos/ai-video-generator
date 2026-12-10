//! Seam 2: Claude through the Operator's subscription (ADR-0007), the Claude
//! Code CLI adapter against a fake `claude` executable that records how it
//! was started and prints a recorded result.
//!
//! `recorded/claude_cli/not_logged_in.json` and `auth_failed.json` are real
//! output of `claude` 2.1.336 run with an empty home (no login, and a token
//! that is not one). The others follow the same result shape with the
//! fields the CLI's own types define (`structured_output`, `api_error:
//! "usage_limit_reached"`); they are unverified until the Operator's live
//! check (#43).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use providers::claude::{ClaudeBackend, ClaudeBackends, ClaudeCli, TokenCheck, TokenChecker};
use providers::keys::ProviderEndpoints;
use providers::quality::{QualityChecker, QualityRequest, QualitySubject};
use providers::research::{TrendBrief, TrendSource};
use providers::writer::{
    BeatBrief, BriefAsset, BriefPart, BriefScene, PublishKitBrief, SceneBriefsBrief,
    SceneCodeBrief, SceneCodeFix, SceneFeedback, StoryBrief, Writer,
};
use providers::{
    AccountKey, BoxFuture, Cost, KeyStore, Media, Provider, ProviderAccountId, ProviderError,
};
use serde_json::Value;
use time::OffsetDateTime;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "sk-ant-oat01-Zq3vB7nM2kL9pX4tR8wY1cF6hJ0sD5gA2eU7iO3lK9mN4bV8xC1zQ8vZ";
const API_KEY: &str = "sk-ant-api03-Qx7rT2vW9yZ1bC3dF5gH7jK9mN1pR3sT5vX7zA9cE1gI3kM5oQ7sU9wY1";

/// The Operator's saved secrets and backend choice.
struct Keys {
    token: Option<&'static str>,
    backend: ClaudeBackend,
}

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        let key = match provider {
            Provider::ClaudeSubscription => self.token.map(str::to_owned),
            Provider::Anthropic => Some(API_KEY.to_owned()),
            _ => None,
        };
        Box::pin(std::future::ready(Ok(key)))
    }

    fn claude_backend(&self) -> BoxFuture<'_, Result<ClaudeBackend, ProviderError>> {
        let backend = self.backend;
        Box::pin(async move { Ok(backend) })
    }
}

fn keys(token: Option<&'static str>) -> Arc<dyn KeyStore> {
    Arc::new(Keys {
        token,
        backend: ClaudeBackend::Subscription,
    })
}

/// A fake `claude` that writes its arguments, environment, working
/// directory listing, and stdin next to itself, then prints `answer`.
struct FakeClaude {
    dir: PathBuf,
}

impl FakeClaude {
    fn answering(answer: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "fake-claude-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("answer.json"), answer).unwrap();
        let d = dir.display();
        let script = format!(
            "#!/bin/sh\n\
             /usr/bin/env > '{d}/env'\n\
             printf '%s\\0' \"$@\" > '{d}/args'\n\
             pwd > '{d}/cwd'\n\
             /bin/ls -A > '{d}/files'\n\
             /bin/cat > '{d}/stdin'\n\
             /bin/cat '{d}/answer.json'\n"
        );
        let program = dir.join("claude");
        std::fs::write(&program, script).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { dir }
    }

    fn program(&self) -> PathBuf {
        self.dir.join("claude")
    }

    fn cli(&self, token: Option<&'static str>) -> ClaudeCli {
        ClaudeCli::new(self.program(), keys(token))
            .with_now(Arc::new(|| datetime("2026-12-06T10:20:00Z")))
    }

    fn ran(&self) -> bool {
        self.dir.join("args").exists()
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(name)).unwrap()
    }

    fn args(&self) -> Vec<String> {
        let args = self.read("args");
        args.strip_suffix('\0')
            .unwrap_or(&args)
            .split('\0')
            .map(str::to_owned)
            .collect()
    }

    /// The value after `flag`.
    fn arg(&self, flag: &str) -> Option<String> {
        let args = self.args();
        let at = args.iter().position(|arg| arg == flag)?;
        args.get(at + 1).cloned()
    }

    fn env(&self) -> HashMap<String, String> {
        self.read("env")
            .lines()
            .filter_map(|line| line.split_once('='))
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect()
    }
}

impl Drop for FakeClaude {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn datetime(text: &str) -> OffsetDateTime {
    let number = |range: std::ops::Range<usize>| text[range].parse::<i64>().unwrap();
    let date = time::Date::from_calendar_date(
        number(0..4) as i32,
        time::Month::try_from(number(5..7) as u8).unwrap(),
        number(8..10) as u8,
    )
    .unwrap();
    date.with_hms(
        number(11..13) as u8,
        number(14..16) as u8,
        number(17..19) as u8,
    )
    .unwrap()
    .assume_utc()
}

fn recorded(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/recorded/claude_cli")
        .join(name);
    std::fs::read_to_string(path).unwrap()
}

fn brief() -> StoryBrief {
    StoryBrief {
        idea: "Jembatan yang runtuh tiga kali di malam yang sama".into(),
        content_direction: "Cerita misteri pedesaan Jawa".into(),
        language: "id".into(),
        duration_seconds: 60,
        word_budget: 150,
        beats: vec![
            BeatBrief {
                name: "Hook".into(),
                description: "Buka dengan misteri".into(),
                optional: false,
            },
            BeatBrief {
                name: "Payoff".into(),
                description: "Jawab misterinya".into(),
                optional: false,
            },
        ],
        avoid: vec![],
        characters: vec![],
        sound_effects: true,
        revision: None,
    }
}

#[tokio::test]
async fn a_story_comes_from_structured_output_charged_nothing_with_the_cli_estimate() {
    let fake = FakeClaude::answering(&recorded("story_ok.json"));

    let billed = fake.cli(Some(TOKEN)).write_story(&brief()).await.unwrap();

    assert_eq!(billed.value.title, "Jembatan yang Tak Pernah Selesai");
    assert_eq!(billed.value.scenes.len(), 2);
    assert_eq!(
        billed.value.scenes[1].lines[0].character.as_deref(),
        Some("Pak Darmo")
    );
    // Every Line comes with its delivery note, as on the API backend.
    let notes: Vec<Option<&str>> = billed
        .value
        .scenes
        .iter()
        .flat_map(|scene| &scene.lines)
        .map(|line| line.delivery.as_deref())
        .collect();
    assert_eq!(
        notes,
        [
            Some("Tenang, jeda sebelum \"runtuh\"."),
            Some("Berat dan pelan, seperti memperingatkan."),
            Some("Lirih, turunkan nada di akhir."),
        ]
    );
    assert_eq!(billed.provider, Provider::ClaudeSubscription);
    assert_eq!(billed.cost, Cost::ZERO);
    assert_eq!(billed.estimate, Some(Cost::from_micros(421_300)));

    let args = fake.args();
    assert_eq!(args[0], "-p");
    assert_eq!(fake.arg("--output-format").as_deref(), Some("json"));
    assert_eq!(fake.arg("--model").as_deref(), Some("claude-opus-5-5"));
    assert!(args.contains(&"--no-session-persistence".to_owned()));
    let schema: Value = serde_json::from_str(&fake.arg("--json-schema").unwrap()).unwrap();
    assert_eq!(
        schema.pointer("/properties/scenes/items/properties/beat/enum"),
        Some(&serde_json::json!(["Hook", "Payoff"]))
    );
    assert_eq!(
        schema.pointer("/properties/scenes/items/properties/lines/items/required"),
        Some(&serde_json::json!(["speaker", "text", "delivery"]))
    );
    // No tools, no settings files, no MCP servers, no slash commands.
    assert_eq!(fake.arg("--tools").as_deref(), Some(""));
    assert_eq!(fake.arg("--setting-sources").as_deref(), Some(""));
    assert!(args.contains(&"--strict-mcp-config".to_owned()));
    assert!(args.contains(&"--disable-slash-commands".to_owned()));
    assert_eq!(fake.arg("--permission-mode").as_deref(), Some("dontAsk"));
    assert!(!args.contains(&"--bare".to_owned()));
    assert!(!args.contains(&"--allowedTools".to_owned()));
    // The prompt goes on stdin.
    assert!(
        fake.read("stdin")
            .contains("Jembatan yang runtuh tiga kali")
    );
}

#[tokio::test]
async fn the_child_gets_the_subscription_token_and_a_home_of_its_own() {
    let fake = FakeClaude::answering(&recorded("story_ok.json"));

    fake.cli(Some(TOKEN)).write_story(&brief()).await.unwrap();

    let env = fake.env();
    assert_eq!(
        env.get("CLAUDE_CODE_OAUTH_TOKEN").map(String::as_str),
        Some(TOKEN)
    );
    assert!(!env.contains_key("ANTHROPIC_API_KEY"));
    assert!(!env.contains_key("ANTHROPIC_AUTH_TOKEN"));
    let home = env.get("HOME").unwrap();
    assert_ne!(Some(home), std::env::var("HOME").ok().as_ref());
    assert_eq!(
        env.get("CLAUDE_CONFIG_DIR"),
        Some(&format!("{home}/.claude"))
    );
    assert_eq!(env.get("TZ").map(String::as_str), Some("UTC"));
    // The working directory is the call's own, emptied afterwards.
    let cwd = fake.read("cwd");
    assert!(!Path::new(cwd.trim()).exists());
}

/// Run by [`anthropic_api_key_never_reaches_the_child`] in a process of its
/// own whose environment holds `ANTHROPIC_API_KEY`.
#[tokio::test]
#[ignore = "run by anthropic_api_key_never_reaches_the_child"]
async fn child_environment_without_api_key() {
    assert_eq!(
        std::env::var("ANTHROPIC_API_KEY").as_deref(),
        Ok(API_KEY),
        "the parent must hold an API key for this check to mean anything"
    );
    let fake = FakeClaude::answering(&recorded("story_ok.json"));
    fake.cli(Some(TOKEN)).write_story(&brief()).await.unwrap();
    let env = fake.env();
    assert!(!env.contains_key("ANTHROPIC_API_KEY"), "{env:?}");
    assert_eq!(
        env.get("CLAUDE_CODE_OAUTH_TOKEN").map(String::as_str),
        Some(TOKEN)
    );
}

#[test]
fn anthropic_api_key_never_reaches_the_child() {
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "child_environment_without_api_key",
            "--ignored",
            "--nocapture",
        ])
        .env("ANTHROPIC_API_KEY", API_KEY)
        .status()
        .unwrap();
    assert!(status.success());
}

#[tokio::test]
async fn an_answer_without_structured_output_is_a_failure() {
    let fake = FakeClaude::answering(&recorded("no_structured_output.json"));

    let error = fake
        .cli(Some(TOKEN))
        .write_story(&brief())
        .await
        .unwrap_err();

    assert!(error.message.contains("structured_output"), "{error}");
    assert_eq!(error.usage_limit_until, None);
}

#[tokio::test]
async fn the_usage_limit_reports_when_it_resets() {
    let fake = FakeClaude::answering(&recorded("usage_limit.json"));

    let error = fake
        .cli(Some(TOKEN))
        .write_story(&brief())
        .await
        .unwrap_err();

    // "resets 3pm (UTC)", read at 10:20 UTC; resumed a minute after.
    assert_eq!(
        error.usage_limit_until,
        Some(datetime("2026-12-06T15:01:00Z"))
    );
    assert!(error.retryable);
    assert!(error.message.contains("session limit"), "{error}");
}

#[tokio::test]
async fn the_usage_limit_names_the_account_whose_token_the_call_used() {
    /// A token saved as Provider Account 12.
    struct AccountKeys;
    impl KeyStore for AccountKeys {
        fn api_key(
            &self,
            _provider: Provider,
        ) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
            unreachable!("the CLI reads the token with its account")
        }
        fn account_key(
            &self,
            provider: Provider,
        ) -> BoxFuture<'_, Result<Option<AccountKey>, ProviderError>> {
            assert_eq!(provider, Provider::ClaudeSubscription);
            Box::pin(std::future::ready(Ok(Some(AccountKey {
                key: TOKEN.into(),
                account: Some(ProviderAccountId::from(12)),
            }))))
        }
    }
    let fake = FakeClaude::answering(&recorded("usage_limit.json"));

    let error = ClaudeCli::new(fake.program(), Arc::new(AccountKeys))
        .with_now(Arc::new(|| datetime("2026-12-06T10:20:00Z")))
        .write_story(&brief())
        .await
        .unwrap_err();

    assert!(error.usage_limit_until.is_some(), "{error:?}");
    assert_eq!(error.account, Some(ProviderAccountId::from(12)));
}

#[tokio::test]
async fn a_refused_token_is_a_fatal_error_that_names_settings() {
    for answer in ["auth_failed.json", "not_logged_in.json"] {
        let fake = FakeClaude::answering(&recorded(answer));

        let error = fake
            .cli(Some(TOKEN))
            .write_story(&brief())
            .await
            .unwrap_err();

        assert!(!error.retryable, "{answer}: {error}");
        assert!(error.message.contains("Settings → Claude"), "{error}");
        assert!(!error.message.contains(TOKEN));
    }
}

#[tokio::test]
async fn no_saved_token_never_starts_the_cli() {
    let fake = FakeClaude::answering(&recorded("story_ok.json"));

    let error = fake.cli(None).write_story(&brief()).await.unwrap_err();

    assert!(!error.retryable);
    assert!(error.message.contains("Settings → Claude"), "{error}");
    assert!(!fake.ran());
}

#[tokio::test]
async fn a_missing_cli_is_a_fatal_error() {
    let cli = ClaudeCli::new("/nonexistent/claude", keys(Some(TOKEN)));

    let error = cli.write_story(&brief()).await.unwrap_err();

    assert!(!error.retryable);
    assert!(error.message.contains("not installed"), "{error}");
}

#[tokio::test]
async fn the_publish_kit_is_written_by_sonnet() {
    let fake = FakeClaude::answering(&recorded("story_ok.json"));
    let kit = PublishKitBrief {
        idea: "Jembatan".into(),
        story_title: "Jembatan".into(),
        language: "id".into(),
        transcript: "Jembatan ini dibangun tiga kali.".into(),
    };

    // The fake answers a Story, which is not a Publish Kit.
    let _ = fake.cli(Some(TOKEN)).write_publish_kit(&kit).await;

    assert_eq!(fake.arg("--model").as_deref(), Some("claude-sonnet-5-5"));
    assert_eq!(fake.arg("--effort").as_deref(), Some("low"));
}

#[tokio::test]
async fn trend_research_may_search_the_web_and_only_that() {
    let fake = FakeClaude::answering(&recorded("trends_ok.json"));
    let brief = TrendBrief {
        content_direction: "Cerita misteri pedesaan Jawa".into(),
        language: "id".into(),
        region: "ID".into(),
        guidance: None,
        avoid: vec![],
        since: "2026-11-29T00:00:00Z".into(),
    };

    let billed = fake.cli(Some(TOKEN)).gather(&brief).await.unwrap();

    assert_eq!(fake.arg("--tools").as_deref(), Some("WebSearch"));
    assert_eq!(fake.arg("--allowedTools").as_deref(), Some("WebSearch"));
    assert_eq!(billed.value.signals.len(), 2, "duplicate URLs count once");
    assert_eq!(billed.value.sources_read, 9);
    assert_eq!(billed.cost, Cost::ZERO);
    assert_eq!(billed.estimate, Some(Cost::from_micros(73_100)));
}

#[tokio::test]
async fn the_quality_check_reads_its_frames_from_its_own_directory_only() {
    let fake = FakeClaude::answering(&recorded("quality_passed.json"));
    let frame = |byte: u8| Media {
        bytes: vec![0xFF, 0xD8, byte, 0xFF, 0xD9],
        extension: "jpg",
    };
    let request = QualityRequest {
        subject: QualitySubject::MotionClip,
        visual_description: "Jembatan beton setengah jadi di tengah kabut.".into(),
        style: String::new(),
        frames: vec![frame(1), frame(2)],
    };

    let billed = QualityChecker::check(&fake.cli(Some(TOKEN)), &request)
        .await
        .unwrap();

    assert!(billed.value.passed);
    assert_eq!(fake.arg("--tools").as_deref(), Some("Read"));
    assert_eq!(fake.arg("--allowedTools").as_deref(), Some("Read(./**)"));
    assert_eq!(
        fake.read("files").lines().collect::<Vec<_>>(),
        ["frame-1.jpg", "frame-2.jpg"]
    );
    let stdin = fake.read("stdin");
    assert!(stdin.contains("./frame-1.jpg") && stdin.contains("./frame-2.jpg"));
}

#[tokio::test]
async fn the_token_check_tells_valid_rejected_and_limited_apart() {
    let check = |answer: &str| {
        let fake = FakeClaude::answering(&recorded(answer));
        async move {
            let cli = fake.cli(None);
            let result = cli.check_token(TOKEN).await;
            (result, fake.env().get("CLAUDE_CODE_OAUTH_TOKEN").cloned())
        }
    };

    let (valid, token) = check("token_ok.json").await;
    assert_eq!(valid, TokenCheck::Valid);
    assert_eq!(token.as_deref(), Some(TOKEN), "the token being checked");
    assert!(matches!(
        check("auth_failed.json").await.0,
        TokenCheck::Rejected { reason } if reason.contains("401")
    ));
    assert_eq!(
        check("usage_limit.json").await.0,
        TokenCheck::LimitReached {
            resets_at: datetime("2026-12-06T15:01:00Z")
        }
    );
}

#[tokio::test]
async fn the_backend_choice_sends_each_call_to_its_adapter() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            include_str!("recorded/anthropic/story_ok.json"),
            "application/json",
        ))
        .mount(&server)
        .await;
    let endpoints = ProviderEndpoints::all_at(&server.uri());
    let backends = |backend: ClaudeBackend, fake: &FakeClaude| {
        let keys: Arc<dyn KeyStore> = Arc::new(Keys {
            token: Some(TOKEN),
            backend,
        });
        ClaudeBackends::new(
            &endpoints,
            keys.clone(),
            ClaudeCli::new(fake.program(), keys),
        )
    };

    let fake = FakeClaude::answering(&recorded("story_ok.json"));
    let by_api = backends(ClaudeBackend::ApiKey, &fake)
        .write_story(&brief())
        .await
        .unwrap();
    assert_eq!(by_api.provider, Provider::Anthropic);
    assert!(!fake.ran());
    assert_eq!(server.received_requests().await.unwrap().len(), 1);

    let by_subscription = backends(ClaudeBackend::Subscription, &fake)
        .write_story(&brief())
        .await
        .unwrap();
    assert_eq!(by_subscription.provider, Provider::ClaudeSubscription);
    assert!(fake.ran());
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

fn scene_briefs_brief() -> SceneBriefsBrief {
    let scene = |title: &str, visual: &str, lines: &[(Option<&str>, &str)]| BriefScene {
        title: title.into(),
        visual_description: visual.into(),
        duration_ms: 9_400,
        lines: lines
            .iter()
            .map(|(speaker, text)| (speaker.map(str::to_owned), (*text).to_owned()))
            .collect(),
    };
    SceneBriefsBrief {
        idea: "Jembatan yang runtuh tiga kali di malam yang sama".into(),
        story_title: "Jembatan yang Tak Pernah Selesai".into(),
        language: "id".into(),
        avoid: vec!["politik".into()],
        scenes: vec![
            scene(
                "Jembatan kosong",
                "Jembatan beton setengah jadi di tengah kabut pagi.",
                &[(None, "Jembatan ini dibangun tiga kali.")],
            ),
            scene(
                "Pak Darmo",
                "Pak Darmo berdiri di ujung jembatan.",
                &[(Some("Pak Darmo"), "Saya tahu sebabnya.")],
            ),
        ],
        look: "Palet: latar #0b1020, utama #7c5cff, aksen #22d3ee, teks #f5f7ff. Font Inter."
            .into(),
        assets: vec![BriefAsset {
            name: "logo.svg".into(),
            kind: "logo".into(),
            description: "Logo kanal, lingkaran biru".into(),
        }],
        cameras: ["orbit", "push", "pull", "rise", "drift", "still"]
            .map(str::to_owned)
            .to_vec(),
        parts: ["particles", "shapes", "rings", "figure"]
            .map(|name| BriefPart {
                name: name.to_owned(),
                description: format!("{name} dari Scene Kit"),
            })
            .to_vec(),
        max_blocks: 6,
        max_words: 6,
    }
}

#[tokio::test]
async fn scene_briefs_are_written_in_one_call_by_sonnet_with_no_tools() {
    let fake = FakeClaude::answering(&recorded("scene_briefs_ok.json"));

    let billed = fake
        .cli(Some(TOKEN))
        .write_scene_briefs(&scene_briefs_brief())
        .await
        .unwrap();

    assert_eq!(billed.value.len(), 2, "a Brief per Scene");
    assert_eq!(billed.value[0].blocks, ["JEMBATAN INI", "RUNTUH TIGA KALI"]);
    assert_eq!(billed.value[0].camera, "push");
    assert_eq!(billed.value[0].parts, ["shapes", "particles"]);
    assert_eq!(billed.value[0].character, None);
    assert_eq!(billed.value[1].character.as_deref(), Some("Pak Darmo"));
    assert_eq!(billed.provider, Provider::ClaudeSubscription);
    assert_eq!(billed.cost, Cost::ZERO);
    assert_eq!(billed.estimate, Some(Cost::from_micros(61_200)));

    assert_eq!(fake.arg("--model").as_deref(), Some("claude-sonnet-5-5"));
    assert_eq!(fake.arg("--effort").as_deref(), Some("medium"));
    assert_eq!(fake.arg("--tools").as_deref(), Some(""));
    let schema: Value = serde_json::from_str(&fake.arg("--json-schema").unwrap()).unwrap();
    assert_eq!(
        schema.pointer("/properties/briefs/items/required"),
        Some(&serde_json::json!([
            "idea",
            "blocks",
            "camera",
            "parts",
            "character"
        ]))
    );
    assert_eq!(
        schema.pointer("/properties/briefs/items/properties/camera/enum"),
        Some(&serde_json::json!([
            "orbit", "push", "pull", "rise", "drift", "still"
        ]))
    );
    assert_eq!(
        schema.pointer("/properties/briefs/items/properties/parts/items/enum"),
        Some(&serde_json::json!([
            "particles",
            "shapes",
            "rings",
            "figure"
        ]))
    );
    // The prompt carries the Story, each Scene's length, the Look and the assets.
    let prompt = fake.read("stdin");
    for text in [
        "Jembatan yang Tak Pernah Selesai",
        "Scene 2: Pak Darmo (9.4 seconds)",
        "Saya tahu sebabnya.",
        "#7c5cff",
        "logo.svg",
        "exactly 2 Scene Briefs",
        "at most 6 words per block",
        "politik",
    ] {
        assert!(prompt.contains(text), "{text} missing from:\n{prompt}");
    }
}

#[tokio::test]
async fn scene_briefs_without_structured_output_are_retryable() {
    let fake = FakeClaude::answering(&recorded("no_structured_output.json"));

    let error = fake
        .cli(Some(TOKEN))
        .write_scene_briefs(&scene_briefs_brief())
        .await
        .unwrap_err();

    assert!(error.retryable, "{error}");
    assert!(error.message.contains("structured_output"), "{error}");
}

/// The recorded answer with `change` applied to its Briefs.
fn briefs_answer(change: impl FnOnce(&mut Value)) -> String {
    let mut answer: Value = serde_json::from_str(&recorded("scene_briefs_ok.json")).unwrap();
    change(&mut answer["structured_output"]["briefs"]);
    answer.to_string()
}

#[tokio::test]
async fn briefs_that_break_the_limits_are_retryable() {
    type Change = Box<dyn FnOnce(&mut Value)>;
    let cases: [(&str, Change); 6] = [
        (
            "a block of 7 words",
            Box::new(|briefs| {
                briefs[0]["blocks"] = serde_json::json!(["satu dua tiga empat lima enam tujuh"]);
            }),
        ),
        (
            "too few Briefs",
            Box::new(|briefs| {
                briefs.as_array_mut().unwrap().pop();
            }),
        ),
        (
            "too many Briefs",
            Box::new(|briefs| {
                let first = briefs[0].clone();
                briefs.as_array_mut().unwrap().push(first);
            }),
        ),
        (
            "a part that is not in the Scene Kit",
            Box::new(|briefs| briefs[1]["parts"] = serde_json::json!(["hologram"])),
        ),
        (
            "a camera move that is not in the Scene Kit",
            Box::new(|briefs| briefs[0]["camera"] = serde_json::json!("dolly-zoom")),
        ),
        (
            "no on-screen words",
            Box::new(|briefs| briefs[0]["blocks"] = serde_json::json!([])),
        ),
    ];
    for (what, change) in cases {
        let fake = FakeClaude::answering(&briefs_answer(change));

        let error = fake
            .cli(Some(TOKEN))
            .write_scene_briefs(&scene_briefs_brief())
            .await
            .unwrap_err();

        assert!(error.retryable, "{what}: {error}");
        assert!(error.message.contains("Scene Briefs"), "{what}: {error}");
    }
}

fn scene_code_brief() -> SceneCodeBrief {
    SceneCodeBrief {
        idea: "Tiga kristal naik dari lantai gelap dan menyatu".into(),
        blocks: vec!["JEMBATAN INI".into(), "RUNTUH TIGA KALI".into()],
        camera: "push".into(),
        parts: vec!["shapes".into(), "particles".into()],
        character: Some("Pak Darmo".into()),
        language: "id".into(),
        duration_seconds: 9.4,
        width: 1080,
        height: 1920,
        look: "Palet: latar #0b1020, utama #7c5cff. Font Inter.".into(),
        style_module: "export const look = { name: 'STYLE-MODULE-MARK' };".into(),
        kit_reference: "# Scene Kit\nKIT-REFERENCE-MARK".into(),
        assets: vec![BriefAsset {
            name: "logo.svg".into(),
            kind: "logo".into(),
            description: "Logo kanal, lingkaran biru".into(),
        }],
    }
}

#[tokio::test]
async fn scene_code_is_one_sonnet_call_with_no_tools_and_the_contract_in_the_prompt() {
    let fake = FakeClaude::answering(&recorded("scene_code_ok.json"));

    let billed = fake
        .cli(Some(TOKEN))
        .write_scene_code(&scene_code_brief())
        .await
        .unwrap();

    assert!(
        billed.value.html.contains("window.DURATION = 9.4"),
        "{}",
        billed.value.html
    );
    assert_eq!(
        billed.value.notes,
        "Kristal naik satu per satu, kamera push."
    );
    assert_eq!(billed.provider, Provider::ClaudeSubscription);
    assert_eq!(billed.cost, Cost::ZERO);
    assert_eq!(billed.estimate, Some(Cost::from_micros(61_400)));

    assert_eq!(fake.arg("--model").as_deref(), Some("claude-sonnet-5-5"));
    assert_eq!(fake.arg("--effort").as_deref(), Some("medium"));
    assert_eq!(fake.arg("--tools").as_deref(), Some(""));
    assert!(
        !fake.args().iter().any(|arg| arg == "--resume"),
        "no session is ever resumed"
    );
    let schema: Value = serde_json::from_str(&fake.arg("--json-schema").unwrap()).unwrap();
    assert_eq!(
        schema["required"],
        serde_json::json!(["html", "notes"]),
        "{schema}"
    );
    assert_eq!(schema.pointer("/properties/html/type").unwrap(), "string");

    // The scene contract (ADR-0009) and the kit reference are in the system
    // prompt: what is the same for every Scene.
    let system = fake.arg("--system-prompt").unwrap();
    for text in [
        "./vendor/",
        "window.DURATION",
        "window.seek",
        "requestAnimationFrame",
        "Math.random",
        "bottom 28%",
        "0.7 s",
        "0.5 s",
        "60k triangles",
        "KIT-REFERENCE-MARK",
    ] {
        assert!(system.contains(text), "{text} missing from:\n{system}");
    }
    // The Brief, the length, the Format, the style module and the assets are
    // in the request.
    let prompt = fake.read("stdin");
    for text in [
        "Tiga kristal naik dari lantai gelap dan menyatu",
        "JEMBATAN INI",
        "RUNTUH TIGA KALI",
        "push",
        "shapes",
        "Pak Darmo",
        "9.4 seconds",
        "1080x1920",
        "STYLE-MODULE-MARK",
        "logo.svg",
        "Logo kanal",
        "Bahasa Indonesia",
    ] {
        assert!(prompt.contains(text), "{text} missing from:\n{prompt}");
    }
}

#[tokio::test]
async fn scene_code_without_structured_output_is_retryable() {
    let fake = FakeClaude::answering(&recorded("no_structured_output.json"));

    let error = fake
        .cli(Some(TOKEN))
        .write_scene_code(&scene_code_brief())
        .await
        .unwrap_err();

    assert!(error.retryable, "{error}");
    assert!(error.message.contains("structured_output"), "{error}");
}

#[tokio::test]
async fn an_empty_scene_code_answer_is_retryable() {
    let mut answer: Value = serde_json::from_str(&recorded("scene_code_ok.json")).unwrap();
    answer["structured_output"]["html"] = Value::String("  ".into());
    let fake = FakeClaude::answering(&answer.to_string());

    let error = fake
        .cli(Some(TOKEN))
        .write_scene_code(&scene_code_brief())
        .await
        .unwrap_err();

    assert!(error.retryable, "{error}");
}

#[tokio::test]
async fn a_fix_is_a_stateless_call_that_carries_the_html_and_the_verdict() {
    let fake = FakeClaude::answering(&recorded("scene_code_ok.json"));
    let fix = SceneCodeFix {
        brief: scene_code_brief(),
        html: "<html>CURRENT-HTML-MARK</html>".into(),
        feedback: SceneFeedback::Defects(vec![
            "Quality Check: teks terpotong di sisi kanan".into(),
            "Galat halaman: ReferenceError: foo is not defined".into(),
        ]),
    };

    let billed = fake.cli(Some(TOKEN)).fix_scene_code(&fix).await.unwrap();

    assert!(billed.value.html.contains("window.seek"));
    assert_eq!(fake.arg("--model").as_deref(), Some("claude-sonnet-5-5"));
    assert_eq!(fake.arg("--tools").as_deref(), Some(""));
    assert!(!fake.args().iter().any(|arg| arg == "--resume"));
    assert!(
        fake.args()
            .iter()
            .any(|arg| arg == "--no-session-persistence")
    );
    let system = fake.arg("--system-prompt").unwrap();
    assert!(system.contains("KIT-REFERENCE-MARK"), "{system}");
    let prompt = fake.read("stdin");
    for text in [
        "<html>CURRENT-HTML-MARK</html>",
        "teks terpotong di sisi kanan",
        "ReferenceError: foo is not defined",
        "Tiga kristal naik dari lantai gelap dan menyatu",
        "9.4 seconds",
    ] {
        assert!(prompt.contains(text), "{text} missing from:\n{prompt}");
    }
}

#[tokio::test]
async fn a_revision_carries_the_operators_instruction() {
    let fake = FakeClaude::answering(&recorded("scene_code_ok.json"));
    let fix = SceneCodeFix {
        brief: scene_code_brief(),
        html: "<html>CURRENT-HTML-MARK</html>".into(),
        feedback: SceneFeedback::Instruction("kamera lebih pelan".into()),
    };

    fake.cli(Some(TOKEN)).fix_scene_code(&fix).await.unwrap();

    let prompt = fake.read("stdin");
    assert!(prompt.contains("kamera lebih pelan"), "{prompt}");
    assert!(prompt.contains("CURRENT-HTML-MARK"), "{prompt}");
}
