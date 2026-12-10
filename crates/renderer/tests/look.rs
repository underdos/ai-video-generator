//! The Coded Look and its style module (#77): what the Operator picks once
//! per Niche, and the one module every Scene of a Production imports.

use renderer::look::{
    BackgroundStyle, CameraEnergy, CodedLook, Font, LookError, Palette, presets, style_module,
};

fn midnight() -> CodedLook {
    CodedLook {
        palette: Palette {
            background: "#0a1020".into(),
            primary: "#2dd4bf".into(),
            accent: "#fb923c".into(),
            text: "#ffffff".into(),
        },
        font: Font::Inter,
        background: BackgroundStyle::Gradient,
        energy: CameraEnergy::Sedang,
    }
}

#[test]
fn there_are_four_to_six_presets_each_a_valid_look_with_its_own_name() {
    let all = presets();
    assert!((4..=6).contains(&all.len()), "{} presets", all.len());
    let mut names: Vec<&str> = all.iter().map(|p| p.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all.len(), "preset names are unique");
    for preset in &all {
        preset.look.validate().unwrap();
    }
}

#[test]
fn the_presets_differ_in_look_not_only_in_name() {
    let all = presets();
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            assert_ne!(a.look, b.look, "{} and {}", a.name, b.name);
        }
    }
}

#[test]
fn a_colour_must_be_a_six_digit_hex() {
    for bad in ["red", "#fff", "0a1020", "#0a102", "#0a10200", "#gg1020", ""] {
        let mut look = midnight();
        look.palette.primary = bad.into();
        assert!(
            matches!(look.validate(), Err(LookError::BadColour { .. })),
            "{bad:?} should be refused"
        );
    }
    midnight().validate().unwrap();
}

#[test]
fn a_look_round_trips_through_json_with_lowercase_names() {
    let json = serde_json::to_value(midnight()).unwrap();
    assert_eq!(json["font"], "inter");
    assert_eq!(json["background"], "gradient");
    assert_eq!(json["energy"], "sedang");
    let back: CodedLook = serde_json::from_value(json).unwrap();
    assert_eq!(back, midnight());
}

#[test]
fn the_style_module_is_the_same_for_the_same_look_and_different_for_another() {
    let a = style_module(&midnight());
    assert_eq!(a, style_module(&midnight()));
    let mut other = midnight();
    other.palette.accent = "#ec4899".into();
    assert_ne!(a, style_module(&other));
    let mut slower = midnight();
    slower.energy = CameraEnergy::Tenang;
    assert_ne!(a, style_module(&slower));
}

#[test]
fn the_style_module_exports_the_look_for_the_kit() {
    let module = style_module(&midnight());
    assert!(module.contains("export const look"), "{module}");
    for needle in [
        "#0a1020", "#2dd4bf", "#fb923c", "#ffffff", "Inter", "gradient", "sedang",
    ] {
        assert!(module.contains(needle), "{needle} missing from {module}");
    }
}

#[test]
fn a_look_cannot_put_markup_into_the_style_module() {
    let mut look = midnight();
    look.palette.text = "#ffffff\"; alert(1); \"".into();
    assert!(look.validate().is_err());
}
