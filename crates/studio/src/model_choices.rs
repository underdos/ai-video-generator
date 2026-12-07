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
    /// Its option's node in the design ([`crate::ImageModel::design_node`]).
    pub design_node: Option<&'static str>,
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
    /// The image and video models a Niche can choose, grouped by provider.
    /// Each picker lists its providers in the order their models first
    /// come in [`IMAGE_MODELS`] / [`VIDEO_MODELS`], so the default's
    /// provider is first. A provider with no models of a kind has no group
    /// in that picker.
    pub async fn media_model_choices(&self) -> Result<ModelChoices, Error> {
        let mut accounts = Vec::new();
        for provider in MediaProvider::ALL {
            let account = self
                .active_account(provider.key_provider())
                .await?
                .map(|account| account.label);
            accounts.push((provider, account));
        }
        let images = groups(
            &accounts,
            IMAGE_MODELS.iter().map(|model| {
                let estimate = model.estimate_per_video();
                let choice = ModelChoice {
                    design_node: model.design_node,
                    ..choice(model.id, model.name, model.note, estimate)
                };
                (model.provider(), choice)
            }),
        );
        let video = groups(
            &accounts,
            VIDEO_MODELS.iter().map(|model| {
                let estimate = model.estimate_per_clip();
                (
                    model.provider(),
                    choice(model.id, model.name, model.note, estimate),
                )
            }),
        );
        Ok(ModelChoices { images, video })
    }
}

/// `models` grouped by provider, providers in the order of their first
/// model, each with its active account from `accounts`.
fn groups(
    accounts: &[(MediaProvider, Option<String>)],
    models: impl Iterator<Item = (MediaProvider, ModelChoice)>,
) -> Vec<ModelGroup> {
    let mut groups: Vec<ModelGroup> = Vec::new();
    for (provider, model) in models {
        match groups.iter_mut().find(|group| group.provider == provider) {
            Some(group) => group.models.push(model),
            None => groups.push(ModelGroup {
                provider,
                account: accounts
                    .iter()
                    .find(|(p, _)| *p == provider)
                    .and_then(|(_, account)| account.clone()),
                models: vec![model],
            }),
        }
    }
    groups
}

fn choice(id: &'static str, name: &'static str, note: &'static str, estimate: Cost) -> ModelChoice {
    ModelChoice {
        id,
        name,
        note,
        estimate,
        design_node: None,
    }
}
