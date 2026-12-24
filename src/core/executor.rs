use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::apps::registry::{AppSpec, Bootstrap, Reload, is_login_home};
use crate::core::cycle::{CYCLE_SHORTCUT, cycle_state_json};
use crate::core::diff::unified_diff;
use crate::core::paths::ensure_path_within_allowed_roots;
use crate::core::planner::{ActionType, PlannerOptions, PreflightPlan, selected_apps};
use crate::core::report::{ApplyReport, build_report_from_plan};
use crate::core::result::{ReasonCode, YaswitchError};
use crate::core::template_engine::{
    CommentStyle, has_managed_block, inject_managed_block, read_config_key, render_template,
    set_config_key,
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
        let before = read_existing(&path)?;

        writes.push(PendingWrite {
            app_id: app.id.to_string(),
            path,
            before,
            after,
        });
    }

    Ok(writes)
}

/// A file's current text, empty when it does not exist. Any other failure is an
/// error: treating an unreadable config as empty would overwrite it.
fn read_existing(path: &Path) -> Result<String, YaswitchError> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(YaswitchError::new(
            ReasonCode::TransactionIoFailed,
            format!(
                "cannot read {}, so it will not be overwritten: {error}",
                path.display()
            ),
        )),
    }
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
        let before = read_existing(&path)?;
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

/// The sway keybinding include. It goes through a transaction like any config,
/// so a copy the user has edited is backed up first.
pub fn plan_shortcut_write(config_dir: &Path) -> Result<PendingWrite, YaswitchError> {
    let path = config_dir.join("shortcuts/sway-cycle.conf");
    Ok(PendingWrite {
        app_id: "sway".to_string(),
        before: read_existing(&path)?,
        path,
        after: CYCLE_SHORTCUT.to_string(),
    })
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
        // The app may not have written its config yet, or not this key.
        Bootstrap::SetKey { key, .. } if read_config_key(before, key).is_none() => {
            let gap = if before.is_empty() || before.ends_with('\n') {
                ""
            } else {
                "\n"
            };
            Ok(format!("{before}{gap}{key} = {text}\n"))
        }
        Bootstrap::SetKey { key, .. } => set_config_key(before, key, &text),
    }
}

/// Commit a set of pending writes inside one transaction, rolling every file
/// back if any single write fails. Backups of the originals are kept.
pub fn commit_writes(
    writes: &[PendingWrite],
    state_root: &Path,
    allowed_roots: &[PathBuf],
    home: &Path,
) -> Result<usize, YaswitchError> {
    in_transaction(state_root, true, |tx| {
        write_all(tx, writes, allowed_roots, home)
    })
}

fn in_transaction<T>(
    state_root: &Path,
    keep_backups: bool,
    work: impl FnOnce(&mut Transaction) -> Result<T, YaswitchError>,
) -> Result<T, YaswitchError> {
    let mut tx = Transaction::begin(state_root)?;
    let result = work(&mut tx).and_then(|value| tx.commit(keep_backups).map(|()| value));

    result.map_err(|error| match tx.rollback() {
        Ok(()) => error,
        Err(rollback) => YaswitchError::new(
            error.code(),
            format!("{}; rollback also failed: {rollback}", error.message()),
        ),
    })
}

fn write_all(
    tx: &mut Transaction,
    writes: &[PendingWrite],
    allowed_roots: &[PathBuf],
    home: &Path,
) -> Result<usize, YaswitchError> {
    let mut written = 0;

    for write in writes {
        if write.is_noop() {
            continue;
        }

        let path = ensure_path_within_allowed_roots(&write.path, allowed_roots, home)?;
        let current = read_existing(&path)?;
        // Two apps can share one file through symlinks.
        if current == write.after {
            continue;
        }
        if current != write.before {
            return Err(YaswitchError::new(
                ReasonCode::TransactionIoFailed,
                format!(
                    "{} changed while yaswitch was running; try again",
                    path.display()
                ),
            ));
        }

        tx.write_file_atomic(&path, &write.after)?;
        written += 1;
    }

    Ok(written)
}

