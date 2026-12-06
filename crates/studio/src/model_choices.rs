//! The Niche editor's image and video model pickers (spec #54, US 21–22):
//! every offered model grouped by provider, with its estimate and whether
//! the provider has a saved account to pay for it.

use providers::media_model::MediaProvider;

use crate::{Cost, Error, IMAGE_MODELS, Studio, VIDEO_MODELS};

/// One model in a picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelChoice {
    /// Provider-qualified model id, as a Niche stores it.
    pub id: &'static str,
    pub name: &'static str,
    pub note: &'static str,
    /// For an image model, the stills of one video
    /// ([`crate::ImageModel::estimate_per_video`]); for a video model, one
    /// 5 s clip ([`crate::VideoModel::estimate_per_clip`]).
    pub estimate: Cost,
}

/// One provider's models in a picker, in the order offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelGroup {
    pub provider: MediaProvider,
    /// The provider has a saved key; without one its models are shown but
    /// can't be chosen.
    pub has_account: bool,
    // TODO(#55/#58): the active Provider Account's label
    // (`KeyStore::active_account`) for the group head.
    pub models: Vec<ModelChoice>,
}

/// Both pickers, each grouped by provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelChoices {
    pub images: Vec<ModelGroup>,
    pub video: Vec<ModelGroup>,
}

impl Studio {
    /// The image and video models a Niche can choose, grouped by provider
    /// in [`MediaProvider::ALL`] order.
    pub async fn media_model_choices(&self) -> Result<ModelChoices, Error> {
        let mut images = Vec::new();
        let mut video = Vec::new();
        for provider in MediaProvider::ALL {
            let has_account = self.api_key(provider.key_provider()).await?.is_some();
            images.push(ModelGroup {
                provider,
                has_account,
                models: IMAGE_MODELS
                    .iter()
                    .filter(|model| model.provider == provider)
                    .map(|model| ModelChoice {
                        id: model.id,
                        name: model.name,
                        note: model.note,
                        estimate: model.estimate_per_video(),
                    })
                    .collect(),
            });
            video.push(ModelGroup {
                provider,
                has_account,
                models: VIDEO_MODELS
                    .iter()
                    .filter(|model| model.provider == provider)
                    .map(|model| ModelChoice {
                        id: model.id,
                        name: model.name,
                        note: model.note,
                        estimate: model.estimate_per_clip(),
                    })
                    .collect(),
            });
        }
        Ok(ModelChoices { images, video })
    }
}
