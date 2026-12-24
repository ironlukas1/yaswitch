use std::path::{Path, PathBuf};

use crate::core::result::{ReasonCode, YaswitchError};
use crate::core::theme_spec::load_applicable_theme;

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct CycleState {
    pub last_theme: String,
}

/// Every theme that can be applied. A broken one is reported and left out, so it
/// cannot take the others down with it.
pub fn list_theme_dirs(themes_root: &Path) -> Result<Vec<PathBuf>, YaswitchError> {
    let entries = std::fs::read_dir(themes_root).map_err(|error| {
        YaswitchError::new(
            ReasonCode::ThemeCycleNoThemes,
            format!("failed to read {}: {error}", themes_root.display()),
        )
    })?;

    let mut themes = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .filter(|path| match load_applicable_theme(path) {
            Ok(_) => true,
            Err(error) => {
                eprintln!("warning: skipping theme {}: {error}", path.display());
                false
            }
        })
        .collect::<Vec<_>>();

    themes.sort();
    Ok(themes)
}

/// Position of the last applied theme, if it is still installed.
#[must_use]
pub fn active_theme_index(state_file: &Path, themes: &[PathBuf]) -> Option<usize> {
    let content = std::fs::read(state_file).ok()?;
    let state: CycleState = serde_json::from_slice(&content).ok()?;
    let last = Path::new(&state.last_theme);

    themes.iter().position(|path| path == last).or_else(|| {
        // `apply --theme` may have named the same directory another way.
        let last = last.canonicalize().ok()?;
        themes
            .iter()
            .position(|path| path.canonicalize().is_ok_and(|path| path == last))
    })
}

/// Content of the state file that names `selected_theme` as the active one.
pub fn cycle_state_json(selected_theme: &Path) -> Result<String, YaswitchError> {
    serde_json::to_string_pretty(&CycleState {
        last_theme: selected_theme.to_string_lossy().to_string(),
    })
    .map_err(|error| {
        YaswitchError::new(
            ReasonCode::ThemeCycleStateIoFailed,
            format!("failed serializing cycle state: {error}"),
        )
    })
}

pub const CYCLE_SHORTCUT: &str = r#"# yaswitch generated shortcut
# Include this from your sway config: include ~/.config/yaswitch/shortcuts/sway-cycle.conf
bindsym --no-repeat Mod4+Shift+t exec yaswitch pick
"#;
