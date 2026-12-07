//! Per-provider concurrency limits (spec #1, "Job queue": configurable
//! per-provider concurrency limits).
//!
//! Every paid provider call of a real Production takes a slot of its
//! provider first and holds it until the call returns, so no more than the
//! configured number of calls to one provider run at once in this process,
//! however many jobs the worker runs side by side.

use std::sync::Arc;

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::Provider;

/// How many calls to each paid provider may run at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderConcurrency {
    pub anthropic: usize,
    pub fal: usize,
    /// The Gemini API (Nano Banana 2 stills).
    pub google: usize,
    /// Runware. It sets no concurrency limit of its own and recommends 2
    /// to 4 requests at once.
    pub runware: usize,
    pub elevenlabs: usize,
    pub youtube: usize,
    /// Azure Speech. Its free tier also allows only 20 requests a minute,
    /// which the adapter paces itself.
    pub azure: usize,
}

impl Default for ProviderConcurrency {
    /// Claude and fal.ai 4 each; Google 2 (a new paid tier allows few
    /// images a minute); Runware 2; ElevenLabs 2 (its smaller plans allow 2
    /// to 3 requests at once); YouTube 2; Azure Speech 1 (the free tier's
    /// 20 requests a minute leave no room for more).
    fn default() -> Self {
        Self {
            anthropic: 4,
            fal: 4,
            google: 2,
            runware: 2,
            elevenlabs: 2,
            youtube: 2,
            azure: 1,
        }
    }
}

impl ProviderConcurrency {
    /// The limit for `provider`; `None` for one that is never limited (the
    /// Telegram bot spends nothing; LLM Custom is the Operator's own server).
    pub fn limit(&self, provider: Provider) -> Option<usize> {
        match provider {
            // Claude calls take Anthropic's slots on either backend.
            Provider::Anthropic | Provider::ClaudeSubscription => Some(self.anthropic),
            Provider::Fal => Some(self.fal),
            Provider::Google => Some(self.google),
            Provider::Runware => Some(self.runware),
            Provider::ElevenLabs => Some(self.elevenlabs),
            Provider::YouTube => Some(self.youtube),
            Provider::AzureSpeech => Some(self.azure),
            // The Operator's own server; not limited yet.
            Provider::Telegram | Provider::CustomLlm => None,
        }
    }
}

/// The slots of every limited provider, shared by all clones of a Studio.
#[derive(Clone)]
pub(crate) struct ProviderSlots {
    limits: ProviderConcurrency,
    slots: Arc<[(Provider, Arc<Semaphore>)]>,
}

impl ProviderSlots {
    pub(crate) fn new(limits: ProviderConcurrency) -> Self {
        let slots = Provider::ALL
            .into_iter()
            .filter_map(|provider| {
                let limit = limits.limit(provider)?.max(1);
                Some((provider, Arc::new(Semaphore::new(limit))))
            })
            .collect();
        Self { limits, slots }
    }

    pub(crate) fn limits(&self) -> ProviderConcurrency {
        self.limits
    }

    /// Waits for a free slot of `provider`; the slot is free again when the
    /// permit drops. `None` for a provider without a limit.
    pub(crate) async fn take(&self, provider: Provider) -> Option<OwnedSemaphorePermit> {
        let (_, semaphore) = self.slots.iter().find(|(p, _)| *p == provider)?;
        // The semaphore is never closed.
        semaphore.clone().acquire_owned().await.ok()
    }
}
