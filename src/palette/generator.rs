use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::core::result::{ReasonCode, YaswitchError};
use crate::wallpaper::manager::validate_wallpaper_bytes;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedPalette {
    pub wallpaper_hash: String,
    pub colors: Vec<String>,
}

pub fn generate_palette_from_wallpaper(path: &Path) -> Result<GeneratedPalette, YaswitchError> {
    validate_wallpaper_bytes(path)?;

    let bytes = fs::read(path).map_err(|error| {
        YaswitchError::new(
            ReasonCode::WallpaperDecodeFailed,
            format!("failed reading wallpaper {}: {error}", path.display()),
        )
    })?;

    generate_palette_from_bytes(&bytes, path)
}

/// `path` only names the picture in error messages.
pub fn generate_palette_from_bytes(
    bytes: &[u8],
    path: &Path,
) -> Result<GeneratedPalette, YaswitchError> {
    let image = image::load_from_memory(bytes).map_err(|error| match error {
        image::ImageError::Unsupported(_) => YaswitchError::new(
            ReasonCode::WallpaperUnsupportedFormat,
            format!(
                "{} is not a PNG, JPEG or WebP image; convert it to one of those first",
                path.display()
            ),
        ),
        error => YaswitchError::new(
            ReasonCode::WallpaperDecodeFailed,
            format!("failed decoding wallpaper {}: {error}", path.display()),
        ),
    })?;

    Ok(GeneratedPalette {
        wallpaper_hash: stable_hash_bytes(bytes),
        colors: palette_from_image(&image.to_rgb8()),
    })
}

pub fn palette_cache_key(path: &Path, settings: &str) -> Result<String, YaswitchError> {
    let bytes = fs::read(path).map_err(|error| {
        YaswitchError::new(
            ReasonCode::PaletteCacheIoFailed,
            format!(
                "failed reading wallpaper for cache key {}: {error}",
                path.display()
            ),
        )
    })?;

    Ok(stable_hash_with_settings(&bytes, settings.as_bytes()))
}

pub fn write_palette_cache(
    cache_dir: &Path,
    key: &str,
    palette: &GeneratedPalette,
) -> Result<PathBuf, YaswitchError> {
    fs::create_dir_all(cache_dir).map_err(|error| {
        YaswitchError::new(
            ReasonCode::PaletteCacheIoFailed,
            format!(
                "failed creating palette cache directory {}: {error}",
                cache_dir.display()
            ),
        )
    })?;

    let cache_file = cache_dir.join(format!("{key}.json"));
    let payload = serde_json::to_string_pretty(palette).map_err(|error| {
        YaswitchError::new(
            ReasonCode::PaletteCacheIoFailed,
            format!("failed serializing palette cache payload: {error}"),
        )
    })?;

    fs::write(&cache_file, payload).map_err(|error| {
        YaswitchError::new(
            ReasonCode::PaletteCacheIoFailed,
            format!(
                "failed writing palette cache {}: {error}",
                cache_file.display()
            ),
        )
    })?;

    Ok(cache_file)
}

pub(crate) type Rgb = [f32; 3]; // channels in 0.0..=1.0

/// Hue base16 expects for base08..base0E (red, orange, yellow, green, cyan, blue, magenta) and how
/// far the wallpaper may pull it. The pulls are small enough that neighbours never meet.
const ACCENT_HUES: [(f32, f32); 7] = [
    (0.0, 5.0),
    (30.0, 5.0),
    (55.0, 5.0),
    (120.0, 25.0),
    (180.0, 5.0),
    (215.0, 10.0),
    (290.0, 20.0),
];
/// Lightness ramp for base00..base07, from background to brightest foreground.
const RAMP: [f32; 8] = [0.0, 0.08, 0.16, 0.32, 0.55, 0.75, 0.88, 1.0];

/// Average luma above which a picture counts as clearly light and gets a light theme.
const LIGHT_PICTURE: f32 = 0.65;

