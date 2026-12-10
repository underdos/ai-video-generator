//! The **Coded Look** (GLOSSARY): the style a coded Niche gives every video,
//! and the **style module** generated from it.
//!
//! A Look is a palette, a font from the bundled set, a background style and a
//! camera energy. The style module is a small JS file, made without Claude,
//! that every Scene of a Production imports (`import { look } from 'style'`),
//! so all Scenes share the Look.

use serde::{Deserialize, Serialize};

/// The four colours of a Look, as `#rrggbb`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palette {
    pub background: String,
    pub primary: String,
    pub accent: String,
    pub text: String,
}

/// The bundled fonts a Look may use (`vendor/fonts.css` declares them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Font {
    Inter,
    Poppins,
    Montserrat,
    PlayfairDisplay,
    JetbrainsMono,
}

impl Font {
    pub const ALL: [Font; 5] = [
        Font::Inter,
        Font::Poppins,
        Font::Montserrat,
        Font::PlayfairDisplay,
        Font::JetbrainsMono,
    ];

    /// The CSS `font-family` name declared by `vendor/fonts.css`.
    pub fn family(self) -> &'static str {
        match self {
            Font::Inter => "Inter",
            Font::Poppins => "Poppins",
            Font::Montserrat => "Montserrat",
            Font::PlayfairDisplay => "Playfair Display",
            Font::JetbrainsMono => "JetBrains Mono",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BackgroundStyle {
    Gradient,
    Grid,
    Particles,
    Fog,
    Solid,
}

impl BackgroundStyle {
    pub const ALL: [BackgroundStyle; 5] = [
        BackgroundStyle::Gradient,
        BackgroundStyle::Grid,
        BackgroundStyle::Particles,
        BackgroundStyle::Fog,
        BackgroundStyle::Solid,
    ];
}

/// How much the camera moves: Tenang (calm), Sedang (medium), Dinamis (lively).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CameraEnergy {
    Tenang,
    Sedang,
    Dinamis,
}

impl CameraEnergy {
    pub const ALL: [CameraEnergy; 3] = [
        CameraEnergy::Tenang,
        CameraEnergy::Sedang,
        CameraEnergy::Dinamis,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodedLook {
    pub palette: Palette,
    pub font: Font,
    pub background: BackgroundStyle,
    pub energy: CameraEnergy,
}

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum LookError {
    #[error("{field} must be a colour like #1a2b3c, got {value:?}")]
    BadColour { field: &'static str, value: String },
}

impl CodedLook {
    /// Refuses a colour that is not `#rrggbb`. The style module embeds the
    /// colours as text, so this is also what keeps markup out of it.
    pub fn validate(&self) -> Result<(), LookError> {
        for (field, value) in [
            ("background", &self.palette.background),
            ("primary", &self.palette.primary),
            ("accent", &self.palette.accent),
            ("text", &self.palette.text),
        ] {
            let ok = value.len() == 7
                && value.starts_with('#')
                && value[1..].chars().all(|c| c.is_ascii_hexdigit());
            if !ok {
                return Err(LookError::BadColour {
                    field,
                    value: value.clone(),
                });
            }
        }
        Ok(())
    }
}

/// A named starting point for a Niche's Look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preset {
    /// The name the Operator sees.
    pub name: &'static str,
    pub look: CodedLook,
}

fn preset(
    name: &'static str,
    [background, primary, accent, text]: [&str; 4],
    font: Font,
    style: BackgroundStyle,
    energy: CameraEnergy,
) -> Preset {
    Preset {
        name,
        look: CodedLook {
            palette: Palette {
                background: background.into(),
                primary: primary.into(),
                accent: accent.into(),
                text: text.into(),
            },
            font,
            background: style,
            energy,
        },
    }
}

/// The presets, in the order the Niche editor lists them. The first is the
/// default.
pub fn presets() -> Vec<Preset> {
    use BackgroundStyle::*;
    use CameraEnergy::*;
    vec![
        preset(
            "Malam Tosca",
            ["#0a1020", "#2dd4bf", "#fb923c", "#ffffff"],
            Font::Inter,
            Gradient,
            Sedang,
        ),
        preset(
            "Neon Kota",
            ["#0b0614", "#22d3ee", "#f472b6", "#f5f3ff"],
            Font::Montserrat,
            Grid,
            Dinamis,
        ),
        preset(
            "Fajar Hangat",
            ["#1c1210", "#fb923c", "#fde68a", "#fff7ed"],
            Font::Poppins,
            Particles,
            Sedang,
        ),
        preset(
            "Kabut Hutan",
            ["#0c1a14", "#4ade80", "#a3e635", "#f0fdf4"],
            Font::PlayfairDisplay,
            Fog,
            Tenang,
        ),
        preset(
            "Kertas Tinta",
            ["#f5f1e8", "#1e3a8a", "#dc2626", "#111827"],
            Font::PlayfairDisplay,
            Solid,
            Tenang,
        ),
        preset(
            "Terminal",
            ["#06130c", "#34d399", "#fbbf24", "#d1fae5"],
            Font::JetbrainsMono,
            Grid,
            Sedang,
        ),
    ]
}

/// The style module of `look`: a JS module that exports it as `look`. The
/// kit's `stage(look, ...)` reads it (`fontFamily` is the CSS name of `font`). The same Look always gives the same
/// bytes, so Scenes of one Production share one module.
///
/// `look` must have passed [`CodedLook::validate`] (colours are embedded as
/// text).
pub fn style_module(look: &CodedLook) -> String {
    let mut value = serde_json::to_value(look).expect("a Look serialises");
    value["fontFamily"] = look.font.family().into();
    let json = serde_json::to_string_pretty(&value).expect("a Look serialises");
    format!(
        "// The Coded Look of this Production, generated by the app. Do not edit.\n\
         export const look = Object.freeze({json});\n\
         export default look;\n"
    )
}
