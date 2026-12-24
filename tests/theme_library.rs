//! The starter themes, `install-themes` and `new`, all inside a sandbox `--root`.

#[path = "support/sandbox.rs"]
mod sandbox;

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use sandbox::SandboxHome;
use yaswitch::core::theme_spec::load_theme_spec_from_dir;
use yaswitch::library::STARTER_THEMES;

const PICTURE: &str = "tests/fixtures/wallpapers/sample-a.png";

fn yaswitch(home: &SandboxHome, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yaswitch"))
        .args(args)
        .arg("--root")
        .arg(&home.root)
        .env_remove("SWAYSOCK")
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .expect("expected yaswitch to run")
}

fn themes_dir(home: &SandboxHome) -> PathBuf {
    home.config_root().join("yaswitch/themes")
}

fn entries(home: &SandboxHome) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(themes_dir(home))
        .map(|dir| {
            dir.map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

#[test]
fn every_theme_in_the_repo_is_embedded_valid_and_has_a_large_wallpaper() {
    let mut in_repo: Vec<String> = fs::read_dir("themes")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    in_repo.sort();
    let embedded: Vec<&str> = STARTER_THEMES.iter().map(|theme| theme.slug).collect();
    assert_eq!(in_repo, embedded);

    let credits = fs::read_to_string("themes/README.md").unwrap();
    for theme in STARTER_THEMES {
        let dir = PathBuf::from("themes").join(theme.slug);
        let spec = load_theme_spec_from_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", theme.slug));
        let (width, height) = image::image_dimensions(dir.join(&spec.wallpaper.path)).unwrap();
        assert!(width >= 1920 && height >= 1080, "{}", theme.slug);
        assert!(credits.contains(&spec.theme_name), "{}", theme.slug);
    }
}

#[test]
fn install_themes_is_idempotent_and_never_touches_existing_themes() {
    let home = SandboxHome::new("install-themes");
    let mine = themes_dir(&home).join("nord");
    fs::create_dir_all(&mine).unwrap();
    fs::write(mine.join("theme.yaml"), "my own edit").unwrap();
    let dangling = themes_dir(&home).join("kanagawa");
    std::os::unix::fs::symlink("/nonexistent/yaswitch", &dangling).unwrap();

    let first = yaswitch(&home, &["install-themes"]);
    assert!(first.status.success(), "{}", stderr(&first));
    let slugs: Vec<&str> = STARTER_THEMES.iter().map(|theme| theme.slug).collect();
    assert_eq!(entries(&home), slugs, "no staging leftovers");
    for slug in &slugs {
        if !["nord", "kanagawa"].contains(slug) {
            load_theme_spec_from_dir(themes_dir(&home).join(slug)).unwrap();
        }
    }

    let edited = themes_dir(&home).join("everforest/theme.yaml");
    fs::write(&edited, "edited later").unwrap();
    let second = yaswitch(&home, &["install-themes"]);
    assert!(second.status.success(), "{}", stderr(&second));
    assert!(!String::from_utf8_lossy(&second.stdout).contains("installed"));
    assert_eq!(fs::read_to_string(&edited).unwrap(), "edited later");
    assert_eq!(
        fs::read_to_string(mine.join("theme.yaml")).unwrap(),
        "my own edit"
    );
    assert_eq!(fs::read_dir(&mine).unwrap().count(), 1);
    assert!(dangling.is_symlink());
}

#[test]
fn an_installed_theme_can_be_applied() {
    let home = SandboxHome::with_apps("install-apply", &["kitty"]);
    assert!(yaswitch(&home, &["install-themes"]).status.success());
    let theme = themes_dir(&home).join("tokyo-night");
    let output = yaswitch(
        &home,
        &["apply", "--theme", &theme.to_string_lossy(), "--no-reload"],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(home.read("kitty/yaswitch.conf").contains("#1A1B26"));
}

#[test]
fn new_copies_the_picture_and_refuses_to_overwrite() {
    let home = SandboxHome::new("new-basic");
    let args = ["new", "--wallpaper", PICTURE];
    let output = yaswitch(&home, &args);
    assert!(output.status.success(), "{}", stderr(&output));

    let theme = themes_dir(&home).join("sample-a");
    let spec = load_theme_spec_from_dir(&theme).unwrap();
    assert_eq!(spec.theme_name, "sample-a");
    assert_eq!(
        fs::read(theme.join(&spec.wallpaper.path)).unwrap(),
        fs::read(PICTURE).unwrap()
    );

    fs::write(theme.join("theme.yaml"), "edited").unwrap();
    let again = yaswitch(&home, &args);
    assert!(!again.status.success());
    assert!(
        stderr(&again).contains("already exists"),
        "{}",
        stderr(&again)
    );
    assert_eq!(
        fs::read_to_string(theme.join("theme.yaml")).unwrap(),
        "edited"
    );
}

#[test]
fn new_survives_hostile_names() {
    let cases = [
        ("../../escape", "escape", "../../escape"),
        ("/etc/passwd", "etc-passwd", "/etc/passwd"),
        (
            "He said: \"hi\" # 'yo'",
            "he-said-hi-yo",
            "He said: \"hi\" # 'yo'",
        ),
        ("Žltá noc 夜", "žltá-noc-夜", "Žltá noc 夜"),
        ("true", "true", "true"),
        ("123", "123", "123"),
        ("- [a, b]: {c}", "a-b-c", "- [a, b]: {c}"),
        (
            "x\ntheme_name: evil\u{2028}\u{1b}[31m",
            "x-theme-name-evil-31m",
            "x theme_name: evil [31m",
        ),
        (
            "back\\slash \u{feff}\u{ffff}",
            "back-slash",
            "back\\slash \u{feff}\u{ffff}",
        ),
        ("--name-looking", "name-looking", "--name-looking"),
    ];
    let home = SandboxHome::new("new-hostile");
    for (name, slug, shown) in cases {
        let output = yaswitch(&home, &["new", "--wallpaper", PICTURE, "--name", name]);
        assert!(output.status.success(), "{name:?}: {}", stderr(&output));
        let spec = load_theme_spec_from_dir(themes_dir(&home).join(slug))
            .unwrap_or_else(|error| panic!("{name:?}: {error}"));
        assert_eq!(spec.theme_name, shown);
    }
    assert_eq!(entries(&home).len(), cases.len());

    let long = "夜".repeat(300);
    let output = yaswitch(&home, &["new", "--wallpaper", PICTURE, "--name", &long]);
    assert!(output.status.success(), "{}", stderr(&output));

    let before = entries(&home);
    for name in ["", "..", "/", "🎨"] {
        let output = yaswitch(&home, &["new", "--wallpaper", PICTURE, "--name", name]);
        assert!(!output.status.success(), "{name:?}");
        assert!(stderr(&output).contains("letter or digit"), "{name:?}");
    }
    assert_eq!(entries(&home), before);
}

#[test]
fn new_rejects_pictures_it_cannot_read_and_leaves_nothing_behind() {
    let home = SandboxHome::new("new-bad-picture");
    let picture = |name: &str, bytes: &[u8]| {
        let path = home.root.join(name);
        fs::write(&path, bytes).unwrap();
        path.to_string_lossy().to_string()
    };
    let cases = [
        (
            picture("a.gif", b"GIF89a\x01\0\x01\0\0\0\0;"),
            "PNG, JPEG or WebP",
        ),
        (picture("b.svg", b"<svg/>"), "PNG, JPEG or WebP"),
        (picture("c.bmp", b"BM\0\0\0\0\0\0\0\0"), "PNG, JPEG or WebP"),
        (picture("d.png", b""), "PNG, JPEG or WebP"),
        (picture("e.png", b"\x89PNG\r\n\x1a\ncut"), "failed decoding"),
        (
            home.root.join("none.png").to_string_lossy().to_string(),
            "failed reading",
        ),
    ];
    for (path, message) in &cases {
        let output = yaswitch(&home, &["new", "--wallpaper", path]);
        assert!(!output.status.success(), "{path}");
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
    }
    assert!(entries(&home).is_empty());
}
