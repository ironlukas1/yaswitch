use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::core::cycle::{active_theme_index, list_theme_dirs};
use crate::core::result::YaswitchError;
use crate::core::theme_spec::{Palette, load_theme_spec_from_dir};

#[derive(Debug, Serialize)]
pub struct ThemeSummary {
    pub slug: String,
    pub name: String,
    pub path: PathBuf,
    pub wallpaper: PathBuf,
    pub palette: Palette,
    pub active: bool,
}

pub fn discover_themes(root: &Path, state_file: &Path) -> Result<Vec<ThemeSummary>, YaswitchError> {
    let dirs = list_theme_dirs(root)?;
    let active = active_theme_index(state_file, &dirs);
    dirs.into_iter()
        .enumerate()
        .map(|(index, path)| {
            let spec = load_theme_spec_from_dir(&path)?;
            let wallpaper = path.join(&spec.wallpaper.path);
            let slug = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            Ok(ThemeSummary {
                slug,
                name: spec.theme_name,
                active: active == Some(index),
                path,
                wallpaper,
                palette: spec.palette,
            })
        })
        .collect()
}
