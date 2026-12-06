//! The Niche editor's image and video model pickers (spec #54, US 21–22):
//! every offered model grouped by provider, with its estimate and the
//! provider's active account, which pays for it.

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
    /// The label of the provider's active Provider Account; `None` when
    /// none is saved, and then its models are shown but can't be chosen.
    pub account: Option<String>,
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
    /// in [`MediaProvider::ALL`] order. A provider with no models of a
    /// kind has no group in that picker.
    pub async fn media_model_choices(&self) -> Result<ModelChoices, Error> {
        let mut images = Vec::new();
        let mut video = Vec::new();
        for provider in MediaProvider::ALL {
            let account = self
                .active_account(provider.key_provider())
                .await?
                .map(|account| account.label);
            let image_choices = IMAGE_MODELS
                .iter()
                .filter(|model| model.provider() == provider)
                .map(|model| choice(model.id, model.name, model.note, model.estimate_per_video()));
            let video_choices = VIDEO_MODELS
                .iter()
                .filter(|model| model.provider() == provider)
                .map(|model| choice(model.id, model.name, model.note, model.estimate_per_clip()));
            images.extend(group(provider, &account, image_choices));
            video.extend(group(provider, &account, video_choices));
        }
        Ok(ModelChoices { images, video })
    }
}

fn choice(id: &'static str, name: &'static str, note: &'static str, estimate: Cost) -> ModelChoice {
    ModelChoice {
        id,
        name,
        note,
        estimate,
    }
}

/// `provider`'s group of `models`; `None` when it has none of the kind.
fn group(
    provider: MediaProvider,
    account: &Option<String>,
    models: impl Iterator<Item = ModelChoice>,
) -> Option<ModelGroup> {
    let models: Vec<ModelChoice> = models.collect();
    (!models.is_empty()).then(|| ModelGroup {
        provider,
        account: account.clone(),
        models,
    })
}
