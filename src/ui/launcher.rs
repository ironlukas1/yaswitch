use std::fs::{self, File, TryLockError};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use crate::core::result::{ReasonCode, YaswitchError};
use crate::core::themes::ThemeSummary;

const PICKER_QML: &str = include_str!("picker.qml");

/// A second press this soon is impatience, not a wish to close the overlay.
const OPENING: Duration = Duration::from_secs(1);

/// Launchers in order of preference.
const LAUNCHERS: [&str; 3] = ["quickshell", "fuzzel", "rofi"];

/// Show the themes in a visual picker. `None` means the user cancelled.
pub fn pick_theme<'a>(
    themes: &'a [ThemeSummary],
    launcher: Option<&str>,
    cache_dir: &Path,
) -> Result<Option<&'a ThemeSummary>, YaswitchError> {
    let choice = match select_launcher(launcher, is_on_path)? {
        "quickshell" => pick_with_quickshell(themes, &cache_dir.join("picker"))?,
        menu => pick_with_menu(themes, menu)?,
    };

    choice
        .map(|index| {
            index
                .trim()
                .parse::<usize>()
                .ok()
                .and_then(|index| themes.get(index))
                .ok_or_else(|| failure(format!("picker returned an invalid choice '{index}'")))
        })
        .transpose()
}

/// Best effort: a picker started from a keybinding has no visible stderr.
pub fn notify(summary: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args(["--app-name=yaswitch", "--", summary, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn select_launcher(
    forced: Option<&str>,
    available: impl Fn(&str) -> bool,
) -> Result<&'static str, YaswitchError> {
    match forced {
        Some(name) => LAUNCHERS
            .into_iter()
            .find(|launcher| *launcher == name)
            .ok_or_else(|| {
                failure(format!(
                    "unknown launcher '{name}', expected quickshell, fuzzel or rofi"
                ))
            }),
        None => LAUNCHERS
            .into_iter()
            .find(|launcher| available(launcher))
            .ok_or_else(|| {
                failure("no theme picker found, install quickshell, fuzzel or rofi".to_string())
            }),
    }
}

fn is_on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

fn pick_with_quickshell(
    themes: &[ThemeSummary],
    dir: &Path,
) -> Result<Option<String>, YaswitchError> {
    let io_failure = |error: std::io::Error| {
        failure(format!(
            "failed to prepare picker in {}: {error}",
            dir.display()
        ))
    };
    let qml = dir.join("picker.qml");
    let result = dir.join("result");
    let themes_file = dir.join("themes.json");

    fs::create_dir_all(dir).map_err(io_failure)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(io_failure)?;
    let lock = File::create(dir.join("lock")).map_err(io_failure)?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            let opened = fs::metadata(&themes_file).and_then(|file| file.modified());
            if opened.is_ok_and(|time| time.elapsed().is_ok_and(|age| age < OPENING)) {
                return Ok(None);
            }
            // Already open, so the shortcut closes it.
            let _ = Command::new("quickshell")
                .args(["ipc", "--path"])
                .arg(&qml)
                .args(["call", "picker", "cancel"])
                .env_remove("QS_CONFIG_NAME")
                .env_remove("QS_MANIFEST")
                .output();
            return Ok(None);
        }
        Err(TryLockError::Error(error)) => return Err(io_failure(error)),
    }

    let entries: Vec<_> = themes
        .iter()
        .map(|theme| {
            serde_json::json!({
                "name": theme.name,
                "active": theme.active,
                "wallpaper": theme.wallpaper.to_string_lossy(),
                // Unlike the spec's own values, these always start with `#`.
                "palette": theme.palette.context(),
            })
        })
        .collect();
    let json = serde_json::Value::from(entries).to_string();
    fs::write(&qml, PICKER_QML).map_err(io_failure)?;
    fs::write(&themes_file, json).map_err(io_failure)?;
    // Emptied first so an old choice cannot be mistaken for this one.
    fs::write(&result, "").map_err(io_failure)?;

    let output = Command::new("quickshell")
        .args(["--no-color", "--path"])
        .arg(&qml)
        .env("YASWITCH_PICKER_DIR", dir)
        .env("YASWITCH_PICKER_PID", std::process::id().to_string())
        // A default config chosen for the user's own shell conflicts with --path.
        .env_remove("QS_CONFIG_NAME")
        .env_remove("QS_MANIFEST")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| failure(format!("failed to start quickshell: {error}")))?;

    match fs::read_to_string(&result).map_err(io_failure)?.as_str() {
        "" => Err(crashed("quickshell", &output)),
        "cancel" => Ok(None),
        index => Ok(Some(index.to_string())),
    }
}

