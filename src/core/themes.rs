use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::core::cycle::{CycleState, list_theme_dirs};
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
    let active = if state_file.exists() {
        std::fs::read_to_string(state_file)
            .ok()
            .and_then(|text| serde_json::from_str::<CycleState>(&text).ok())
            .map(|state| state.last_theme)
    } else {
        None
    };
    list_theme_dirs(root)?
        .into_iter()
        .map(|path| {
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
                active: active.as_deref() == Some(path.to_string_lossy().as_ref()),
                path,
                wallpaper,
                palette: spec.palette,
            })
        })
        .collect()
}