/// Apply a plan and record its theme as the active one.
pub fn execute_plan(
    plan: &PreflightPlan,
    options: &PlannerOptions,
    state_root: &Path,
    allowed_roots: &[PathBuf],
) -> Result<ApplyReport, YaswitchError> {
    if options.dry_run {
        return Ok(build_report_from_plan(plan, "planned"));
    }

    // Everything here is regenerated output, so backups are only worth keeping
    // until the commit. Planning happens under the lock so that a queued apply
    // compares against what the previous one wrote.
    in_transaction(state_root, false, |tx| {
        let writes = plan_writes(plan, options)?;
        write_all(tx, &writes, allowed_roots, &options.home)?;
        tx.write_file_atomic(
            &state_root.join("cycle_state.json"),
            &cycle_state_json(Path::new(&options.theme_dir))?,
        )
    })?;

    let mut report = build_report_from_plan(plan, "applied");
    report.mark_written();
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
                signal_processes(process, signal, &options.home)
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            }
            Reload::Command(argv) => {
                if !is_own_home(&options.home) {
                    report.mark_reload_skipped(&action.id, "this run is for another home");
                    continue;
                }
                run_bounded(Command::new(argv[0]).args(&argv[1..]))
            }
            Reload::SwayIpc => {
                if !sway_belongs_to(&options.home) {
                    report.mark_reload_skipped(&action.id, "no running sway for this home");
                    continue;
                }
                replay_sway_directives(&app.payload_path(options.config_root.as_path()))
            }
            Reload::ColorScheme => set_color_scheme(&options.theme_dir),
            Reload::Manual(_) => continue,
        };

        match outcome {
            Ok(()) => report.mark_reloaded(&action.id),
            Err(detail) => report.mark_reload_failed(&action.id, app.id, &detail),
        }
    }
}

fn set_color_scheme(theme_dir: &str) -> Result<(), String> {
    let spec = load_theme_spec_from_dir(theme_dir).map_err(|error| error.to_string())?;
    let scheme = if spec.palette.is_dark() {
        "prefer-dark"
    } else {
        "prefer-light"
    };
    run_bounded(Command::new("gsettings").args([
        "set",
        "org.gnome.desktop.interface",
        "color-scheme",
        scheme,
    ]))
}

/// How long one reload helper may take. A wedged compositor must not leave the
/// apply hanging behind a keybinding.
const RELOAD_TIMEOUT: Duration = Duration::from_secs(2);

/// Run a helper to completion, killing it at the timeout. Its stdout is dropped
/// so that it cannot corrupt a `--json` report.
fn run_bounded(command: &mut Command) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().to_string();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|error| format!("cannot run {program}: {error}"))?;
    let deadline = Instant::now() + RELOAD_TIMEOUT;

    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("{program} failed ({status})")),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{program} did not answer within {}s",
                    RELOAD_TIMEOUT.as_secs()
                ));
            }
            Err(error) => return Err(format!("{program}: {error}")),
        }
    }
}

fn is_own_home(home: &Path) -> bool {
    std::env::var_os("HOME").is_some_and(|value| Path::new(&value) == home)
}

/// Whether `$SWAYSOCK` leads to a sway running with this `$HOME`. The variable
/// is inherited, so a sandboxed run started from the real desktop still sees
/// the real session's socket.
fn sway_belongs_to(home: &Path) -> bool {
    let Some(socket) = std::env::var_os("SWAYSOCK").filter(|value| !value.is_empty()) else {
        return false;
    };

    // sway names its socket sway-ipc.<uid>.<pid>.sock unless told otherwise.
    let pid = Path::new(&socket)
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix("sway-ipc.")?.strip_suffix(".sock"))
        .and_then(|ids| ids.split_once('.')?.1.parse::<u32>().ok());

    match pid {
        Some(pid) => fs::read(format!("/proc/{pid}/environ"))
            .is_ok_and(|environ| environ_home_is(&environ, home)),
        None => is_own_home(home),
    }
}

