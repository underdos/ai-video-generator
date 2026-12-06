//! Claude vision as the Quality Check: the visual (a still, or frames of a
//! Motion Clip) goes as image blocks with the Scene's visual description,
//! and Claude answers a verdict as JSON matching a schema (structured
//! outputs). Cost is the tokens, priced like the writer's models.

use std::sync::Arc;

use base64::Engine as _;
use serde_json::{Value, json};

use super::{ModelPrice, TIMEOUT, check_stop_reason, post_messages, token_cost};
use crate::keys::ProviderEndpoints;
use crate::quality::{QualityChecker, QualityRequest, QualitySubject, Verdict};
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
        content.push(json!({ "type": "text", "text": prompt(request) }));
        let body = json!({
            "model": self.price.model,
            "max_tokens": MAX_TOKENS,
            "system": SYSTEM,
            "messages": [{ "role": "user", "content": content }],
            "output_config": {
                "effort": "low",
                "format": { "type": "json_schema", "schema": schema() },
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
        Ok(Billed {
            value: parse(&value)?,
            provider: Provider::Anthropic,
            cost,
            estimate: None,
        })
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

pub(super) const SYSTEM: &str = "You are the Quality Check of a faceless short-video studio. You judge one \
generated Scene visual: does it show what its visual description asks for, and is it free of \
visible defects? Defects are things a viewer would notice: malformed hands or fingers, extra or \
missing limbs, distorted or melted faces, garbled, mirrored, or nonsense text, broken anatomy, \
obvious artifacts, or (for a video) subjects morphing or flickering between frames. Style choices \
and small imperfections are not defects. Pass the visual unless it clearly fails. Write the \
summary and each defect in Bahasa Indonesia, short (a few words each), for the Operator.";

fn image_block(media: &Media) -> Value {
    let media_type = match media.extension {
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/png",
    };
    json!({
        "type": "image",
        "source": {
            "type": "base64",
            "media_type": media_type,
            "data": base64::engine::general_purpose::STANDARD.encode(&media.bytes),
        },
    })
}

pub(super) fn prompt(request: &QualityRequest) -> String {
    let subject = match request.subject {
        QualitySubject::Still => {
            "The image above is the Scene's still; it is shown with a slow camera move.".to_owned()
        }
        QualitySubject::MotionClip => format!(
            "The {} images above are frames of the Scene's Motion Clip, in playing order.",
            request.frames.len()
        ),
    };
    let style = request.style.trim();
    let style = if style.is_empty() {
        String::new()
    } else {
        format!("\nVisual style: {style}")
    };
    format!(
        "{subject}\n\nVisual description: {}{style}\n\nJudge it. `passed` is false when it \
         does not match the description or has a visible defect; list each in `defects`.",
        request.visual_description.trim()
    )
}

pub(super) fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "passed": { "type": "boolean" },
            "summary": { "type": "string" },
            "defects": { "type": "array", "items": { "type": "string" } },
        },
        "required": ["passed", "summary", "defects"],
        "additionalProperties": false,
    })
}

pub(super) fn parse(value: &Value) -> Result<Verdict, ProviderError> {
    let passed = value
        .get("passed")
        .and_then(Value::as_bool)
        .ok_or_else(|| ProviderError::retryable("Claude's verdict has no `passed`"))?;
    let summary = value
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned();
    let defects: Vec<String> = value
        .get("defects")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|defect| !defect.is_empty())
        .map(str::to_owned)
        .collect();
    // A failed verdict always says why.
    let defects = if !passed && defects.is_empty() {
        vec![if summary.is_empty() {
            "tidak cocok dengan deskripsi".to_owned()
        } else {
            summary.clone()
        }]
    } else {
        defects
    };
    Ok(Verdict {
        passed,
        summary,
        defects,
    })
}
