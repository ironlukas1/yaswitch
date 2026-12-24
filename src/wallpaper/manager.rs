use std::fs::{self, File};
use std::path::Path;

use crate::core::result::{ReasonCode, YaswitchError};

pub fn validate_wallpaper_path(path: &Path) -> Result<(), YaswitchError> {
    // A newline would end the config line the path is written into.
    if path.to_string_lossy().contains(char::is_control) {
        return Err(YaswitchError::new(
            ReasonCode::WallpaperPathMissing,
            format!("wallpaper path {path:?} contains control characters"),
        ));
    }

    let metadata = File::open(path)
        .and_then(|file| file.metadata())
        .map_err(|error| {
            YaswitchError::new(
                ReasonCode::WallpaperPathMissing,
                format!("cannot open wallpaper {}: {error}", path.display()),
            )
        })?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(YaswitchError::new(
            ReasonCode::WallpaperPathMissing,
            format!("wallpaper {} is not a file or is empty", path.display()),
        ));
    }

    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .ok_or_else(|| {
            YaswitchError::new(
                ReasonCode::WallpaperUnsupportedFormat,
                "wallpaper requires an image extension",
            )
        })?;

    let supported = ["png", "jpg", "jpeg", "webp", "bmp"];
    if !supported.contains(&extension.as_str()) {
        return Err(YaswitchError::new(
            ReasonCode::WallpaperUnsupportedFormat,
            format!("unsupported wallpaper extension '.{extension}'"),
        ));
    }

    Ok(())
}

pub fn validate_wallpaper_bytes(path: &Path) -> Result<(), YaswitchError> {
    let bytes = fs::read(path).map_err(|error| {
        YaswitchError::new(
            ReasonCode::WallpaperDecodeFailed,
            format!("failed reading wallpaper {}: {error}", path.display()),
        )
    })?;

    if bytes.is_empty() {
        return Err(YaswitchError::new(
            ReasonCode::WallpaperDecodeFailed,
            format!("wallpaper {} has empty content", path.display()),
        ));
    }

    Ok(())
}
