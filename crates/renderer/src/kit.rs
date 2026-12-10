//! The **Scene Kit**: the JS module a Coded Scene composes from (camera
//! moves, text reveals, materials, particles, backgrounds, the Title Card, ...)
//! and the short reference of it that goes into Claude's system prompt.
//!
//! The kit ships in the binary next to the [`vendor`](crate::vendor) bundle and
//! is served the same way: the renderer answers `/kit/kit.js` from memory, and
//! the app's public route serves [`get`]. A Scene imports it as `kit` through
//! its import map (`import * as kit from 'kit'`).

use crate::vendor::Asset;

/// The kit module (`kit/kit.js`).
pub const SOURCE: &str = include_str!("../kit/kit.js");

/// What Claude is told about the kit: about 1-2k tokens. A test keeps it in
/// sync with the exports of [`SOURCE`].
pub const API_REFERENCE: &str = include_str!("../kit/kit-api.md");

const FILES: &[(&str, Asset)] = &[(
    "kit.js",
    Asset {
        bytes: SOURCE.as_bytes(),
        content_type: "text/javascript",
    },
)];

/// The kit file at `path`, relative to `kit/` (only `kit.js`).
pub fn get(path: &str) -> Option<Asset> {
    FILES
        .iter()
        .find(|(known, _)| *known == path)
        .map(|(_, asset)| *asset)
}
