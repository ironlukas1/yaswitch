use std::io::Write;
use std::process::{Command, Stdio};

use crate::core::result::{ReasonCode, YaswitchError};
use crate::core::themes::ThemeSummary;

/// Show the themes in a dmenu-style launcher. `None` means the user cancelled.
pub fn pick_theme<'a>(
    themes: &'a [ThemeSummary],
    launcher: Option<&str>,
) -> Result<Option<&'a ThemeSummary>, YaswitchError> {
    let launcher = launcher.unwrap_or("fuzzel");
    // Both print the selected row's index, so duplicate names stay distinct.
    let args: &[&str] = match launcher {
        "fuzzel" => &["--dmenu", "--index", "--prompt", "Theme: "],
        "rofi" => &["-dmenu", "-format", "i", "-show-icons", "-p", "Theme"],
        other => {
            return Err(failure(format!(
                "unknown launcher '{other}', expected fuzzel or rofi"
            )));
        }
    };

    let mut child = Command::new(launcher)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| failure(format!("failed to start {launcher}: {error}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        // A launcher closed early breaks the pipe; its exit status decides.
        let _ = stdin.write_all(&launcher_rows(themes));
    }

    let output = child
        .wait_with_output()
        .map_err(|error| failure(format!("{launcher} failed: {error}")))?;
    if !output.status.success() {
        return Ok(None);
    }

    Ok(String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<usize>()
        .ok()
        .and_then(|index| themes.get(index)))
}

fn failure(message: String) -> YaswitchError {
    YaswitchError::new(ReasonCode::PlannerInvalidTarget, message)
}

fn launcher_rows(themes: &[ThemeSummary]) -> Vec<u8> {
    let mut rows = Vec::new();
    for theme in themes {
        let marker = if theme.active { "●" } else { "○" };
        let name = theme.name.replace(['\n', '\0'], " ");
        rows.extend_from_slice(
            format!("{marker} {name}\0icon\x1f{}\n", theme.wallpaper.display()).as_bytes(),
        );
    }
    rows
}
