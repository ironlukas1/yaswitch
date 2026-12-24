use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::apps::registry::{AppSpec, Bootstrap, Reload, is_login_home};
use crate::core::diff::unified_diff;
use crate::core::paths::ensure_path_within_allowed_roots;
use crate::core::planner::{ActionType, PlannerOptions, PreflightPlan, selected_apps};
use crate::core::report::{ApplyReport, build_report_from_plan};
use crate::core::result::{ReasonCode, YaswitchError};
use crate::core::template_engine::{
    CommentStyle, has_managed_block, inject_managed_block, render_template, set_config_key,
};
use crate::core::theme_spec::load_theme_spec_from_dir;
use crate::core::transaction::Transaction;

/// A file change apply intends to make, resolved but not yet written.
pub struct PendingWrite {
    pub app_id: String,
    pub path: PathBuf,
    pub before: String,
    pub after: String,
}

impl PendingWrite {
    #[must_use]
    pub fn is_noop(&self) -> bool {
        self.before == self.after
    }

    #[must_use]
    pub fn diff(&self) -> Option<String> {
        unified_diff(&self.path.to_string_lossy(), &self.before, &self.after)
    }
}

/// Resolve every payload write for a plan without touching the filesystem.
/// Both `--dry-run --diff` and the real apply path go through this, so what a
/// dry run shows is exactly what an apply does.
pub fn plan_writes(
    plan: &PreflightPlan,
    options: &PlannerOptions,
) -> Result<Vec<PendingWrite>, YaswitchError> {
    let theme_root = PathBuf::from(&options.theme_dir);
    let spec = load_theme_spec_from_dir(&theme_root)?;
    let context = spec.render_context(&theme_root);
    let config_root = options.config_root.as_path();

    let mut writes = Vec::new();
    for action in &plan.actions {
        if action.action_type != ActionType::ApplyTarget {
            continue;
        }

        let app = crate::apps::registry::find(&action.target).ok_or_else(|| {
            YaswitchError::new(
                ReasonCode::PlannerInvalidTarget,
                format!("app '{}' is not in the registry", action.target),
            )
        })?;

        let path = app.payload_path(config_root);
        let after = render_template(app.template, &context)?;
        let before = fs::read_to_string(&path).unwrap_or_default();

        writes.push(PendingWrite {
            app_id: app.id.to_string(),
            path,
            before,
            after,
        });
    }

    Ok(writes)
}

/// Resolve the one-time config edits that wire each app up to its payload file.
pub fn plan_bootstrap_writes(options: &PlannerOptions) -> Result<Vec<PendingWrite>, YaswitchError> {
    let config_root = options.config_root.as_path();
    let mut writes = Vec::new();

    for app in selected_apps(options)? {
        if !app.is_present(config_root) {
            continue;
        }

        // Create the payload first. An `@import` of a file that does not exist
        // is a hard parse error in GTK CSS, so the app would be broken between
        // bootstrap and the first apply.
        let payload_path = app.payload_path(config_root);
        if !payload_path.exists() {
            writes.push(PendingWrite {
                app_id: app.id.to_string(),
                path: payload_path,
                before: String::new(),
                after: placeholder_payload(app),
            });
        }

        let path = app.bootstrap_path(config_root);
        let before = fs::read_to_string(&path).unwrap_or_default();
        let after = bootstrap_content(app, config_root, &before)?;

        writes.push(PendingWrite {
            app_id: app.id.to_string(),
            path,
            before,
            after,
        });
    }

    Ok(writes)
}

/// A valid, colour-free stand-in so the include resolves before the first apply.
fn placeholder_payload(app: &AppSpec) -> String {
    let comment = match app.payload_comment() {
        CommentStyle::Hash => {
            "# Managed by yaswitch. Run `yaswitch apply` to fill this in.".to_string()
        }
        CommentStyle::Block => {
            "/* Managed by yaswitch. Run `yaswitch apply` to fill this in. */".to_string()
        }
        CommentStyle::Lua => {
            "-- Managed by yaswitch. Run `yaswitch apply` to fill this in.".to_string()
        }
    };
    format!("{comment}\n")
}

fn bootstrap_content(
    app: &AppSpec,
    config_root: &Path,
    before: &str,
) -> Result<String, YaswitchError> {
    let text = app.bootstrap_text(config_root);
    match app.bootstrap {
        Bootstrap::Include { comment, .. } => {
            if has_managed_block(before, comment) {
                // Already wired; rewriting keeps the block current if the
                // include line ever changes.
                inject_managed_block(before, &text, false, comment)
            } else {
                inject_managed_block(before, &text, true, comment)
            }
        }
        Bootstrap::SetKey { key, .. } => set_config_key(before, key, &text),
    }
}

/// Commit a set of pending writes inside one transaction, rolling every file
/// back if any single write fails.
pub fn commit_writes(
    writes: &[PendingWrite],
    state_root: &Path,
    allowed_roots: &[PathBuf],
) -> Result<usize, YaswitchError> {
    let mut tx = Transaction::begin(state_root)?;
    let mut written = 0;

    for write in writes {
        if write.is_noop() {
            continue;
        }

        if let Err(error) = ensure_path_within_allowed_roots(&write.path, allowed_roots) {
            tx.rollback()?;
            return Err(error);
        }

        if let Err(error) = tx.write_file_atomic(&write.path, &write.after) {
            tx.rollback()?;
            return Err(error);
        }
        written += 1;
    }

    tx.commit()?;
    Ok(written)
}

