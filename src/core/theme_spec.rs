use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::core::result::{ReasonCode, YaswitchError};
use crate::palette::generator::{Rgb, contrast, mix_until_contrast, to_hex};
use crate::wallpaper::manager::validate_wallpaper_path;

/// A theme is a palette plus a wallpaper. Which apps it reaches is decided by
/// the compiled-in registry, not by the theme.
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ThemeSpec {
    pub schema_version: u8,
    pub theme_name: String,
    pub palette: Palette,
    pub wallpaper: WallpaperSpec,
}

impl ThemeSpec {
    /// Every key a registry template may reference: the 16 palette colors plus
    /// the resolved wallpaper. `theme_root` anchors the relative wallpaper path.
    #[must_use]
    pub fn render_context(&self, theme_root: &Path) -> HashMap<String, String> {
        let mut context = self.palette.context();
        let wallpaper = theme_root.join(&self.wallpaper.path);
        let wallpaper = wallpaper.to_string_lossy();
        context.insert(
            "wallpaper_path_sway".to_string(),
            quote_for_sway_config(&wallpaper),
        );
        context.insert("wallpaper_path".to_string(), wallpaper.to_string());
        context.insert(
            "wallpaper_mode".to_string(),
            self.wallpaper.mode.as_str().to_string(),
        );
        context
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Palette {
    pub base00: String,
    pub base01: String,
    pub base02: String,
    pub base03: String,
    pub base04: String,
    pub base05: String,
    pub base06: String,
    pub base07: String,
    pub base08: String,
    pub base09: String,
    #[serde(rename = "base0A")]
    pub base0a: String,
    #[serde(rename = "base0B")]
    pub base0b: String,
    #[serde(rename = "base0C")]
    pub base0c: String,
    #[serde(rename = "base0D")]
    pub base0d: String,
    #[serde(rename = "base0E")]
    pub base0e: String,
    #[serde(rename = "base0F")]
    pub base0f: String,
}

impl Palette {
    /// Template keys: `base00`..`base0F` as `#rrggbb`, `base00_hex`.. without
    /// the `#`, and `variant` (`dark` or `light`).
    ///
    /// Many schemes have slots that cannot be read as text, so there are also:
    /// - `dim`: base03, moved towards base05 until it can be read on base00
    /// - `bright`: base07, or base05 where base07 is not readable on base00
    /// - `on_base08`, `on_base0A`: base00 or base05, whichever reads better on it
    #[must_use]
    pub fn context(&self) -> HashMap<String, String> {
        let variant = if self.is_dark() { "dark" } else { "light" };
        let mut context = HashMap::from([("variant".to_string(), variant.to_string())]);
        for (key, value) in [
            ("base00", &self.base00),
            ("base01", &self.base01),
            ("base02", &self.base02),
            ("base03", &self.base03),
            ("base04", &self.base04),
            ("base05", &self.base05),
            ("base06", &self.base06),
            ("base07", &self.base07),
            ("base08", &self.base08),
            ("base09", &self.base09),
            ("base0A", &self.base0a),
            ("base0B", &self.base0b),
            ("base0C", &self.base0c),
            ("base0D", &self.base0d),
            ("base0E", &self.base0e),
            ("base0F", &self.base0f),
        ] {
            // The spec accepts colours with or without the leading `#`.
            let hex = value.trim_start_matches('#');
            context.insert(key.to_string(), format!("#{hex}"));
            context.insert(format!("{key}_hex"), hex.to_string());
        }

        let (base00, base05) = (rgb(&self.base00), rgb(&self.base05));
        let bright = if contrast(rgb(&self.base07), base00) >= 4.5 {
            rgb(&self.base07)
        } else {
            base05
        };
        let on = |accent: &str| {
            let accent = rgb(accent);
            if contrast(base00, accent) >= contrast(base05, accent) {
                base00
            } else {
                base05
            }
        };
        for (key, color) in [
            (
                "dim",
                mix_until_contrast(rgb(&self.base03), base05, base00, 3.5),
            ),
            ("bright", bright),
            ("on_base08", on(&self.base08)),
            ("on_base0A", on(&self.base0a)),
        ] {
            let hex = to_hex(color).to_lowercase();
            context.insert(format!("{key}_hex"), hex[1..].to_string());
            context.insert(key.to_string(), hex);
        }
        context
    }

    /// Whether the background is dark, by the perceived brightness of base00.
    #[must_use]
    pub fn is_dark(&self) -> bool {
        let rgb = u32::from_str_radix(self.base00.trim_start_matches('#'), 16).unwrap_or(0);
        let (r, g, b) = (rgb >> 16 & 0xff, rgb >> 8 & 0xff, rgb & 0xff);
        299 * r + 587 * g + 114 * b < 128_000
    }
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WallpaperSpec {
    pub path: String,
    pub mode: WallpaperMode,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperMode {
    Fit,
    Fill,
    Center,
}

impl WallpaperMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            WallpaperMode::Fit => "fit",
            WallpaperMode::Fill => "fill",
            WallpaperMode::Center => "center",
        }
    }
}

/// Quote a path for `output * bg <path>` in a sway config.
///
/// sway expands the path with wordexp(3), so an unquoted `$(...)` would run as
/// a command. Characters special to wordexp are escaped first, then the result
/// is escaped again for sway's own string parsing. The empty quotes after `$`
/// keep sway from seeing the name of one of its variables.
fn quote_for_sway_config(path: &str) -> String {
    let mut quoted = String::from("\"");
    for ch in path.chars() {
        match ch {
            '$' => quoted.push_str("\\\\$''"),
            '"' | '\\' => quoted.extend(["\\\\\\", ch.encode_utf8(&mut [0; 4])]),
            _ if ch.is_ascii() && !ch.is_ascii_alphanumeric() && !"/._-".contains(ch) => {
                quoted.push_str("\\\\");
                quoted.push(ch);
            }
            _ => quoted.push(ch),
        }
    }
    quoted.push('"');
    quoted
}

/// Load a theme and make sure its wallpaper can be used.
pub fn load_applicable_theme(dir: impl AsRef<Path>) -> Result<ThemeSpec, YaswitchError> {
    let dir = dir.as_ref();
    let spec = load_theme_spec_from_dir(dir)?;
    validate_wallpaper_path(&dir.join(&spec.wallpaper.path))?;
    Ok(spec)
}

pub fn load_theme_spec_from_dir(dir: impl AsRef<Path>) -> Result<ThemeSpec, YaswitchError> {
    let dir = dir.as_ref();
    let yaml_path = dir.join("theme.yaml");
    let json_path = dir.join("theme.json");

    let (path, format) = match (yaml_path.exists(), json_path.exists()) {
        (true, false) => (yaml_path, ThemeFormat::Yaml),
        (false, true) => (json_path, ThemeFormat::Json),
        (true, true) => {
            return Err(YaswitchError::new(
                ReasonCode::ThemeSchemaInvalid,
                "expected exactly one of theme.yaml or theme.json",
            ));
        }
        (false, false) => {
            return Err(YaswitchError::new(
                ReasonCode::ThemeSchemaInvalid,
                "missing theme.yaml or theme.json",
            ));
        }
    };

    let content = fs::read_to_string(&path).map_err(|error| {
        YaswitchError::new(
            ReasonCode::ThemeSchemaInvalid,
            format!("failed to read {}: {}", path.display(), error),
        )
    })?;

    let parse_error = |error: String| {
        let hint = if error.contains("targets") {
            "\n  hint: `targets` was removed in schema 1; yaswitch now themes every app it \
             detects. Delete the `targets:` block."
        } else {
            ""
        };
        YaswitchError::new(
            ReasonCode::ThemeSchemaInvalid,
            format!("failed to parse {}: {error}{hint}", path.display()),
        )
    };

    let spec: ThemeSpec = match format {
        ThemeFormat::Yaml => {
            serde_yaml::from_str(&content).map_err(|error| parse_error(error.to_string()))?
        }
        ThemeFormat::Json => {
            serde_json::from_str(&content).map_err(|error| parse_error(error.to_string()))?
        }
    };

    validate_theme_spec(&spec)
        .map_err(|message| YaswitchError::new(ReasonCode::ThemeSchemaInvalid, message))?;
    Ok(spec)
}

pub fn validate_theme_spec(spec: &ThemeSpec) -> Result<(), String> {
    if spec.schema_version != 1 {
        return Err("schema_version must be 1".to_string());
    }
    if spec.theme_name.trim().is_empty() {
        return Err("theme_name must not be empty".to_string());
    }
    if spec.wallpaper.path.trim().is_empty() {
        return Err("wallpaper.path must not be empty".to_string());
    }
    validate_hex_palette(&spec.palette)?;
    Ok(())
}

fn validate_hex_palette(palette: &Palette) -> Result<(), String> {
    let values = [
        &palette.base00,
        &palette.base01,
        &palette.base02,
        &palette.base03,
        &palette.base04,
        &palette.base05,
        &palette.base06,
        &palette.base07,
        &palette.base08,
        &palette.base09,
        &palette.base0a,
        &palette.base0b,
        &palette.base0c,
        &palette.base0d,
        &palette.base0e,
        &palette.base0f,
    ];

    for value in values {
        if !is_hex_color(value) {
            return Err(format!("invalid palette color {value}"));
        }
    }

    Ok(())
}

/// Black for anything that is not a validated colour.
fn rgb(value: &str) -> Rgb {
    let value = u32::from_str_radix(value.trim_start_matches('#'), 16).unwrap_or(0);
    [16, 8, 0].map(|shift| (value >> shift & 0xff) as f32 / 255.0)
}

fn is_hex_color(value: &str) -> bool {
    let value = value.strip_prefix('#').unwrap_or(value);
    if value.len() != 6 {
        return false;
    }
    value.chars().all(|ch| ch.is_ascii_hexdigit())
}

enum ThemeFormat {
    Yaml,
    Json,
}
