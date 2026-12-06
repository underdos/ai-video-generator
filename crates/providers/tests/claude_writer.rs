//! Seam 2: Claude as the writer (spec #1, US 42–50) against a local mock
//! HTTP server serving recorded Messages API responses: request mapping,
//! response parsing, cost reporting, and error classification.

use std::sync::Arc;

use providers::claude::ClaudeWriter;
use providers::keys::ProviderEndpoints;
use providers::writer::{
    BeatBrief, CharacterBrief, FactualClaim, FitBrief, LineDraft, PublishKitBrief, SceneDraft,
    SoundEffectDraft, StoryBrief, StoryCheckBrief, StoryDraft, StoryRevision, Writer,
};
use providers::{BoxFuture, Cost, KeyStore, Provider, ProviderError};
use wiremock::matchers::{body_partial_json, body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "sk-ant-api03-Qx7rT2vW9yZ1bC3dF5gH7jK9mN1pR3sT5vX7zA9cE1gI3kM5oQ7sU9wY1";

/// The Operator's saved Anthropic key, or none.
struct Keys(Option<&'static str>);

impl KeyStore for Keys {
    fn api_key(&self, provider: Provider) -> BoxFuture<'_, Result<Option<String>, ProviderError>> {
        let key = (provider == Provider::Anthropic)
            .then_some(self.0)
            .flatten()
            .map(str::to_owned);
        Box::pin(std::future::ready(Ok(key)))
    }
}

fn writer(server: &MockServer) -> ClaudeWriter {
    ClaudeWriter::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(Some(KEY))),
    )
}

fn recorded(status: u16, body: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(body.to_owned(), "application/json")
}

fn brief() -> StoryBrief {
    let beat = |name: &str, optional| BeatBrief {
        name: name.into(),
        description: format!("{name} beat"),
        optional,
    };
    StoryBrief {
        idea: "Penunggu Jembatan Ancol: sopir ojol yang selalu dapat order jam 9 malam.".into(),
        content_direction: "Kisah horor dan urban legend Indonesia.".into(),
        language: "id".into(),
        duration_seconds: 60,
        word_budget: 150,
        beats: vec![
            beat("Hook", false),
            beat("Build", false),
            beat("Payoff", false),
            beat("CTA", true),
        ],
        avoid: vec!["politik".into()],
        characters: Vec::new(),
        sound_effects: false,
        revision: None,
    }
}

/// The Story in `recorded/anthropic/story_dialogue_ok.json`.
fn recorded_dialogue() -> StoryDraft {
    let line = |speaker: Option<&str>, text: &str| LineDraft {
        character: speaker.map(str::to_owned),
        text: text.into(),
        delivery: None,
    };
    let scene = |beat: &str, title: &str, visual: &str, lines: Vec<LineDraft>| SceneDraft {
        beat: Some(beat.into()),
        title: title.into(),
        visual_description: visual.into(),
        lines,
        sound_effects: Vec::new(),
    };
    StoryDraft {
        title: "Bus hantu jurusan Bekasi".into(),
        mood: "mencekam".into(),
        scenes: vec![
            scene(
                "Hook",
                "Bus terakhir",
                "Interior bus malam kosong, lampu neon merah berkedip, Pak Darto menyetir.",
                vec![
                    line(
                        Some("Mbah Sarmi"),
                        "Kowe percoyo ora? Bus empat puluh enam itu tidak pernah kosong.",
                    ),
                    line(None, "Pak Darto menyetir rute terakhir, jam sebelas malam."),
                ],
            ),
            scene(
                "Build",
                "Penumpang naik",
                "Pintu bus terbuka di halte gelap. Perempuan berkerudung putih naik tanpa suara.",
                vec![
                    line(Some("Penumpang"), "Bekasi, Pak. Turun di ujung."),
                    line(Some("Pak Darto"), "Sudah malam, Neng. Sendirian saja?"),
                ],
            ),
            scene(
                "Payoff",
                "Kaca spion",
                "Spion tengah: kursi penumpang kosong, uang kertas tertinggal di kursi.",
                // "Narrator" is the Narrator, not a Character of that name.
                vec![line(None, "Ia melirik spion. Kursi itu kosong.")],
            ),
        ],
    }
}

