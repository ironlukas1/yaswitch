//! Throwaway `$HOME` for tests, so nothing here can reach a real config.

// Each integration test binary uses a different subset of these helpers.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub struct SandboxHome {
    pub root: PathBuf,
}

impl SandboxHome {
    /// Create an empty sandbox home. Nothing is themed until apps are seeded.
    pub fn new(label: &str) -> Self {
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "yaswitch-test-{}-{label}-{unique}",
            std::process::id()
        ));

        if root.exists() {
            fs::remove_dir_all(&root).expect("expected stale sandbox removal");
        }
        fs::create_dir_all(root.join(".config")).expect("expected sandbox config dir");

        Self { root }
    }

    /// Create a sandbox with each named app's config directory present.
    pub fn with_apps(label: &str, apps: &[&str]) -> Self {
        let sandbox = Self::new(label);
        for app in apps {
            sandbox.seed_app(app);
        }
        sandbox
    }

    #[must_use]
    pub fn config_root(&self) -> PathBuf {
        self.root.join(".config")
    }

    #[must_use]
    pub fn state_dir(&self) -> PathBuf {
        self.root.join(".local/state/yaswitch")
    }

    #[must_use]
    pub fn app_dir(&self, app_subdir: &str) -> PathBuf {
        self.config_root().join(app_subdir)
    }

    /// Create an app's config directory plus a plausible base config, matching
    /// what `yaswitch bootstrap` expects to edit.
    pub fn seed_app(&self, app_subdir: &str) -> PathBuf {
        let dir = self.app_dir(app_subdir);
        fs::create_dir_all(&dir).expect("expected app config dir");

        let (file, content) = match app_subdir {
            "kitty" => ("kitty.conf", "font_size 12\n"),
            "waybar" => ("style.css", "#waybar { font-size: 16px; }\n"),
            "rofi" => ("config.rasi", "configuration { show-icons: true; }\n"),
            "sway" => ("config", "set $mod Mod4\n"),
            "btop" => (
                "btop.conf",
                "color_theme = \"/usr/share/btop/themes/x.theme\"\n",
            ),
            "gtk-3.0" | "gtk-4.0" => ("gtk.css", "window { padding: 0; }\n"),
            _ => return dir,
        };

        fs::write(dir.join(file), content).expect("expected app config seed");
        dir
    }

    pub fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.config_root().join(relative))
            .unwrap_or_else(|error| panic!("expected to read {relative}: {error}"))
    }

    pub fn exists(&self, relative: &str) -> bool {
        self.config_root().join(relative).exists()
    }
}

impl Drop for SandboxHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Write a valid theme whose palette is entirely `hex`, so a test can tell two
/// themes apart by looking at any generated file.
pub fn write_theme(theme_dir: &Path, name: &str, hex: &str) {
    fs::create_dir_all(theme_dir).expect("expected theme dir creation");

    let mut yaml = format!("schema_version: 1\ntheme_name: {name}\npalette:\n");
    for key in [
        "base00", "base01", "base02", "base03", "base04", "base05", "base06", "base07", "base08",
        "base09", "base0A", "base0B", "base0C", "base0D", "base0E", "base0F",
    ] {
        yaml.push_str(&format!("  {key}: \"{hex}\"\n"));
    }
    yaml.push_str("wallpaper:\n  path: \"wallpaper.png\"\n  mode: fill\n");

    fs::write(theme_dir.join("theme.yaml"), yaml).expect("expected theme yaml write");
    fs::write(theme_dir.join("wallpaper.png"), b"placeholder")
        .expect("expected wallpaper placeholder write");
}

/// Absolute path of a checked-in theme fixture.
#[must_use]
pub fn theme_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/themes")
        .join(name)
}

/// A copy of a theme fixture inside `dir`, for tests that mutate a theme.
pub fn copy_theme_fixture(name: &str, dir: &Path) -> PathBuf {
    let source = theme_fixture(name);
    let destination = dir.join("theme");
    fs::create_dir_all(&destination).expect("expected theme copy dir");

    for entry in fs::read_dir(&source).expect("expected theme fixture read") {
        let entry = entry.expect("expected theme fixture entry");
        if entry.path().is_file() {
            fs::copy(entry.path(), destination.join(entry.file_name()))
                .expect("expected theme fixture file copy");
        }
    }

    destination
}
