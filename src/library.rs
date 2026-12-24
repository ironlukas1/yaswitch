//! Puts themes into the user's themes directory: the starter set, and new ones made from a picture.

use std::fs;
use std::path::{Path, PathBuf};

use crate::core::result::{ReasonCode, YaswitchError};
use crate::palette::generator::generate_palette_from_bytes;

pub struct StarterTheme {
    pub slug: &'static str,
    pub manifest: &'static str,
    pub wallpaper: &'static [u8],
}

macro_rules! starter_themes {
    ($($slug:literal),* $(,)?) => {
        &[$(StarterTheme {
            slug: $slug,
            manifest: include_str!(concat!("../themes/", $slug, "/theme.yaml")),
            wallpaper: include_bytes!(concat!("../themes/", $slug, "/wallpaper.jpg")),
        }),*]
    };
}

pub const STARTER_THEMES: &[StarterTheme] = starter_themes![
    "catppuccin-latte",
    "catppuccin-mocha",
    "everforest",
    "gruvbox-dark",
    "kanagawa",
    "nord",
    "rose-pine",
    "tokyo-night",
];

/// Returns every starter slug and whether it was installed now (`false`: something was already there).
pub fn install_starter_themes(
    themes_root: &Path,
) -> Result<Vec<(&'static str, bool)>, YaswitchError> {
    STARTER_THEMES
        .iter()
        .map(|theme| {
            let missing = !is_taken(&themes_root.join(theme.slug));
            if missing {
                write_theme_dir(
                    themes_root,
                    theme.slug,
                    ("wallpaper.jpg", theme.wallpaper),
                    theme.manifest,
                )?;
            }
            Ok((theme.slug, missing))
        })
        .collect()
}

/// Creates a theme from a picture and returns its directory. `name` defaults to the file name.
pub fn create_theme_from_wallpaper(
    themes_root: &Path,
    wallpaper: &Path,
    name: Option<&str>,
) -> Result<PathBuf, YaswitchError> {
    let name = match name {
        Some(name) => name.to_string(),
        None => wallpaper
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
    };
    // Pickers show one theme per line, so line breaks and control characters become spaces.
    let name = name
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let slug = slugify(&name);
    if slug.is_empty() {
        return Err(YaswitchError::new(
            ReasonCode::PlannerInvalidTarget,
            format!("theme name '{name}' needs at least one letter or digit; set one with --name"),
        ));
    }

    let target = themes_root.join(&slug);
    if is_taken(&target) {
        return Err(YaswitchError::new(
            ReasonCode::PlannerInvalidTarget,
            format!("{} already exists; choose another --name", target.display()),
        ));
    }

    let bytes = fs::read(wallpaper).map_err(|error| {
        YaswitchError::new(
            ReasonCode::WallpaperPathMissing,
            format!("failed reading wallpaper {}: {error}", wallpaper.display()),
        )
    })?;
    let palette = generate_palette_from_bytes(&bytes, wallpaper)?;
    // Named after the content: a wrong extension on the original would confuse other programs.
    let file_name = match image::guess_format(&bytes) {
        Ok(image::ImageFormat::Png) => "wallpaper.png",
        Ok(image::ImageFormat::WebP) => "wallpaper.webp",
        _ => "wallpaper.jpg",
    };

    let quoted_name = serde_yaml::to_string(&name)
        .map_err(|error| YaswitchError::new(ReasonCode::ThemeSchemaInvalid, error.to_string()))?;
    let colors: String = palette
        .colors
        .iter()
        .enumerate()
        .map(|(slot, color)| format!("  base{slot:02X}: \"{color}\"\n"))
        .collect();
    let manifest = format!(
        "schema_version: 1\ntheme_name: {}\npalette:\n{colors}wallpaper:\n  path: \"{file_name}\"\n  mode: fill\n",
        quoted_name.trim_end()
    );

    write_theme_dir(themes_root, &slug, (file_name, &bytes), &manifest)?;
    Ok(target)
}

/// Letters and digits joined by single dashes, so never a separator, a dot or an empty segment.
fn slugify(name: &str) -> String {
    let short: String = name.to_lowercase().chars().take(48).collect();
    short
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Unlike `Path::exists`, also true for a dangling symlink.
fn is_taken(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Builds the theme beside its final place and renames it in, so a failure never leaves half a theme.
fn write_theme_dir(
    themes_root: &Path,
    slug: &str,
    (wallpaper_name, wallpaper): (&str, &[u8]),
    manifest: &str,
) -> Result<(), YaswitchError> {
    let target = themes_root.join(slug);
    let staging = themes_root.join(format!(".{slug}.{}", std::process::id()));

    let written = fs::create_dir_all(themes_root)
        .and_then(|()| fs::create_dir(&staging))
        .and_then(|()| {
            fs::write(staging.join(wallpaper_name), wallpaper)
                .and_then(|()| fs::write(staging.join("theme.yaml"), manifest))
                .and_then(|()| fs::rename(&staging, &target))
                .inspect_err(|_| {
                    let _ = fs::remove_dir_all(&staging);
                })
        });
    written.map_err(|error| {
        YaswitchError::new(
            ReasonCode::TransactionIoFailed,
            format!("failed writing theme {}: {error}", target.display()),
        )
    })
}