#[tokio::test]
async fn a_story_casts_the_niches_recurring_characters_and_attributes_each_line_to_its_speaker() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        // The Recurring Characters reach the writer, and each Line of the
        // answer names its speaker.
        .and(body_string_contains("Mbah Sarmi"))
        .and(body_string_contains("kebaya cokelat pudar"))
        .and(body_string_contains(
            r#""required":["speaker","text","delivery"]"#,
        ))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/story_dialogue_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let brief = StoryBrief {
        characters: vec![CharacterBrief {
            name: "Mbah Sarmi".into(),
            look: "Nenek Jawa 70-an, kebaya cokelat pudar.".into(),
            role: "Membuka setiap cerita dengan bisikan.".into(),
        }],
        ..brief()
    };

    let billed = writer(&server).write_story(&brief).await.unwrap();

    assert_eq!(billed.value, recorded_dialogue());
}

#[tokio::test]
async fn a_duration_fit_sends_each_lines_speaker() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(body_string_contains(r#"\"speaker\":\"Penumpang\""#))
        .and(body_string_contains(r#"\"speaker\":\"\""#))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/story_dialogue_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let brief = FitBrief {
        story: recorded_dialogue(),
        language: "id".into(),
        duration_seconds: 15,
        voiced_ms: 19_000,
        word_target: 30,
    };

    let billed = writer(&server).fit_story(&brief).await.unwrap();

    assert_eq!(billed.value, recorded_dialogue());
}

/// The delivery notes of the Lines in `recorded/anthropic/story_delivery_ok.json`.
fn recorded_delivery_notes() -> Vec<Option<String>> {
    vec![
        Some("Pelan dan datar, jeda sebentar sebelum “tiga belas”.".into()),
        Some("Berbisik, tekan kata “jangan”.".into()),
        // Notes run at most 120 characters: a longer one is cut at a word.
        Some(
            "Mulai dengan suara tenang seperti sedang bercerita di pos ronda, lalu perlahan \
             merendah, makin lambat dan makin berat…"
                .into(),
        ),
        // An empty note is no note.
        None,
    ]
}

fn delivery_notes(story: &StoryDraft) -> Vec<Option<String>> {
    story
        .scenes
        .iter()
        .flat_map(|scene| &scene.lines)
        .map(|line| line.delivery.clone())
        .collect()
}

#[tokio::test]
async fn every_line_of_a_story_comes_with_a_short_delivery_note_in_the_niche_language() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(body_string_contains(
            r#""required":["speaker","text","delivery"]"#,
        ))
        .and(body_string_contains("delivery note"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/story_delivery_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let story = writer(&server).write_story(&brief()).await.unwrap().value;

    assert_eq!(delivery_notes(&story), recorded_delivery_notes());
    assert_eq!(
        story.scenes[0].lines[1].text,
        "Lift itu jangan dinaiki lewat tengah malam."
    );
}

#[tokio::test]
async fn a_revision_and_a_duration_fit_send_each_lines_delivery_note() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(body_string_contains(
            r#"\"delivery\":\"Berbisik, tekan kata"#,
        ))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/story_delivery_ok.json"),
        ))
        .expect(2)
        .mount(&server)
        .await;
    // The first Story, which has no notes to send yet.
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/story_delivery_ok.json"),
        ))
        .with_priority(10)
        .expect(1)
        .mount(&server)
        .await;
    let writer = writer(&server);
    let story = writer.write_story(&brief()).await.unwrap().value;
    let revision = StoryBrief {
        revision: Some(StoryRevision {
            previous: story.clone(),
            feedback: "Lebih seram".into(),
        }),
        ..brief()
    };
    writer.write_story(&revision).await.unwrap();
    let fit = FitBrief {
        story,
        language: "id".into(),
        duration_seconds: 15,
        voiced_ms: 19_000,
        word_target: 30,
    };

    let fitted = writer.fit_story(&fit).await.unwrap().value;

    assert_eq!(delivery_notes(&fitted), recorded_delivery_notes());
}

