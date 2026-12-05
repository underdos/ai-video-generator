//! The Final Video and its Publish Kit from the browser (S1-17): the
//! server functions that load them and choose a thumbnail, and the plain
//! data they exchange. Studio decides; this module only translates.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// The Final Video page of the Production `id`.
pub fn final_video_path(id: i64) -> String {
    format!("/produksi/{id}/final")
}

/// The Final Video & Publish Kit screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinalVideoView {
    pub id: i64,
    pub idea: String,
    /// `9:16` or `16:9`.
    pub aspect_ratio: String,
    /// `0:58 · 9:16 · 1080×1920 · 30fps · Captions terbakar · …`
    pub summary: String,
    pub video: DownloadView,
    pub title: String,
    pub description: String,
    /// Without the `#`.
    pub hashtags: Vec<String>,
    pub thumbnails: Vec<ThumbnailView>,
    pub publish_kit: DownloadView,
    /// What to tick when uploading.
    pub ai_label_reminder: String,
    /// `$2.64`
    pub total_cost: String,
    /// Step label and amount, in pipeline order.
    pub cost_per_step: Vec<(String, String)>,
    /// `Working Files disimpan sampai 14 Des (14 hari). …`
    pub retention: String,
    /// It can still be reopened (its Working Files are kept).
    pub reopenable: bool,
    /// *Produksi baru dari Idea ini*, for when it can no longer be reopened.
    pub new_production: String,
}

/// A file to download.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadView {
    pub url: String,
    /// The name the browser saves it as, e.g. `Final Video.mp4`.
    pub name: String,
    /// `42 MB`
    pub size: String,
}

/// One thumbnail option.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThumbnailView {
    /// The asset key, e.g. `thumbnail-2.png`.
    pub key: String,
    pub download: DownloadView,
    pub chosen: bool,
}

impl FinalVideoView {
    /// The chosen thumbnail, if there is any option.
    pub fn thumbnail(&self) -> Option<&ThumbnailView> {
        self.thumbnails.iter().find(|option| option.chosen)
    }

    /// Title, description, and hashtags as one text to paste.
    pub fn copy_all(&self) -> String {
        format!(
            "{}\n\n{}\n\n{}",
            self.title,
            self.description,
            hashtag_line(&self.hashtags)
        )
    }
}