fn pick_with_menu(
    themes: &[ThemeSummary],
    launcher: &str,
) -> Result<Option<String>, YaswitchError> {
    // Both print the selected row's index, so duplicate names stay distinct.
    let args: &[&str] = if launcher == "fuzzel" {
        &[
            "--dmenu",
            "--index",
            "--only-match",
            "--log-level",
            "error",
            "--prompt",
            "Theme: ",
        ]
    } else {
        &[
            "-dmenu",
            "-format",
            "i",
            "-no-custom",
            "-show-icons",
            "-p",
            "Theme",
        ]
    };

    let mut child = Command::new(launcher)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| failure(format!("failed to start {launcher}: {error}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        // A launcher closed early breaks the pipe; its exit status decides.
        let _ = stdin.write_all(&launcher_rows(themes, launcher));
    }

    let output = child
        .wait_with_output()
        .map_err(|error| failure(format!("{launcher} failed: {error}")))?;
    if output.status.success() {
        return Ok(Some(
            String::from_utf8_lossy(&output.stdout).trim().to_string(),
        ));
    }

    // Both exit 1 when dismissed by a focus loss or, for rofi, a plain cancel, but
    // also on a startup error. Only an error explains itself, apart from the
    // warnings rofi prints for wallpapers it cannot load.
    let explained = String::from_utf8_lossy(&output.stderr)
        .lines()
        .any(|line| !line.trim().is_empty() && !line.contains("IconFetcher"));
    let cancelled = match output.status.code() {
        Some(1) => !explained,
        Some(2) => launcher == "fuzzel",
        _ => false,
    };
    if cancelled {
        Ok(None)
    } else {
        Err(crashed(launcher, &output))
    }
}

fn crashed(launcher: &str, output: &Output) -> YaswitchError {
    // Quickshell logs its errors to stdout, the others to stderr.
    let log = [output.stdout.as_slice(), output.stderr.as_slice()].concat();
    let log = String::from_utf8_lossy(&log);
    // Quickshell always reports what it launched, which would bury the error.
    let lines: Vec<&str> = log
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with("INFO"))
        .collect();
    let tail = lines[lines.len().saturating_sub(5)..].join("\n");
    failure(format!(
        "{launcher} closed without a choice ({}): {tail}",
        output.status
    ))
}

fn failure(message: String) -> YaswitchError {
    YaswitchError::new(ReasonCode::PlannerInvalidTarget, message)
}

fn launcher_rows(themes: &[ThemeSummary], launcher: &str) -> Vec<u8> {
    let mut rows = Vec::new();
    for theme in themes {
        let marker = if theme.active { "●" } else { "○" };
        let name = theme.name.replace(['\n', '\0'], " ");
        rows.extend_from_slice(format!("{marker} {name}").as_bytes());

        let icon = theme.wallpaper.to_string_lossy();
        // fuzzel only draws PNG and SVG; a line break would split the row.
        let drawable = launcher != "fuzzel"
            || theme.wallpaper.extension().is_some_and(|extension| {
                extension.eq_ignore_ascii_case("png") || extension.eq_ignore_ascii_case("svg")
            });
        if drawable && !icon.contains('\n') {
            rows.extend_from_slice(format!("\0icon\x1f{icon}").as_bytes());
        }
        rows.push(b'\n');
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::select_launcher;

    #[test]
    fn launcher_preference_and_override() {
        let pick = |forced, installed: &[&str]| {
            select_launcher(forced, |name| installed.contains(&name)).ok()
        };

        assert_eq!(
            pick(None, &["rofi", "fuzzel", "quickshell"]),
            Some("quickshell")
        );
        assert_eq!(pick(None, &["rofi", "fuzzel"]), Some("fuzzel"));
        assert_eq!(pick(None, &["rofi"]), Some("rofi"));
        assert_eq!(pick(None, &[]), None);
        assert_eq!(pick(Some("rofi"), &["quickshell"]), Some("rofi"));
        assert_eq!(pick(Some("dmenu"), &["quickshell"]), None);
    }
}
