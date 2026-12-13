use std::fs;

#[path = "support/sandbox.rs"]
mod sandbox;

use sandbox::SandboxHome;
use yaswitch::core::result::ReasonCode;
use yaswitch::core::theme_spec::load_theme_spec_from_dir;

#[test]
fn theme_spec_validation_accepts_valid_fixture() {
    let theme_dir = "tests/fixtures/themes/valid-minimal";
    let theme = load_theme_spec_from_dir(theme_dir)
        .expect("expected valid-minimal fixture to pass validation");

    assert_eq!(theme.schema_version, 1);
    assert_eq!(theme.theme_name, "Minimal");
    assert_eq!(theme.palette.base00, "#000000");
    assert_eq!(theme.wallpaper.mode.as_str(), "fill");
}

#[test]
fn theme_spec_validation_rejects_invalid_palette() {
    let theme_dir = "tests/fixtures/themes/invalid-palette";
    let error = load_theme_spec_from_dir(theme_dir)
        .expect_err("expected invalid fixture to fail validation");

    assert_eq!(error.code(), ReasonCode::ThemeSchemaInvalid);
}

#[test]
fn theme_spec_rejects_a_legacy_targets_block_with_a_hint() {
    let home = SandboxHome::new("legacy-targets");
    let theme_dir = home.root.join("legacy");
    fs::create_dir_all(&theme_dir).expect("expected legacy theme dir");

    let mut yaml = fs::read_to_string("tests/fixtures/themes/valid-minimal/theme.yaml")
        .expect("expected fixture read");
    yaml.push_str("targets:\n  kitty:\n    template: \"k.tmpl\"\n");
    fs::write(theme_dir.join("theme.yaml"), yaml).expect("expected legacy theme write");

    let error =
        load_theme_spec_from_dir(&theme_dir).expect_err("expected a legacy theme to be rejected");

    assert_eq!(error.code(), ReasonCode::ThemeSchemaInvalid);
    assert!(
        error.message().contains("hint"),
        "expected a migration hint, got: {}",
        error.message()
    );
}

#[test]
fn theme_spec_requires_a_wallpaper_path() {
    let home = SandboxHome::new("missing-wallpaper");
    let theme_dir = home.root.join("no-wallpaper");
    fs::create_dir_all(&theme_dir).expect("expected theme dir");

    let yaml = fs::read_to_string("tests/fixtures/themes/valid-minimal/theme.yaml")
        .expect("expected fixture read")
        .replace("path: \"wallpaper.png\"", "path: \"\"");
    fs::write(theme_dir.join("theme.yaml"), yaml).expect("expected theme write");

    let error =
        load_theme_spec_from_dir(&theme_dir).expect_err("expected an empty wallpaper to fail");

    assert_eq!(error.code(), ReasonCode::ThemeSchemaInvalid);
}
