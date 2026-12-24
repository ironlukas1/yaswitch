use std::fs;
use std::path::Path;

use yaswitch::core::result::ReasonCode;
use yaswitch::wallpaper::manager::validate_wallpaper_path;

#[test]
fn supported_images_are_accepted() {
    validate_wallpaper_path(Path::new("tests/fixtures/wallpapers/sample-a.png"))
        .expect("expected sample wallpaper to be valid");
}

#[test]
fn unusable_wallpapers_are_rejected() {
    let root = std::env::temp_dir().join(format!("yaswitch-wallpaper-{}", std::process::id()));
    fs::create_dir_all(root.join("dir.png")).expect("expected test dir");
    fs::write(root.join("empty.png"), "").expect("expected write");
    fs::write(root.join("notes.txt"), "x").expect("expected write");
    fs::write(root.join("a\nexec evil.png"), "x").expect("expected write");

    let code = |name: &str| {
        validate_wallpaper_path(&root.join(name))
            .expect_err("expected a rejection")
            .code()
    };
    for name in ["missing.png", "dir.png", "empty.png", "a\nexec evil.png"] {
        assert_eq!(code(name), ReasonCode::WallpaperPathMissing, "{name:?}");
    }
    assert_eq!(code("notes.txt"), ReasonCode::WallpaperUnsupportedFormat);

    fs::remove_dir_all(&root).expect("expected cleanup");
}