/// Builds a base16 palette from the image's dominant colours: light for a clearly light picture,
/// dark for everything else.
#[must_use]
pub fn palette_from_image(image: &image::RgbImage) -> Vec<String> {
    let (w, h) = image.dimensions();
    let small = if w == 0 || h == 0 {
        image::RgbImage::new(0, 0)
    } else {
        image::imageops::thumbnail(image, w.min(96), h.min(96))
    };
    let dominant = dominant_colors(&small, 12);
    let total: f32 = small
        .pixels()
        .map(|pixel| luma(pixel.0.map(|v| f32::from(v) / 255.0)))
        .sum();
    let light = total > LIGHT_PICTURE * small.pixels().len() as f32;

    let by_luma = |a: &&Rgb, b: &&Rgb| luma(**a).total_cmp(&luma(**b));
    let darkest = dominant.iter().min_by(by_luma).copied().unwrap_or([0.5; 3]);
    let lightest = dominant.iter().max_by(by_luma).copied().unwrap_or([0.5; 3]);
    // Only tint these two: a fully saturated background or text colour is unreadable.
    let (background, foreground) = if light {
        (
            lighten_to(limit_saturation(lightest, 0.15), 0.93),
            darken_to(limit_saturation(darkest, 0.6), 0.10),
        )
    } else {
        (
            darken_to(limit_saturation(darkest, 0.6), 0.10),
            lighten_to(limit_saturation(lightest, 0.15), 0.85),
        )
    };
    // Darkened accents look alike sooner, so on a light background they need more colour and
    // stay closer to their own hue.
    let (away, min_s, brown_v, follow) = if light {
        ([0.0; 3], 0.8, 0.40, 0.5)
    } else {
        ([1.0; 3], 0.5, 0.62, 1.0)
    };

    let accents: Vec<Rgb> = dominant
        .iter()
        .copied()
        .filter(|c| saturation(*c) > 0.25 && max3(*c) > 0.15) // near-black has no visible hue
        .collect();
    let (mean_s, mean_v) = if accents.is_empty() {
        (0.55, 0.85)
    } else {
        let n = accents.len() as f32;
        (
            accents.iter().map(|c| saturation(*c)).sum::<f32>() / n,
            accents.iter().map(|c| max3(*c)).sum::<f32>() / n,
        )
    };

    let ramp = RAMP.iter().map(|t| mix(background, foreground, *t));
    let accent_slots = ACCENT_HUES.iter().map(|&(target, pull)| {
        // Follow the wallpaper's own colour near this hue; invent one only if it has none.
        let (h, s, v) = accents
            .iter()
            .map(|c| (hue_offset(hue(*c), target), saturation(*c), max3(*c)))
            .filter(|(offset, ..)| offset.abs() <= 30.0)
            .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
            .map_or((target, mean_s, mean_v), |(offset, s, v)| {
                (target + offset.clamp(-pull, pull) * follow, s, v)
            });
        let color = hsv_to_rgb(h, s.clamp(min_s, 0.9), v.clamp(0.75, 0.95));
        mix_until_contrast(color, away, background, 4.5)
    });
    let brown = mix_until_contrast(hsv_to_rgb(22.0, 0.65, brown_v), away, background, 3.0);

    ramp.chain(accent_slots)
        .chain([brown])
        .map(to_hex)
        .collect()
}

/// Most common colours, coarsely bucketed (4 bits per channel) and with near-duplicates merged.
fn dominant_colors(small: &image::RgbImage, limit: usize) -> Vec<Rgb> {
    let mut bins = vec![[0u32; 4]; 4096];
    for pixel in small.pixels() {
        let [r, g, b] = pixel.0;
        let bin = &mut bins
            [(usize::from(r >> 4) << 8) | (usize::from(g >> 4) << 4) | usize::from(b >> 4)];
        bin[0] += u32::from(r);
        bin[1] += u32::from(g);
        bin[2] += u32::from(b);
        bin[3] += 1;
    }

    let mut ranked: Vec<(u32, Rgb)> = bins
        .iter()
        .filter(|bin| bin[3] > 0)
        .map(|bin| {
            let n = bin[3] as f32 * 255.0;
            (
                bin[3],
                [bin[0] as f32 / n, bin[1] as f32 / n, bin[2] as f32 / n],
            )
        })
        .collect();
    ranked.sort_by_key(|entry| std::cmp::Reverse(entry.0)); // stable: ties keep bin order, so output is deterministic

    let mut dominant: Vec<Rgb> = Vec::with_capacity(limit);
    for (_, color) in ranked {
        if dominant.len() == limit {
            break;
        }
        if dominant.iter().all(|d| distance(*d, color) > 0.12) {
            dominant.push(color);
        }
    }
    dominant
}

fn luma(c: Rgb) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Mixes towards black just enough to reach `max_luma`. Luma is linear in RGB, so t is exact.
fn darken_to(c: Rgb, max_luma: f32) -> Rgb {
    let l = luma(c);
    if l <= max_luma {
        c
    } else {
        mix(c, [0.0; 3], 1.0 - max_luma / l)
    }
}

