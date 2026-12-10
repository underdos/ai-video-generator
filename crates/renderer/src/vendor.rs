//! The vendor bundle: the libraries and fonts a Coded Scene may load, built
//! into the binary so they are versioned with the app and never fetched.
//!
//! A Scene reaches them at `./vendor/<path>`:
//!
//! - `three.module.min.js`, mapped to `three` by the Scene's import map;
//! - `gsap.min.js`;
//! - `fonts.css`, which declares Inter, Poppins, Montserrat, Playfair Display
//!   and JetBrains Mono from `fonts/*.woff2`.
//!
//! The renderer serves these from memory; the app's public vendor routes
//! (live preview in the browser) serve the same bytes through [`get`].

/// Bumped whenever the bundle's contents (or the Scene Kit's, see [`crate::kit`]) change, so caches can be keyed on it.
pub const BUNDLE_VERSION: &str = "2";
/// Three.js, as in the prototype.
pub const THREE_VERSION: &str = "0.170.0";
/// GSAP (free under GreenSock's standard licence), as in the prototype.
pub const GSAP_VERSION: &str = "3.12.5";

/// One bundled file.
#[derive(Debug, Clone, Copy)]
pub struct Asset {
    pub bytes: &'static [u8],
    pub content_type: &'static str,
}

macro_rules! assets {
    ($($path:literal => $file:literal, $content_type:literal;)*) => {
        const ASSETS: &[(&str, Asset)] = &[$((
            $path,
            Asset { bytes: include_bytes!(concat!("../vendor/", $file)), content_type: $content_type },
        )),*];
    };
}

assets! {
    "three.module.min.js" => "three.module.min.js", "text/javascript";
    "gsap.min.js" => "gsap.min.js", "text/javascript";
    "fonts.css" => "fonts.css", "text/css";
    "fonts/inter.woff2" => "fonts/inter.woff2", "font/woff2";
    "fonts/montserrat.woff2" => "fonts/montserrat.woff2", "font/woff2";
    "fonts/playfair-display.woff2" => "fonts/playfair-display.woff2", "font/woff2";
    "fonts/jetbrains-mono.woff2" => "fonts/jetbrains-mono.woff2", "font/woff2";
    "fonts/poppins-400.woff2" => "fonts/poppins-400.woff2", "font/woff2";
    "fonts/poppins-600.woff2" => "fonts/poppins-600.woff2", "font/woff2";
    "fonts/poppins-700.woff2" => "fonts/poppins-700.woff2", "font/woff2";
}

/// The bundled file at `path`, relative to `vendor/` (e.g. `gsap.min.js`).
pub fn get(path: &str) -> Option<Asset> {
    ASSETS
        .iter()
        .find(|(known, _)| *known == path)
        .map(|(_, asset)| *asset)
}

/// Every bundled path, relative to `vendor/`.
pub fn paths() -> impl Iterator<Item = &'static str> {
    ASSETS.iter().map(|(path, _)| *path)
}
