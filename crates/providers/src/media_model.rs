//! Image and video model ids carry their provider, like voices do
//! ([`crate::voices::VoiceId`]): `fal:<endpoint>`,
//! `google:<model>[@variant]` (e.g. `google:gemini-3.1-flash-image@0.5K`)
//! or `runware:<AIR>[@variant]` (e.g. `runware:bytedance:seedream@5.5`,
//! whose AIR keeps its own `:` and `@`). A Niche stores the qualified
//! id; the routing generators ([`crate::image::ImageRouter`],
//! [`crate::video::VideoRouter`]) send each request to the adapter its
//! prefix names, with the provider's own model id.

use std::collections::HashMap;
use std::sync::Arc;

use crate::{Provider, ProviderError};

/// Who makes a Niche's stills or Motion Clips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaProvider {
    Fal,
    /// The Gemini API: Nano Banana 2 stills.
    Google,
    /// Runware: Seedream stills, Seedance and Kling Motion Clips.
    Runware,
}

impl MediaProvider {
    pub const ALL: [MediaProvider; 3] = [
        MediaProvider::Fal,
        MediaProvider::Google,
        MediaProvider::Runware,
    ];

    /// The prefix of a qualified model id.
    pub fn slug(self) -> &'static str {
        match self {
            MediaProvider::Fal => "fal",
            MediaProvider::Google => "google",
            MediaProvider::Runware => "runware",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|provider| provider.slug() == slug)
    }

    /// The provider's name for the Operator.
    pub fn title(self) -> &'static str {
        self.key_provider().name()
    }

    /// Whose key (Provider Account) the provider's calls use.
    pub fn key_provider(self) -> Provider {
        match self {
            MediaProvider::Fal => Provider::Fal,
            MediaProvider::Google => Provider::Google,
            MediaProvider::Runware => Provider::Runware,
        }
    }

    /// Whose key pays for a call with the stored model id `model`: the
    /// provider its prefix names, fal.ai for an unknown one (such a call
    /// fails in the router anyway).
    pub fn key_provider_of(model: &str) -> Provider {
        ModelId::parse(model).map_or(Provider::Fal, |id| id.provider().key_provider())
    }
}

/// A provider-qualified image or video model id, e.g. `fal:fal-ai/flux-2`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ModelId {
    provider: MediaProvider,
    name: String,
}

impl ModelId {
    /// A fal.ai endpoint, e.g. `fal-ai/flux-2`.
    pub fn fal(endpoint: impl Into<String>) -> Self {
        Self {
            provider: MediaProvider::Fal,
            name: endpoint.into(),
        }
    }

    /// Reads a stored id. A bare id (no `provider:` prefix, as stored
    /// before spec #54) is a fal.ai endpoint; an unknown prefix is `None`.
    /// An empty id is fal.ai's default model.
    pub fn parse(id: &str) -> Option<Self> {
        let id = id.trim();
        match id.split_once(':') {
            Some((prefix, name)) => MediaProvider::from_slug(prefix).map(|provider| Self {
                provider,
                name: name.to_owned(),
            }),
            None => Some(Self::fal(id)),
        }
    }

    pub fn provider(&self) -> MediaProvider {
        self.provider
    }

    /// The provider's own model id, as its API takes it.
    pub fn name(&self) -> &str {
        &self.name
    }
}

impl std::fmt::Display for ModelId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.provider.slug(), self.name)
    }
}

/// The adapters of a routing generator ([`crate::image::ImageRouter`],
/// [`crate::video::VideoRouter`]), one per model provider.
pub(crate) struct Routes<A: ?Sized> {
    adapters: HashMap<MediaProvider, Arc<A>>,
}

impl<A: ?Sized> Default for Routes<A> {
    fn default() -> Self {
        Self {
            adapters: HashMap::new(),
        }
    }
}

impl<A: ?Sized> Clone for Routes<A> {
    fn clone(&self) -> Self {
        Self {
            adapters: self.adapters.clone(),
        }
    }
}

impl<A: ?Sized> Routes<A> {
    /// `adapter` makes `provider`'s models.
    pub fn insert(&mut self, provider: MediaProvider, adapter: Arc<A>) {
        self.adapters.insert(provider, adapter);
    }

    /// The adapter of the provider the qualified `model` names, and the
    /// parsed id. `kind` (`image`, `video`) names what is made in errors.
    pub fn route(&self, model: &str, kind: &str) -> Result<(&Arc<A>, ModelId), ProviderError> {
        let id = ModelId::parse(model)
            .ok_or_else(|| ProviderError::fatal(format!("unknown {kind} model {model:?}")))?;
        let adapter = self.adapters.get(&id.provider()).ok_or_else(|| {
            ProviderError::fatal(format!("no {kind} adapter for {}", id.provider().title()))
        })?;
        Ok((adapter, id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qualified_ids_round_trip_and_bare_ids_are_fal_endpoints() {
        let id = ModelId::parse("fal:fal-ai/flux-2").unwrap();
        assert_eq!(id.provider(), MediaProvider::Fal);
        assert_eq!(id.name(), "fal-ai/flux-2");
        assert_eq!(id.to_string(), "fal:fal-ai/flux-2");
        assert_eq!(
            ModelId::parse("fal-ai/flux-pro/v1.1"),
            Some(ModelId::fal("fal-ai/flux-pro/v1.1"))
        );
        assert_eq!(ModelId::parse("rewind:flux-2-klein"), None);
        let google = ModelId::parse("google:gemini-3.1-flash-image@0.5K").unwrap();
        assert_eq!(google.provider(), MediaProvider::Google);
        assert_eq!(google.name(), "gemini-3.1-flash-image@0.5K");
        assert_eq!(
            MediaProvider::key_provider_of("google:gemini-3.1-flash-image@1K"),
            Provider::Google
        );
    }

    #[test]
    fn runware_ids_keep_the_airs_own_colon_and_at() {
        let id = ModelId::parse("runware:bytedance:seedream@5.5").unwrap();

        assert_eq!(id.provider(), MediaProvider::Runware);
        assert_eq!(id.name(), "bytedance:seedream@5.5");
        assert_eq!(id.to_string(), "runware:bytedance:seedream@5.5");
        assert_eq!(MediaProvider::Runware.title(), "Runware");
        assert_eq!(
            MediaProvider::key_provider_of("runware:bytedance:2@2"),
            Provider::Runware
        );
    }
}
