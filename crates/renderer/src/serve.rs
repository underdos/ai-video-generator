//! What the page may load. Chromium never reaches the network: every request
//! is paused (CDP `Fetch`) and answered from here, or aborted.

use std::path::{Path, PathBuf};

use crate::{kit, vendor};

/// The fake origin the Scene is loaded from. Nothing resolves it; requests to
/// it are answered by [`Files::resolve`].
pub(crate) const ORIGIN: &str = "http://scene.local";

/// A folder the caller lets the Scene read, under a URL prefix (the Scene Kit
/// is mounted this way).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedDir {
    /// Absolute URL path prefix, e.g. `/kit/`.
    pub url_prefix: String,
    pub dir: PathBuf,
}

/// The answer to one request.
#[derive(Debug)]
pub(crate) enum Served {
    Body {
        body: Vec<u8>,
        content_type: &'static str,
    },
    /// Inside the sandbox but there is no such file.
    Missing,
    /// Outside the sandbox: aborted and reported.
    Blocked,
}

pub(crate) struct Files {
    scene_dir: PathBuf,
    allowed: Vec<AllowedDir>,
}

impl Files {
    pub(crate) fn new(scene_dir: &Path, allowed: &[AllowedDir]) -> std::io::Result<Self> {
        Ok(Self {
            scene_dir: scene_dir.canonicalize()?,
            allowed: allowed
                .iter()
                .map(|mount| {
                    Ok(AllowedDir {
                        url_prefix: mount.url_prefix.clone(),
                        dir: mount.dir.canonicalize()?,
                    })
                })
                .collect::<std::io::Result<_>>()?,
        })
    }

    pub(crate) async fn resolve(&self, url: &str) -> Served {
        let Some(path) = url
            .strip_prefix(ORIGIN)
            .filter(|rest| rest.starts_with('/'))
            .map(|rest| rest.split(['?', '#']).next().unwrap_or(rest))
        else {
            return Served::Blocked;
        };
        if path.contains("..") || path.contains('\\') || path.contains('%') {
            return Served::Blocked;
        }
        if let Some(name) = path.strip_prefix("/vendor/") {
            return match vendor::get(name) {
                Some(asset) => Served::Body {
                    body: asset.bytes.to_vec(),
                    content_type: asset.content_type,
                },
                None => Served::Missing,
            };
        }
        if let Some(name) = path.strip_prefix("/kit/") {
            return match kit::get(name) {
                Some(asset) => Served::Body {
                    body: asset.bytes.to_vec(),
                    content_type: asset.content_type,
                },
                None => Served::Missing,
            };
        }
        let (root, relative) = self
            .allowed
            .iter()
            .find_map(|mount| {
                path.strip_prefix(&mount.url_prefix)
                    .map(|rest| (&mount.dir, rest))
            })
            .unwrap_or((&self.scene_dir, &path[1..]));
        let Ok(file) = root.join(relative).canonicalize() else {
            return Served::Missing;
        };
        // A symlink out of the folder is outside the sandbox too.
        if !file.starts_with(root) {
            return Served::Blocked;
        }
        match tokio::fs::read(&file).await {
            Ok(body) => Served::Body {
                body,
                content_type: content_type(&file),
            },
            Err(_) => Served::Missing,
        }
    }
}

fn content_type(file: &Path) -> &'static str {
    match file.extension().and_then(|e| e.to_str()) {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        _ => "application/octet-stream",
    }
}
