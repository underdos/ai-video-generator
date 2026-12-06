//! Image and video model ids carry their provider, like voices do
//! ([`crate::voices::VoiceId`]): `fal:<endpoint>` (and, from spec #54's
//! Google slice, `google:<model>[@variant]`). A Niche stores the qualified
//! id; the routing generators ([`crate::image::ImageRouter`],
//! [`crate::video::VideoRouter`]) send each request to the adapter its
//! prefix names, with the provider's own model id.

use crate::Provider;

/// Who makes a Niche's stills or Motion Clips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaProvider {
    Fal,
}

impl MediaProvider {
    pub const ALL: [MediaProvider; 1] = [MediaProvider::Fal];

    /// The prefix of a qualified model id.
    pub fn slug(self) -> &'static str {
        match self {
            MediaProvider::Fal => "fal",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|provider| provider.slug() == slug)
    }

    /// The provider's name for the Operator.
    pub fn title(self) -> &'static str {
        match self {
            MediaProvider::Fal => "fal.ai",
        }
    }

    /// Whose key (Provider Account) the provider's calls use.
    pub fn key_provider(self) -> Provider {
        match self {
            MediaProvider::Fal => Provider::Fal,
        }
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
        assert_eq!(ModelId::parse("runware:seedream"), None);
    }
}