/// The Story in `recorded/anthropic/story_ok.json`.
fn recorded_story() -> StoryDraft {
    let scene = |beat: &str, title: &str, visual: &str, lines: &[&str]| SceneDraft {
        beat: Some(beat.into()),
        title: title.into(),
        visual_description: visual.into(),
        lines: lines
            .iter()
            .map(|text| LineDraft {
                character: None,
                text: (*text).into(),
                delivery: None,
            })
            .collect(),
        sound_effects: Vec::new(),
    };
    StoryDraft {
        title: "Penunggu Jembatan Ancol".into(),
        mood: "misterius".into(),
        scenes: vec![
            scene(
                "Hook",
                "Jembatan kosong",
                "Wide shot jembatan tua berkabut, lampu jalan merah berkedip, tidak ada kendaraan.",
                &[
                    "Malam itu, jembatan Ancol sepi. Terlalu sepi untuk jam sembilan.",
                    "Lalu notifikasi itu masuk: order baru, jarak dua ratus meter.",
                ],
            ),
            scene(
                "Build",
                "Penumpang yang sama",
                "Close-up layar HP ojol, foto profil penumpang buram. Tangan Raka gemetar.",
                &["Penumpangnya perempuan berkerudung putih. Sama seperti kemarin."],
            ),
            scene(
                "Payoff",
                "Tujuan",
                "Aplikasi menunjukkan tujuan: pemakaman di ujung jembatan.",
                &["Tujuannya selalu sama: pemakaman di ujung jembatan."],
            ),
            scene(
                "CTA",
                "Part dua",
                "Layar gelap, teks merah pelan muncul.",
                &["Mau tahu siapa dia? Follow untuk part dua."],
            ),
        ],
    }
}

#[tokio::test]
async fn a_story_is_written_by_the_strongest_model_as_scenes_of_beats_visuals_and_narrator_lines() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(header("x-api-key", KEY))
        .and(header("anthropic-version", "2026-10-21"))
        .and(body_partial_json(serde_json::json!({
            "model": "claude-opus-5-5",
            "output_config": { "format": { "type": "json_schema" } },
        })))
        // The Idea and the Story Template's beats reach the writer.
        .and(body_string_contains("Penunggu Jembatan Ancol"))
        .and(body_string_contains(r#"["Hook","Build","Payoff","CTA"]"#))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/story_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let billed = writer(&server).write_story(&brief()).await.unwrap();

    assert_eq!(billed.value, recorded_story());
    assert_eq!(billed.provider, Provider::Anthropic);
    // 1,210 input tokens at $4/M and 2,480 output tokens at $20/M.
    assert_eq!(billed.cost, Cost::from_micros(4_840 + 49_600));
}

#[tokio::test]
async fn a_revision_sends_the_current_story_and_the_operators_feedback() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(body_string_contains("hook-nya kurang nendang"))
        .and(body_string_contains("Sama seperti kemarin."))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/story_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let brief = StoryBrief {
        revision: Some(StoryRevision {
            previous: recorded_story(),
            feedback: "hook-nya kurang nendang".into(),
        }),
        ..brief()
    };

    let billed = writer(&server).write_story(&brief).await.unwrap();

    assert_eq!(billed.value.scenes.len(), 4);
}

#[tokio::test]
async fn a_duration_fit_sends_the_voiced_story_and_its_word_target_and_keeps_its_beats() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(body_partial_json(serde_json::json!({
            "model": "claude-opus-5-5",
            "output_config": { "format": { "type": "json_schema" } },
        })))
        // The current Story, how long it ran, and the word count to aim for.
        .and(body_string_contains("Sama seperti kemarin."))
        .and(body_string_contains("runs 72.4 seconds"))
        .and(body_string_contains("about 40 spoken words"))
        .and(body_string_contains(r#"["Hook","Build","Payoff","CTA"]"#))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/fit_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let brief = FitBrief {
        story: recorded_story(),
        language: "id".into(),
        duration_seconds: 60,
        voiced_ms: 72_400,
        word_target: 40,
    };

    let billed = writer(&server).fit_story(&brief).await.unwrap();

    let mut expected = recorded_story();
    expected.scenes[0].lines[1].text = "Lalu notifikasi masuk: order baru.".into();
    assert_eq!(billed.value, expected);
    // 1,450 input tokens at $4/M and 620 output tokens at $20/M.
    assert_eq!(billed.cost, Cost::from_micros(5_800 + 12_400));
}

