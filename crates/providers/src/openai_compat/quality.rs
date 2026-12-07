//! The Quality Check on LLM Custom (spec #64, US 14–15): the same prompt and
//! verdict schema as Claude's (`quality::prompts`), sent to the active LLM
//! Custom account's `POST {base}/chat/completions` with the still, or a
//! Motion Clip's frames, as `image_url` parts and the schema in
//! `response_format`.
//!
//! Errors and billing work as in the Writer: $0 under
//! [`Provider::CustomLlm`](crate::Provider::CustomLlm) with the tokens, an
//! answer that is not a verdict is retryable, a model that refuses images
//! (a 400) is fatal. [`Client::check_vision`] tests an endpoint with one
//! small built-in image before Quality Check moves to it.

use std::sync::Arc;
use std::time::Duration;

use super::{CallError, ChatMessage, ChatRequest, Client, Endpoint, JsonSchema, Part};
use crate::language_models::LanguageTask;
use crate::quality::{QualityChecker, QualityRequest, QualitySubject, Verdict, prompts};
use crate::{Billed, BoxFuture, KeyStore, Media, ProviderError};

/// How long one Quality Check may take: self-hosted models can be slow.
pub const QUALITY_TIMEOUT: Duration = Duration::from_secs(600);

/// The image test's picture: a red square on white, 64×64 px.
const TEST_IMAGE: &[u8] = include_bytes!("vision_test.jpg");

/// What testing an endpoint with an image found (US 15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VisionCheck {
    /// It read the image and answered with a verdict.
    Valid,
    /// It refused the image, failed, or answered something that is not a
    /// verdict; `reason` is the server's own message where it gave one.
    Failed { reason: String },
}

/// The real Quality Check on the active LLM Custom account.
#[derive(Clone)]
pub struct OpenAiCompatQuality {
    client: Client,
    keys: Arc<dyn KeyStore>,
}

impl std::fmt::Debug for OpenAiCompatQuality {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiCompatQuality")
            .field("client", &self.client)
            .finish_non_exhaustive()
    }
}

impl OpenAiCompatQuality {
    /// A Quality Check on the active LLM Custom account in `keys`, read at
    /// each call.
    pub fn new(keys: Arc<dyn KeyStore>) -> Self {
        Self {
            client: Client::new(QUALITY_TIMEOUT),
            keys,
        }
    }

    /// Gives up on a call after `timeout` instead of [`QUALITY_TIMEOUT`].
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.client = Client::new(timeout);
        self
    }

    async fn judge(&self, request: &QualityRequest) -> Result<Billed<Verdict>, ProviderError> {
        if request.frames.is_empty() {
            return Err(ProviderError::fatal("nothing to Quality Check: no image"));
        }
        super::ask(
            &self.client,
            self.keys.as_ref(),
            LanguageTask::Quality,
            &chat_request(request),
            |json| prompts::parse(json).ok(),
        )
        .await
    }
}

impl QualityChecker for OpenAiCompatQuality {
    fn check<'a>(
        &'a self,
        request: &'a QualityRequest,
    ) -> BoxFuture<'a, Result<Billed<Verdict>, ProviderError>> {
        Box::pin(self.judge(request))
    }
}

/// The chat for `request`: the shared system prompt, then the frames as
/// image parts followed by the shared text, as Claude gets them.
fn chat_request(request: &QualityRequest) -> ChatRequest {
    let mut parts: Vec<Part> = request.frames.iter().map(Part::image).collect();
    parts.push(Part::text(prompts::prompt(request)));
    ChatRequest {
        messages: vec![
            ChatMessage::system(prompts::SYSTEM),
            ChatMessage::user_parts(parts),
        ],
        response_format: Some(JsonSchema::new(prompts::NAME, prompts::schema())),
        max_tokens: None,
        temperature: None,
    }
}

/// The image test's request: the built-in picture as a still.
fn test_request() -> QualityRequest {
    QualityRequest {
        subject: QualitySubject::Still,
        visual_description: "A red square in the middle of a white background.".into(),
        style: String::new(),
        frames: vec![Media {
            bytes: TEST_IMAGE.to_vec(),
            extension: "jpg",
        }],
    }
}

impl Client {
    /// Tests whether `endpoint`'s model reads images: one Quality Check of
    /// a small built-in image, which must come back as a verdict (passed
    /// or not).
    pub async fn check_vision(&self, endpoint: &Endpoint) -> VisionCheck {
        match self.chat(endpoint, &chat_request(&test_request())).await {
            Ok(reply) => match reply.json() {
                Ok(answer) if prompts::parse(&answer).is_ok() => VisionCheck::Valid,
                Ok(answer) => VisionCheck::Failed {
                    reason: format!("the answer {answer} is not a verdict"),
                },
                Err(reason) => VisionCheck::Failed { reason },
            },
            Err(
                CallError::Rejected { reason }
                | CallError::Unreachable { reason }
                | CallError::Refused { reason, .. }
                | CallError::InvalidResponse { reason },
            ) => VisionCheck::Failed { reason },
        }
    }
}