/// Directives from the sway payload that are also valid runtime IPC commands.
/// `set $var` lines are deliberately excluded: sway resolves variables from its
/// loaded config, so replaying them would apply the previous theme's colours.
///
/// sway strips one level of backslashes from config lines but not from IPC
/// commands, so that level is removed here.
#[must_use]
pub fn sway_ipc_directives(payload: &str) -> Vec<String> {
    payload
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("client.") || line.starts_with("output "))
        .map(|line| {
            let mut chars = line.chars();
            std::iter::from_fn(|| match chars.next() {
                Some('\\') => chars.next(),
                other => other,
            })
            .collect()
        })
        .collect()
}

/// Push the sway payload's colours and wallpaper over `$SWAYSOCK`.
fn replay_sway_directives(payload_path: &Path) -> Result<(), String> {
    let payload = fs::read_to_string(payload_path)
        .map_err(|error| format!("cannot read {}: {error}", payload_path.display()))?;

    for directive in sway_ipc_directives(&payload) {
        run_bounded(Command::new("swaymsg").arg("--").arg(&directive))
            .map_err(|error| format!("{error} on `{directive}`"))?;
    }
    Ok(())
}

/// Signal every process of this user named `name` whose `$HOME` is `home`, and
/// report how many were signalled. Zero is not a failure: the app simply is not
/// running. One that cannot be signalled is reported after the others were.
///
/// A process that neither catches nor blocks the signal is skipped, because it
/// would be terminated. That is any app still starting up, and also Python
/// kittens and `kitty --single-instance` clients, which are all named `kitty`.
///
/// Public so the isolation guarantee can be tested directly.
pub fn signal_processes(name: &str, signal: &str, home: &Path) -> std::io::Result<usize> {
    let number = match signal {
        "USR1" => 10,
        "USR2" => 12,
        other => {
            return Err(std::io::Error::other(format!(
                "unsupported signal '{other}'"
            )));
        }
    };
    let own_uid = fs::metadata("/proc/self")?.uid().to_string();
    let mut signalled = 0;
    let mut failure = None;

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

        let Ok(status) = fs::read_to_string(path.join("status")) else {
            continue;
        };
        if status_field(&status, "Uid:") != Some(own_uid.as_str())
            || !survives_signal(&status, number)
        {
            continue;
        }

        // environ is unreadable for binaries with file capabilities, such as
        // btop. Those are taken to belong to the login home.
        let is_ours = match fs::read(path.join("environ")) {
            Ok(environ) => environ_home_is(&environ, home),
            Err(_) => is_login_home(home),
        };
        if !is_ours {
            continue;
        }

        let pid = entry.file_name();
        match run_bounded(Command::new("kill").arg(format!("-{signal}")).arg(&pid)) {
            Ok(()) => signalled += 1,
            // It exited since the scan.
            Err(_) if !path.exists() => {}
            Err(error) => failure = Some(std::io::Error::other(error)),
        }
    }

    failure.map_or(Ok(signalled), Err)
}

/// First value of a `/proc/<pid>/status` line.
fn status_field<'a>(status: &'a str, field: &str) -> Option<&'a str> {
    status
        .lines()
        .find_map(|line| line.strip_prefix(field))?
        .split_whitespace()
        .next()
}

/// Whether the process blocks, ignores or handles the signal. Kitty blocks it
/// and reads it from a signalfd.
fn survives_signal(status: &str, number: u32) -> bool {
    ["SigBlk:", "SigIgn:", "SigCgt:"].iter().any(|field| {
        status_field(status, field)
            .and_then(|mask| u64::from_str_radix(mask, 16).ok())
            .is_some_and(|mask| mask >> (number - 1) & 1 == 1)
    })
}

fn environ_home_is(environ: &[u8], home: &Path) -> bool {
    environ
        .split(|byte| *byte == 0)
        .filter_map(|entry| entry.strip_prefix(b"HOME="))
        .any(|value| Path::new(OsStr::from_bytes(value)) == home)
}