/// `#horor #urbanlegend`
pub fn hashtag_line(hashtags: &[String]) -> String {
    hashtags
        .iter()
        .map(|tag| format!("#{tag}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `POST /api/final-video/load`. `None` when the Production `id` does not
/// exist or has no Final Video yet.
#[server(endpoint = "final-video/load")]
pub async fn load_final_video(id: i64) -> Result<Option<FinalVideoView>, ServerFnError> {
    let studio = studio()?;
    let Some(production) = studio.production(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    let Some(delivered) = studio.final_video(id.into()).await.map_err(internal)? else {
        return Ok(None);
    };
    Ok(Some(convert::view(production, delivered)))
}

/// `POST /api/final-video/thumbnail`: makes `key` the Publish Kit's
/// thumbnail. `false` when it is not one of the options.
#[server(endpoint = "final-video/thumbnail")]
pub async fn choose_thumbnail(id: i64, key: String) -> Result<bool, ServerFnError> {
    use studio::ThumbnailError;

    match studio()?.choose_thumbnail(id.into(), &key).await {
        Ok(()) => Ok(true),
        Err(
            ThumbnailError::ProductionNotFound
            | ThumbnailError::NotReady
            | ThumbnailError::UnknownThumbnail,
        ) => Ok(false),
        Err(ThumbnailError::Studio(error)) => Err(internal(error)),
    }
}

#[cfg(feature = "ssr")]
fn studio() -> Result<studio::Studio, ServerFnError> {
    use_context::<studio::Studio>().ok_or_else(|| ServerFnError::new("Studio is not available"))
}

#[cfg(feature = "ssr")]
fn internal(error: studio::Error) -> ServerFnError {
    tracing::error!(%error, "Final Video request failed");
    ServerFnError::new("Terjadi kesalahan di server.")
}

/// Between Studio's Final Video and the browser's.
#[cfg(feature = "ssr")]
mod convert {
    use studio::{DeliveredFile, FinalVideo, Production, Step};

    use super::{DownloadView, FinalVideoView, ThumbnailView};
    use crate::productions::media_url;

    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
    ];

    pub fn view(production: Production, delivered: FinalVideo) -> FinalVideoView {
        let id = production.id.get();
        let download = |file: &DeliveredFile, name: &str| DownloadView {
            url: media_url(id, &file.key),
            name: name.to_owned(),
            size: size(file.bytes),
        };
        // Whole seconds, as the Video Player counts them.
        let seconds = delivered.duration.as_secs();
        let mut summary = vec![
            format!("{}:{:02}", seconds / 60, seconds % 60),
            delivered.aspect_ratio.to_string(),
            format!("{}×{}", delivered.width, delivered.height),
            format!("{}fps", delivered.fps),
        ];
        if delivered.captions {
            summary.push("Captions terbakar".into());
        }
        summary.push("Background Music di-duck saat Line diucapkan.".into());
        let kit = &delivered.publish_kit;
        let until = delivered.working_files_until;
        let date = |at: time::OffsetDateTime| {
            format!(
                "{} {}",
                at.day(),
                MONTHS[usize::from(u8::from(at.month())) - 1]
            )
        };
        let days = delivered.working_files_retention.whole_days();
        let retention = if delivered.reopenable {
            format!(
                "Working Files disimpan sampai {} ({days} hari). Final Video & Publish Kit \
                 disimpan permanen.",
                date(until)
            )
        } else {
            format!(
                "Working Files dihapus {} (retensi {days} hari). Final Video & Publish Kit tetap \
                 tersedia permanen.",
                date(delivered.working_files_deleted_at.unwrap_or(until))
            )
        };
        FinalVideoView {
            id,
            idea: production.idea.clone(),
            aspect_ratio: delivered.aspect_ratio.to_string(),
            summary: summary.join(" · "),
            video: download(&delivered.video, "Final Video.mp4"),
            title: kit.title.clone(),
            description: kit.description.clone(),
            hashtags: kit.hashtags.clone(),
            thumbnails: kit
                .thumbnails
                .iter()
                .map(|option| ThumbnailView {
                    key: option.file.key.clone(),
                    download: download(
                        &option.file,
                        &format!("Thumbnail.{}", extension(&option.file.key)),
                    ),
                    chosen: option.chosen,
                })
                .collect(),
            publish_kit: download(&kit.file, "Publish Kit.txt"),
            ai_label_reminder: studio::AI_LABEL_REMINDER.to_owned(),
            total_cost: delivered.cost.total.to_string(),
            cost_per_step: delivered
                .cost
                .per_step
                .iter()
                .map(|entry| (step_label(entry.step).to_owned(), entry.cost.to_string()))
                .collect(),
            retention,
            reopenable: delivered.reopenable,
            new_production: crate::reopen::new_production_from_idea(
                delivered.niche.get(),
                &production.idea,
            ),
        }
    }

    fn step_label(step: Step) -> &'static str {
        match step {
            Step::Idea => "Riset & Idea",
            Step::Story => "Story",
            Step::Voices => "Suara",
            Step::Storyboard => "Storyboard",
            Step::Visuals => "Visual",
            Step::Music => "Musik",
            Step::Assembly => "Penggabungan",
            Step::PublishKit => "Publish Kit",
        }
    }

    fn extension(key: &str) -> &str {
        key.rsplit_once('.')
            .map_or("png", |(_, extension)| extension)
    }

    /// `512 B`, `2 KB`, `1.1 MB`, `42 MB`.
    fn size(bytes: u64) -> String {
        const KB: u64 = 1024;
        const MB: u64 = 1024 * 1024;
        match bytes {
            0..KB => format!("{bytes} B"),
            KB..MB => format!("{} KB", bytes.div_ceil(KB)),
            _ if bytes < 10 * MB => format!("{:.1} MB", bytes as f64 / MB as f64),
            _ => format!("{} MB", (bytes as f64 / MB as f64).round() as u64),
        }
    }
}
