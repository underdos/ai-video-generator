//! The Writer on LLM Custom (spec #64, US 18–20): the same prompts and JSON
//! schemas as Claude's writer (`writer::prompts`), sent to the active LLM
//! Custom account's `POST {base}/chat/completions` with the schema in
//! `response_format`.
//!
//! Every call is billed at $0 under [`Provider::CustomLlm`], with the
//! tokens the server reports. An answer that is not JSON, or not the JSON
//! the schema asks for, is retryable, so a small model that rambles gets
//! the step's normal attempts; so are a server that is down or too slow.

use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use super::{CallError, ChatMessage, ChatRequest, Client, CustomLlmAccount, JsonSchema};
use crate::research::{IdeaBrief, IdeaDraft};
use crate::writer::prompts::{self, Ask, parse_check, parse_publish_kit, parse_story};
use crate::writer::{
    FitBrief, PublishKitBrief, PublishKitDraft, StoryBrief, StoryCheck, StoryCheckBrief,
    StoryDraft, Writer,
};
use crate::{Billed, BoxFuture, Cost, KeyStore, Provider, ProviderError, Tokens};

/// How long one writing call may take: self-hosted models can be slow.
pub const WRITER_TIMEOUT: Duration = Duration::from_secs(600);

/// The real writer on the active LLM Custom account.
#[derive(Clone)]
pub struct OpenAiCompatWriter {
    client: Client,
    keys: Arc<dyn KeyStore>,
}

impl std::fmt::Debug for OpenAiCompatWriter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiCompatWriter")
            .field("client", &self.client)
            .finish_non_exhaustive()
    }
}

impl OpenAiCompatWriter {
    /// A writer on the active LLM Custom account in `keys`, read at each
    /// call.
    pub fn new(keys: Arc<dyn KeyStore>) -> Self {
        Self {
            client: Client::new(WRITER_TIMEOUT),
            keys,
        }
    }

    /// Gives up on a call after `timeout` instead of [`WRITER_TIMEOUT`].
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.client = Client::new(timeout);
        self
    }

    /// Sends `ask` to the active account and parses its answer with
    /// `parse`.
    async fn ask<T>(
        &self,
        ask: Ask,
        parse: impl FnOnce(&Value) -> Result<T, prompts::Malformed>,
    ) -> Result<Billed<T>, ProviderError> {
        let account = self.keys.custom_llm().await?.ok_or_else(|| {
            ProviderError::fatal(
                "Belum ada akun LLM Custom aktif: tambahkan di Pengaturan → API Keys, \
                 atau pindahkan Penulisan ke Claude",
            )
        })?;
        let tag = |error: ProviderError| error.on_account(Some(account.id));
        let request = ChatRequest {
            messages: vec![
                ChatMessage::system(ask.system),
                ChatMessage::user(ask.prompt),
            ],
            response_format: Some(JsonSchema::new(ask.name, ask.schema)),
            max_tokens: None,
            temperature: None,
        };
        let reply = self
            .client
            .chat(&account.endpoint, &request)
            .await
            .map_err(|error| tag(call_failed(&account, error)))?;
        let value = reply
            .json::<Value>()
            .ok()
            .and_then(|json| parse(&json).ok())
            .ok_or_else(|| tag(not_json(&account)))?;
        let tokens = Tokens {
            prompt: reply.usage.prompt_tokens,
            completion: reply.usage.completion_tokens,
        };
        Ok(Billed::new(value, Provider::CustomLlm, Cost::ZERO).with_tokens(tokens))
    }
}

/// An answer that is not the JSON the step asked for: worth asking again.
fn not_json(account: &CustomLlmAccount) -> ProviderError {
    ProviderError::retryable(format!(
        "LLM Custom “{}” menjawab bukan JSON yang valid",
        account.label
    ))
}

/// A call that failed, in the Operator's words, with the account's name.
fn call_failed(account: &CustomLlmAccount, error: CallError) -> ProviderError {
    let label = &account.label;
    match error {
        CallError::Unreachable { reason } => ProviderError::retryable(format!(
            "LLM Custom “{label}” tidak bisa dihubungi: {reason}"
        )),
        CallError::Rejected { reason } => {
            ProviderError::fatal(format!("LLM Custom “{label}” menolak API key: {reason}"))
        }
        CallError::InvalidResponse { .. } => not_json(account),
        CallError::Refused { status, reason } => {
            let message = format!("LLM Custom “{label}” gagal menjawab: {reason}");
            match reqwest::StatusCode::from_u16(status) {
                Ok(status) => ProviderError::from_status(status, message),
                Err(_) => ProviderError::fatal(message),
            }
        }
    }
}

impl Writer for OpenAiCompatWriter {
    fn write_story<'a>(
        &'a self,
        brief: &'a StoryBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        Box::pin(self.ask(prompts::story(brief), parse_story))
    }

    fn check_story<'a>(
        &'a self,
        brief: &'a StoryCheckBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryCheck>, ProviderError>> {
        Box::pin(self.ask(prompts::check(brief), parse_check))
    }

    fn fit_story<'a>(
        &'a self,
        brief: &'a FitBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        Box::pin(self.ask(prompts::fit(brief), parse_story))
    }

    fn write_publish_kit<'a>(
        &'a self,
        brief: &'a PublishKitBrief,
    ) -> BoxFuture<'a, Result<Billed<PublishKitDraft>, ProviderError>> {
        Box::pin(self.ask(prompts::publish_kit(brief), parse_publish_kit))
    }

    /// Riset needs web search and stays on Claude (ADR-0008); the router
    /// never sends it here.
    fn propose_ideas<'a>(
        &'a self,
        _brief: &'a IdeaBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<IdeaDraft>>, ProviderError>> {
        Box::pin(std::future::ready(Err(ProviderError::fatal(
            "Riset selalu memakai Claude, bukan LLM Custom",
        ))))
    }
}