#[tokio::test]
async fn with_sound_effects_on_the_writer_marks_their_moments_in_the_scenes() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        // Each Scene of the answer lists its Sound Effects.
        .and(body_string_contains(
            r#""required":["description","line","word","seconds"]"#,
        ))
        .and(body_string_contains("short non-speech sound"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/story_sound_effects_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let brief = StoryBrief {
        sound_effects: true,
        ..brief()
    };

    let story = writer(&server).write_story(&brief).await.unwrap().value;

    let effect = |description: &str, line, word: Option<&str>, duration_ms| SoundEffectDraft {
        description: description.into(),
        line,
        word: word.map(str::to_owned),
        duration_ms,
    };
    assert_eq!(
        story.scenes[0].sound_effects,
        vec![
            effect(
                "Langkah kaki pelan di lorong keramik",
                0,
                Some("langkah"),
                2_500
            ),
            effect("Pintu besi berderit", 1, None, 1_500),
        ]
    );
    // One without a description is dropped; lengths stay within 10 s.
    assert_eq!(
        story.scenes[1].sound_effects,
        vec![effect("Angin malam berdesir", 0, Some("kosong"), 10_000)]
    );
}

#[tokio::test]
async fn with_sound_effects_off_the_writer_is_told_to_mark_none() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(body_string_contains("Sound Effects are off"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/story_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;

    let story = writer(&server).write_story(&brief()).await.unwrap().value;

    assert!(
        story
            .scenes
            .iter()
            .all(|scene| scene.sound_effects.is_empty())
    );
}

#[tokio::test]
async fn a_duration_fit_sends_the_sound_effects_to_keep() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(body_string_contains("Pintu besi berderit"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/story_sound_effects_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let mut story = recorded_story();
    story.scenes[0].sound_effects = vec![SoundEffectDraft {
        description: "Pintu besi berderit".into(),
        line: 1,
        word: None,
        duration_ms: 1_500,
    }];
    let brief = FitBrief {
        story,
        language: "id".into(),
        duration_seconds: 60,
        voiced_ms: 72_400,
        word_target: 40,
    };

    writer(&server).fit_story(&brief).await.unwrap();
}

#[tokio::test]
async fn an_answer_from_a_fallback_model_is_priced_as_that_model() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/story_fallback.json"),
        ))
        .mount(&server)
        .await;

    let billed = writer(&server).write_story(&brief()).await.unwrap();

    // Claude Opus 4.8: 1,000 input tokens at $5/M, 2,000 output at $25/M.
    assert_eq!(billed.cost, Cost::from_micros(5_000 + 50_000));
}

#[tokio::test]
async fn the_story_check_lists_content_rule_violations_and_factual_claims() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(body_partial_json(
            serde_json::json!({ "model": "claude-sonnet-5-5" }),
        ))
        .and(body_string_contains("politik"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/check_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let brief = StoryCheckBrief {
        language: "id".into(),
        story: recorded_story(),
        avoid: vec!["politik".into()],
        evidence: Vec::new(),
    };

    let billed = writer(&server).check_story(&brief).await.unwrap();

    assert_eq!(
        billed.value.rule_violations,
        vec!["Scene 3 menyebut merek aplikasi ojol yang nyata.".to_owned()]
    );
    assert_eq!(
        billed.value.factual_claims,
        vec![FactualClaim {
            claim: "Jembatan Ancol dibangun tahun 1970.".into(),
            supported: false,
        }]
    );
    // 900 input tokens at $2/M and 300 output tokens at $10/M.
    assert_eq!(billed.cost, Cost::from_micros(1_800 + 3_000));
}

#[tokio::test]
async fn the_publish_kit_is_written_by_a_cheaper_model_in_the_niche_language() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(body_partial_json(serde_json::json!({
            "model": "claude-sonnet-5-5",
            "output_config": { "format": { "type": "json_schema" } },
        })))
        .and(body_string_contains("Bahasa Indonesia"))
        .and(body_string_contains("Malam itu, jembatan Ancol sepi."))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/publish_kit_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let brief = PublishKitBrief {
        idea: "Penunggu Jembatan Ancol".into(),
        story_title: "Penunggu Jembatan Ancol".into(),
        language: "id".into(),
        transcript: "Malam itu, jembatan Ancol sepi.".into(),
    };

    let billed = writer(&server).write_publish_kit(&brief).await.unwrap();

    assert_eq!(billed.value.title, "Penumpang Misterius Jembatan Ancol");
    assert_eq!(
        billed.value.description,
        "Sopir ojol dapat order yang sama setiap malam. Siapa penumpangnya?"
    );
    // Hashtags come without the hash sign or spaces.
    assert_eq!(billed.value.hashtags, vec!["horor", "urbanlegend", "ojol"]);
    // 400 input tokens at $2/M and 120 output tokens at $10/M.
    assert_eq!(billed.provider, Provider::Anthropic);
    assert_eq!(billed.cost, Cost::from_micros(800 + 1_200));
}

