//! The Scene Kit and its templates (#77), through the renderer: every
//! template, in every preset Look, renders clean in a real Chromium.

mod common;

use std::path::PathBuf;

use common::{Scratch, fixture, max_luma, renderer};
use renderer::RenderRequest;
use renderer::lint::lint;
use renderer::look::{
    BackgroundStyle, CameraEnergy, CodedLook, Font, Palette, presets, style_module,
};
use renderer::templates::{
    CameraMove, Character, FigureKind, KitPart, SceneFill, Template, scene_html,
};

fn fill(template: Template) -> SceneFill {
    SceneFill {
        blocks: vec![
            "3 kebiasaan kecil".into(),
            "bangun pagi".into(),
            "hasil besar".into(),
        ],
        camera: CameraMove::Orbit,
        parts: match template {
            Template::TitleCard => vec![],
            Template::Keywords => vec![KitPart::Shapes, KitPart::Particles, KitPart::Rings],
            Template::Figure => vec![KitPart::Figure],
        },
        duration: 2.0,
        character: (template == Template::Figure).then(|| Character {
            kind: FigureKind::Figure,
            name: "Budi".into(),
            color: "#f59e0b".into(),
        }),
    }
}

/// A Scene folder like a Production's: the Scene and its style module.
fn write_scene(look: &CodedLook, html: &str) -> (Scratch, PathBuf) {
    let dir = Scratch::new();
    std::fs::write(dir.path("style.js"), style_module(look)).unwrap();
    std::fs::write(dir.path("scene.html"), html).unwrap();
    let scene = dir.path("scene.html");
    (dir, scene)
}

#[tokio::test]
async fn every_template_renders_clean_in_every_preset_look() {
    let renderer = renderer();
    for preset in presets() {
        for template in Template::ALL {
            let html = scene_html(template, &fill(template), &preset.look);
            let findings = lint(&html);
            assert!(
                findings.is_empty(),
                "{template:?} in {}: {findings:?}",
                preset.name
            );
            let (_dir, scene) = write_scene(&preset.look, &html);
            let samples = renderer
                .samples(&RenderRequest::new(scene, 320, 180))
                .await
                .unwrap_or_else(|e| panic!("{template:?} in {}: {e}", preset.name));
            assert_eq!(
                samples.report,
                renderer::PageReport::default(),
                "{template:?} in {}",
                preset.name
            );
            // The Scene moves: the frames at 25% and 75% differ.
            assert_ne!(samples.frames[0].jpeg, samples.frames[2].jpeg);
        }
    }
}

fn solid_dark_look() -> CodedLook {
    CodedLook {
        palette: Palette {
            background: "#000000".into(),
            primary: "#1d4ed8".into(),
            accent: "#7c2d12".into(),
            text: "#ffffff".into(),
        },
        font: Font::Inter,
        background: BackgroundStyle::Solid,
        energy: CameraEnergy::Dinamis,
    }
}

#[tokio::test]
async fn a_title_card_is_deterministic_and_keeps_its_words_above_the_bottom_28_percent() {
    let look = solid_dark_look();
    let mut card = fill(Template::TitleCard);
    // The longest block the contract allows: six words, in portrait.
    card.blocks = vec!["enam kata dalam satu blok judul".into()];
    card.duration = 3.0;
    let html = scene_html(Template::TitleCard, &card, &look);
    let (_dir, scene) = write_scene(&look, &html);
    let request = RenderRequest::new(scene, 360, 640);
    let first = renderer().samples(&request).await.unwrap();
    let second = renderer().samples(&request).await.unwrap();
    for (a, b) in first.frames.iter().zip(&second.frames) {
        assert_eq!(a.jpeg, b.jpeg, "frame at {:?} differs between runs", a.at);
    }
    // At 50% the words are fully shown: white in the top 72%, nothing but
    // the dark scene in the bottom 28% where Captions go.
    let middle = &first.frames[1].jpeg;
    assert!(
        max_luma(middle, 0.28, false) > 230,
        "the words are on screen"
    );
    let bottom = max_luma(middle, 0.28, true);
    assert!(
        bottom < 160,
        "something bright in the Caption area: luma {bottom}"
    );
}

#[tokio::test]
async fn the_bottom_check_does_catch_words_in_the_caption_area() {
    let samples = renderer()
        .samples(&RenderRequest::new(
            fixture("words_at_bottom.html"),
            360,
            640,
        ))
        .await
        .unwrap();
    assert!(max_luma(&samples.frames[1].jpeg, 0.28, true) > 230);
}

#[test]
fn scenes_of_one_look_import_the_same_style_module() {
    let look = solid_dark_look();
    let a = scene_html(Template::TitleCard, &fill(Template::TitleCard), &look);
    let b = scene_html(Template::Keywords, &fill(Template::Keywords), &look);
    for html in [&a, &b] {
        assert!(html.contains(r#""style": "./style.js""#), "{html}");
        assert!(html.contains("from 'style'"), "{html}");
    }
    // The module a Look produces does not depend on the Scene.
    assert_eq!(style_module(&look), style_module(&look.clone()));
}

#[test]
fn a_block_has_at_most_six_words_and_cannot_break_out_of_the_script() {
    let mut card = fill(Template::TitleCard);
    card.blocks = vec![
        "satu dua tiga empat lima enam tujuh delapan".into(),
        "</script><script>alert(1)</script>".into(),
    ];
    let html = scene_html(Template::TitleCard, &card, &solid_dark_look());
    assert!(!html.contains("tujuh"), "{html}");
    assert!(!html.contains("<script>alert"), "{html}");
    assert!(lint(&html).is_empty());
}
