//! The Writer on LLM Custom (spec #64, US 18–20): the same prompts and JSON
//! schemas as Claude's writer (`writer::prompts`), sent to the active LLM
//! Custom account's `POST {base}/chat/completions` with the schema in
//! `response_format`.
//!
//! Every call is billed at $0 under [`Provider::CustomLlm`], with the
//! tokens the server reports. An answer that is not JSON, or not the JSON
//! the schema asks for, is retryable, so a small model that rambles gets
//! the step's normal attempts; so are a server that is down or too slow.

use serde_json::Value;

use super::{ChatMessage, ChatRequest, JsonSchema, OpenAiCompatModel};
use crate::language_models::LanguageTask;
use crate::research::{IdeaBrief, IdeaDraft};
use crate::writer::prompts::{
    self, WritingPrompt, parse_check, parse_publish_kit, parse_scene_briefs, parse_story,
};
use crate::writer::{
    FitBrief, PublishKitBrief, PublishKitDraft, SceneBriefDraft, SceneBriefsBrief, SceneCode,
    SceneCodeBrief, SceneCodeFix, StoryBrief, StoryCheck, StoryCheckBrief, StoryDraft, Writer,
};
use crate::{Billed, BoxFuture, ProviderError};

impl OpenAiCompatModel {
    /// Sends `prompt` to the active account and parses its answer with
    /// `parse`.
    async fn write<T>(
        &self,
        prompt: WritingPrompt,
        parse: impl FnOnce(&Value) -> Result<T, prompts::Malformed>,
    ) -> Result<Billed<T>, ProviderError> {
        let request = ChatRequest {
            messages: vec![
                ChatMessage::system(prompt.system),
                ChatMessage::user(prompt.prompt),
            ],
            response_format: Some(JsonSchema::new(prompt.name, prompt.schema)),
            max_tokens: None,
            temperature: None,
        };
        self.ask(LanguageTask::Writing, &request, |json| parse(json).ok())
            .await
    }
}

impl Writer for OpenAiCompatModel {
    fn write_story<'a>(
        &'a self,
        brief: &'a StoryBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        Box::pin(self.write(prompts::story(brief), parse_story))
    }

    fn check_story<'a>(
        &'a self,
        brief: &'a StoryCheckBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryCheck>, ProviderError>> {
        Box::pin(self.write(prompts::check(brief), parse_check))
    }

    fn fit_story<'a>(
        &'a self,
        brief: &'a FitBrief,
    ) -> BoxFuture<'a, Result<Billed<StoryDraft>, ProviderError>> {
        Box::pin(self.write(prompts::fit(brief), parse_story))
    }

    fn write_publish_kit<'a>(
        &'a self,
        brief: &'a PublishKitBrief,
    ) -> BoxFuture<'a, Result<Billed<PublishKitDraft>, ProviderError>> {
        Box::pin(self.write(prompts::publish_kit(brief), parse_publish_kit))
    }

    fn write_scene_briefs<'a>(
        &'a self,
        brief: &'a SceneBriefsBrief,
    ) -> BoxFuture<'a, Result<Billed<Vec<SceneBriefDraft>>, ProviderError>> {
        Box::pin(self.write(prompts::scene_briefs(brief), |json| {
            parse_scene_briefs(json, brief)
        }))
    }

    /// Scene code is Claude only (ADR-0008); the router never sends it
    /// here.
    fn write_scene_code<'a>(
        &'a self,
        _brief: &'a SceneCodeBrief,
    ) -> BoxFuture<'a, Result<Billed<SceneCode>, ProviderError>> {
        Box::pin(std::future::ready(Err(ProviderError::fatal(
            "Coded Scene hanya ditulis oleh Claude, bukan LLM Custom",
        ))))
    }

    fn fix_scene_code<'a>(
        &'a self,
        _fix: &'a SceneCodeFix,
    ) -> BoxFuture<'a, Result<Billed<SceneCode>, ProviderError>> {
        Box::pin(std::future::ready(Err(ProviderError::fatal(
            "Coded Scene hanya ditulis oleh Claude, bukan LLM Custom",
        ))))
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
