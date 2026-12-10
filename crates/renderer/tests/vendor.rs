//! The vendor bundle a Scene may load (#76).

use renderer::vendor;

#[test]
fn the_bundle_has_three_gsap_and_the_five_font_families() {
    assert!(vendor::get("three.module.min.js").unwrap().bytes.len() > 100_000);
    assert!(vendor::get("gsap.min.js").unwrap().bytes.len() > 10_000);
    let css = std::str::from_utf8(vendor::get("fonts.css").unwrap().bytes).unwrap();
    for family in [
        "Inter",
        "Poppins",
        "Montserrat",
        "Playfair Display",
        "JetBrains Mono",
    ] {
        assert!(
            css.contains(&format!("font-family: \"{family}\"")),
            "{family}"
        );
    }
}

#[test]
fn every_font_the_css_names_is_bundled() {
    let css = std::str::from_utf8(vendor::get("fonts.css").unwrap().bytes).unwrap();
    let urls: Vec<&str> = css
        .split("url(\"./")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap())
        .collect();
    assert!(urls.len() >= 7);
    for url in urls {
        let asset = vendor::get(url).unwrap_or_else(|| panic!("{url} is not bundled"));
        assert_eq!(asset.content_type, "font/woff2");
    }
}

#[test]
fn unknown_files_are_not_served() {
    assert!(vendor::get("../Cargo.toml").is_none());
    assert!(vendor::get("fonts/comic-sans.woff2").is_none());
}