#[tokio::test]
async fn an_english_niche_gets_its_publish_kit_in_english() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .and(body_string_contains("in English"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/publish_kit_ok.json"),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let brief = PublishKitBrief {
        idea: "The Ancol Bridge ghost".into(),
        story_title: "The Ancol Bridge ghost".into(),
        language: "en".into(),
        transcript: "That night, the bridge was empty.".into(),
    };

    writer(&server).write_publish_kit(&brief).await.unwrap();
}

async fn failure(status: u16, body: &str) -> ProviderError {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(recorded(status, body))
        .mount(&server)
        .await;
    writer(&server)
        .write_story(&brief())
        .await
        .expect_err("the call fails")
}

#[tokio::test]
async fn overload_rate_limits_and_outages_are_retryable() {
    let overloaded = failure(529, include_str!("recorded/anthropic/overloaded.json")).await;
    assert!(overloaded.retryable, "{overloaded:?}");
    let limited = failure(429, include_str!("recorded/anthropic/rate_limited.json")).await;
    assert!(limited.retryable, "{limited:?}");
    let outage = failure(503, "upstream connect error").await;
    assert!(outage.retryable, "{outage:?}");
}

#[tokio::test]
async fn a_rejected_key_or_request_is_fatal_and_says_why_without_the_key() {
    let unauthorized = failure(401, include_str!("recorded/anthropic/unauthorized.json")).await;
    assert!(!unauthorized.retryable);
    assert!(
        unauthorized.message.contains("invalid x-api-key"),
        "{unauthorized:?}"
    );
    assert!(!unauthorized.message.contains(KEY));
    let invalid = failure(400, include_str!("recorded/anthropic/invalid_request.json")).await;
    assert!(!invalid.retryable);
    assert!(invalid.message.contains("max_tokens"), "{invalid:?}");
    assert_eq!(invalid.out_of_credit, None, "{invalid:?}");
    assert_eq!(unauthorized.out_of_credit, None, "{unauthorized:?}");
}

#[tokio::test]
async fn a_credit_balance_too_low_is_out_of_credit() {
    let error = failure(
        400,
        include_str!("recorded/anthropic/credit_balance_too_low.json"),
    )
    .await;
    assert_eq!(error.out_of_credit, Some(Provider::Anthropic), "{error:?}");
    assert!(!error.retryable, "{error:?}");
    assert!(
        error.message.contains("credit balance is too low"),
        "{error:?}"
    );

    let overloaded = failure(529, include_str!("recorded/anthropic/overloaded.json")).await;
    assert_eq!(overloaded.out_of_credit, None, "{overloaded:?}");
}

#[tokio::test]
async fn a_refusal_is_fatal_and_carries_the_explanation() {
    let refused = failure(200, include_str!("recorded/anthropic/refusal.json")).await;
    assert!(!refused.retryable);
    assert!(
        refused.message.contains("may violate the usage policy"),
        "{refused:?}"
    );
}

#[tokio::test]
async fn an_answer_that_is_not_a_story_is_retryable() {
    let body = serde_json::json!({
        "model": "claude-opus-5-5",
        "content": [{ "type": "text", "text": "Maaf, saya tidak bisa." }],
        "stop_reason": "end_turn",
        "usage": { "input_tokens": 10, "output_tokens": 5 },
    });
    let error = failure(200, &body.to_string()).await;
    assert!(error.retryable, "{error:?}");
}

#[tokio::test]
async fn without_a_saved_key_the_writer_refuses_without_calling_claude() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(recorded(
            200,
            include_str!("recorded/anthropic/story_ok.json"),
        ))
        .expect(0)
        .mount(&server)
        .await;
    let writer = ClaudeWriter::new(
        &ProviderEndpoints::all_at(&server.uri()),
        Arc::new(Keys(None)),
    );

    let error = writer.write_story(&brief()).await.unwrap_err();

    assert!(!error.retryable);
}

#[tokio::test]
async fn an_unreachable_api_is_retryable() {
    // Nothing listens on port 9.
    let writer = ClaudeWriter::new(
        &ProviderEndpoints::all_at("http://127.0.0.1:9"),
        Arc::new(Keys(Some(KEY))),
    );

    let error = writer.write_story(&brief()).await.unwrap_err();

    assert!(error.retryable, "{error:?}");
}