/// Mixes towards white just enough to reach `min_luma`.
fn lighten_to(c: Rgb, min_luma: f32) -> Rgb {
    let l = luma(c);
    if l >= min_luma {
        c
    } else {
        mix(c, [1.0; 3], (min_luma - l) / (1.0 - l))
    }
}

/// Mixes `c` towards `target` in small steps until it reaches this WCAG contrast on `background`.
pub(crate) fn mix_until_contrast(c: Rgb, target: Rgb, background: Rgb, ratio: f32) -> Rgb {
    (0..=50)
        .map(|step| mix(c, target, step as f32 / 50.0))
        .find(|mixed| contrast(*mixed, background) >= ratio)
        .unwrap_or(target)
}

pub(crate) fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (relative_luminance(a), relative_luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn relative_luminance(c: Rgb) -> f32 {
    luma(c.map(|v| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }))
}

fn limit_saturation(c: Rgb, max: f32) -> Rgb {
    hsv_to_rgb(hue(c), saturation(c).min(max), max3(c))
}

fn distance(a: Rgb, b: Rgb) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn max3(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2])
}

fn saturation(c: Rgb) -> f32 {
    let max = max3(c);
    if max == 0.0 {
        0.0
    } else {
        (max - c[0].min(c[1]).min(c[2])) / max
    }
}

fn hue(c: Rgb) -> f32 {
    let [r, g, b] = c;
    let max = max3(c);
    let delta = max - r.min(g).min(b);
    if delta == 0.0 {
        return 0.0;
    }
    let h = if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    h * 60.0
}

/// Signed shortest way round the hue circle from `target` to `h`, in -180.0..180.0.
fn hue_offset(h: f32, target: f32) -> f32 {
    (h - target + 180.0).rem_euclid(360.0) - 180.0
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Rgb {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match (h.rem_euclid(360.0) / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [r + v - c, g + v - c, b + v - c]
}

pub(crate) fn to_hex(c: Rgb) -> String {
    let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn stable_hash_bytes(bytes: &[u8]) -> String {
    stable_hash_with_settings(bytes, b"")
}

fn stable_hash_with_settings(bytes: &[u8], settings: &[u8]) -> String {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes.iter().chain(settings.iter()) {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3_u64);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(hex: &str) -> Rgb {
        [1, 3, 5].map(|i| f32::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0)
    }

    fn split(left: [u8; 3], right: [u8; 3]) -> image::RgbImage {
        image::RgbImage::from_fn(64, 36, |x, _| image::Rgb(if x < 32 { left } else { right }))
    }

    #[test]
    fn palette_follows_the_wallpaper() {
        let colors = palette_from_image(&split([20, 30, 70], [230, 120, 30]));
        assert_eq!(colors.len(), 16);
        assert!(luma(rgb(&colors[0])) <= 0.101, "base00 must be dark");
        assert!(luma(rgb(&colors[7])) >= 0.849, "base07 must be light");
        assert_eq!(
            colors[9], "#E6781E",
            "the orange slot uses the wallpaper's orange as-is"
        );
        let blue = rgb(&colors[13]);
        assert!(blue[2] > blue[0], "the blue slot comes from the navy half");
    }

    #[test]
    fn grey_wallpaper_still_gets_readable_distinct_accents() {
        let colors = palette_from_image(&split([128, 128, 128], [128, 128, 128]));
        let accents = &colors[8..];
        assert!(accents.iter().all(|c| luma(rgb(c)) >= 0.349));
        let mut unique = accents.to_vec();
        unique.sort();
        unique.dedup();
        assert!(unique.len() >= 6, "{accents:?}");
    }

    #[test]
    fn different_wallpapers_give_different_palettes() {
        assert_ne!(
            palette_from_image(&split([20, 30, 70], [230, 120, 30])),
            palette_from_image(&split([10, 60, 20], [180, 200, 90]))
        );
    }

    #[test]
    fn only_a_clearly_light_picture_gives_a_light_palette() {
        let is_light = |left, right| {
            let colors = palette_from_image(&split(left, right));
            luma(rgb(&colors[0])) > luma(rgb(&colors[5]))
        };
        assert!(is_light([250, 245, 235], [190, 215, 240]));
        assert!(!is_light([128, 128, 128], [160, 160, 160]));
        assert!(!is_light([10, 10, 10], [255, 255, 255]));
    }

    #[test]
    fn empty_image_does_not_panic() {
        assert_eq!(palette_from_image(&image::RgbImage::new(0, 0)).len(), 16);
    }
}