pub fn execute_plan(
    plan: &PreflightPlan,
    options: &PlannerOptions,
    state_root: &Path,
    allowed_roots: &[PathBuf],
) -> Result<ApplyReport, YaswitchError> {
    if options.dry_run {
        return Ok(build_report_from_plan(plan, "planned"));
    }

    let writes = plan_writes(plan, options)?;
    commit_writes(&writes, state_root, allowed_roots)?;

    let mut report = build_report_from_plan(plan, "applied");
    run_reloads(plan, options, &mut report);
    Ok(report)
}

/// Run the reload step for every app that supports it. A reload failure never
/// fails the apply: the files on disk are already correct and correcting a
/// running process is best effort.
fn run_reloads(plan: &PreflightPlan, options: &PlannerOptions, report: &mut ApplyReport) {
    for action in &plan.actions {
        if action.action_type != ActionType::Reload {
            continue;
        }

        let Some(app) = crate::apps::registry::find(&action.target) else {
            continue;
        };

        let outcome = match app.reload {
            Reload::Signal { process, signal } => {
                // Matching by name alone (`pkill -x waybar`) would also signal
                // the real session's instance during a sandboxed run, so only
                // processes belonging to this run's home are signalled.
                signal_processes(process, signal, &options.home).map(|_| true)
            }
            Reload::Command(argv) => Command::new(argv[0])
                .args(&argv[1..])
                .status()
                .map(|status| status.success()),
            Reload::SwayIpc => {
                let payload = app.payload_path(options.config_root.as_path());
                Ok(replay_sway_directives(&payload))
            }
            Reload::ColorScheme => set_color_scheme(&options.theme_dir),
            Reload::Manual(_) => continue,
        };

        if !matches!(outcome, Ok(true)) {
            report.mark_reload_failed(&action.id, app.id);
        }
    }
}

fn set_color_scheme(theme_dir: &str) -> std::io::Result<bool> {
    let Ok(spec) = load_theme_spec_from_dir(theme_dir) else {
        return Ok(false);
    };
    let scheme = if spec.palette.is_dark() {
        "prefer-dark"
    } else {
        "prefer-light"
    };
    Command::new("gsettings")
        .args(["set", "org.gnome.desktop.interface", "color-scheme", scheme])
        .status()
        .map(|status| status.success())
}

/// Directives from the sway payload that are also valid runtime IPC commands.
/// `set $var` lines are deliberately excluded: sway resolves variables from its
/// loaded config, so replaying them would apply the previous theme's colours.
#[must_use]
pub fn sway_ipc_directives(payload: &str) -> Vec<&str> {
    payload
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("client.") || line.starts_with("output "))
        .collect()
}

/// Push the sway payload's colours and wallpaper over `$SWAYSOCK`.
/// Returns false if any directive was rejected.
fn replay_sway_directives(payload_path: &Path) -> bool {
    let Ok(payload) = fs::read_to_string(payload_path) else {
        return false;
    };

    let directives = sway_ipc_directives(&payload);
    if directives.is_empty() {
        return false;
    }

    directives.into_iter().all(|directive| {
        Command::new("swaymsg")
            .arg("--")
            .arg(directive)
            .status()
            .is_ok_and(|status| status.success())
    })
}

/// Signal every process named `name` whose `$HOME` is `home`, and report how
/// many were signalled. Zero is not a failure: the app simply is not running.
///
/// Public so the isolation guarantee can be tested directly.
pub fn signal_processes(name: &str, signal: &str, home: &Path) -> std::io::Result<usize> {
    let mut signalled = 0;

    for entry in fs::read_dir("/proc")? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();

        if entry.file_name().to_string_lossy().parse::<u32>().is_err() {
            continue;
        }

        // /proc/<pid>/comm is truncated to 15 bytes; every process we signal
        // has a shorter name than that.
        match fs::read_to_string(path.join("comm")) {
            Ok(comm) if comm.trim() == name => {}
            _ => continue,
        }

        // environ is also unreadable for our own binaries with file
        // capabilities, such as btop. Those are taken to belong to the login
        // home; `kill` refuses for other users' processes.
        let is_ours = match fs::read(path.join("environ")) {
            Ok(environ) => environ_home_is(&environ, home),
            Err(_) => is_login_home(home),
        };
        if !is_ours {
            continue;
        }

        let pid = entry.file_name().to_string_lossy().to_string();
        if Command::new("kill")
            .arg(format!("-{signal}"))
            .arg(&pid)
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
        {
            signalled += 1;
        }
    }

    Ok(signalled)
}

fn environ_home_is(environ: &[u8], home: &Path) -> bool {
    let expected = home.as_os_str().as_encoded_bytes();
    environ
        .split(|byte| *byte == 0)
        .filter_map(|entry| entry.strip_prefix(b"HOME="))
        .any(|value| value == expected)
}
