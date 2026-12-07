//! Claude vision as the Quality Check: the visual (a still, or frames of a
//! Motion Clip) goes as image blocks with the Scene's visual description,
//! and Claude answers a verdict as JSON matching a schema (structured
//! outputs). Cost is the tokens, priced like the writer's models.

use std::sync::Arc;

use base64::Engine as _;
use serde_json::{Value, json};

use super::{ModelPrice, TIMEOUT, check_stop_reason, post_messages, token_cost};
use crate::keys::ProviderEndpoints;
use crate::quality::prompts;
use crate::quality::{QualityChecker, QualityRequest, Verdict};
use crate::{Billed, BoxFuture, KeyStore, Media, Provider, ProviderError};

/// Room for a short verdict with a little thinking.
const MAX_TOKENS: u32 = 4_000;

/// The real Quality Check, on Claude vision.
#[derive(Clone)]
pub struct ClaudeQualityCheck {
    client: reqwest::Client,
    base_url: String,
    keys: Arc<dyn KeyStore>,
    price: ModelPrice,
}

impl std::fmt::Debug for ClaudeQualityCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaudeQualityCheck")
            .field("base_url", &self.base_url)
            .field("price", &self.price)
            .finish_non_exhaustive()
    }
}

impl ClaudeQualityCheck {
    /// The Quality Check on the Anthropic API at `endpoints.anthropic` with
    /// the Operator's key from `keys`, on Claude Sonnet 5.5.
    pub fn new(endpoints: &ProviderEndpoints, keys: Arc<dyn KeyStore>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .build()
            .unwrap_or_default();
        Self {
            client,
            base_url: endpoints.anthropic.trim_end_matches('/').to_owned(),
            keys,
            price: ModelPrice::sonnet(),
        }
    }

    /// Checks with the model `price` names instead.
    pub fn with_model(mut self, price: ModelPrice) -> Self {
        self.price = price;
        self
    }

    async fn judge(&self, request: &QualityRequest) -> Result<Billed<Verdict>, ProviderError> {
        if request.frames.is_empty() {
            return Err(ProviderError::fatal("nothing to Quality Check: no image"));
        }
        let mut content: Vec<Value> = request.frames.iter().map(image_block).collect();
        content.push(json!({ "type": "text", "text": prompts::prompt(request) }));
        let body = json!({
            "model": self.price.model,
            "max_tokens": MAX_TOKENS,
            "system": prompts::SYSTEM,
            "messages": [{ "role": "user", "content": content }],
            "output_config": {
                "effort": "low",
                "format": { "type": "json_schema", "schema": prompts::schema() },
            },
            "fallbacks": "default",
        });
        let answer = post_messages(&self.client, &self.base_url, self.keys.as_ref(), &body).await?;
        let cost = token_cost(&answer, &self.price);
        check_stop_reason(&answer)?;
        let text = answer
            .get("content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|block| block.get("type").and_then(Value::as_str) == Some("text"))
            .and_then(|block| block.get("text"))
            .and_then(Value::as_str)
            .ok_or_else(|| ProviderError::retryable("Claude's answer has no text"))?;
        let value: Value = serde_json::from_str(text)
            .map_err(|_| ProviderError::retryable("Claude's answer is not valid JSON"))?;
        Ok(Billed::new(parse(&value)?, Provider::Anthropic, cost))
    }
}

impl QualityChecker for ClaudeQualityCheck {
    fn check<'a>(
        &'a self,
        request: &'a QualityRequest,
    ) -> BoxFuture<'a, Result<Billed<Verdict>, ProviderError>> {
        Box::pin(self.judge(request))
    }
}

fn image_block(media: &Media) -> Value {
    json!({
        "type": "image",
        "source": {
            "type": "base64",
            "media_type": prompts::media_type(media),
            "data": base64::engine::general_purpose::STANDARD.encode(&media.bytes),
        },
    })
}

/// The verdict in Claude's answer.
pub(super) fn parse(value: &Value) -> Result<Verdict, ProviderError> {
    prompts::parse(value).map_err(|_| ProviderError::retryable("Claude's verdict has no `passed`"))
}
