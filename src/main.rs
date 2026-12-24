#![deny(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use yaswitch::apps::registry;
use yaswitch::core::cycle::{active_theme_index, list_theme_dirs};
use yaswitch::core::executor::{
    PendingWrite, commit_writes, execute_plan, plan_bootstrap_writes, plan_shortcut_write,
    plan_writes,
};
use yaswitch::core::paths::{RuntimePaths, resolve_runtime_paths_with_root};
use yaswitch::core::planner::{ActionStatus, ActionType, PlannerOptions, build_preflight_plan};
use yaswitch::core::report::report_to_json;
use yaswitch::core::result::{ReasonCode, YaswitchError};
use yaswitch::core::themes::discover_themes;
use yaswitch::core::transaction::{Transaction, lock_cycle};
use yaswitch::library::{create_theme_from_wallpaper, install_starter_themes};
use yaswitch::palette::generator::generate_palette_from_wallpaper;
use yaswitch::ui::launcher::{notify, pick_theme};

const USAGE: &str = "\
yaswitch - Sway theme switcher

usage:
  yaswitch apply --theme <path> [options]   render the palette into every detected app
  yaswitch cycle [options]                  apply the next theme in ~/.config/yaswitch/themes
  yaswitch pick [options]                   choose a theme visually and apply it
  yaswitch list [--json]                    show installed themes, active one marked
  yaswitch bootstrap [options]              wire each app's config up to yaswitch (run once)
  yaswitch doctor [--json] [--root <dir>]   show resolved paths and per-app status
  yaswitch validate-theme <path>            check a theme against the schema
  yaswitch install-themes [--root <dir>]    add the starter themes, keeping any you already have
  yaswitch new --wallpaper <image> [--name <name>] [--root <dir>]
                                            make a theme from a PNG, JPEG or WebP picture
  yaswitch install-shortcut [--root <dir>]  write the sway cycle keybinding include
  yaswitch palette --wallpaper <path>       derive a palette from an image

options:
  --root <dir>    treat <dir> as $HOME; writes stay inside the sandbox
  --only <app>    limit to one app id
  --dry-run       resolve everything, write nothing
  --diff          print a unified diff of every file that would change
  --no-reload     skip the reload step
  --launcher <x>  picker to use: quickshell, fuzzel or rofi
  --json          machine-readable report
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str);
    let rest = args.get(1..).unwrap_or_default();

    let result = match command {
        Some("apply") => cmd_apply(rest),
        Some("cycle") => cmd_cycle(rest),
        Some("list") => cmd_list(rest),
        Some("pick") => cmd_pick(rest),
        Some("bootstrap") => cmd_bootstrap(rest),
        Some("doctor") => cmd_doctor(rest),
        Some("validate-theme") => cmd_validate_theme(rest),
        Some("install-shortcut") => cmd_install_shortcut(rest),
        Some("install-themes") => cmd_install_themes(rest),
        Some("new") => cmd_new(rest),
        Some("palette") => cmd_palette(rest),
        Some("--help" | "-h" | "help") | None => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Some(unknown) => {
            eprintln!("unknown command '{unknown}'\n");
            print!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(1)
        }
    }
}

#[derive(Default)]
struct Flags {
    theme: Option<String>,
    root: Option<PathBuf>,
    only: Option<String>,
    wallpaper: Option<String>,
    name: Option<String>,
    launcher: Option<String>,
    dry_run: bool,
    diff: bool,
    no_reload: bool,
    json: bool,
    positional: Vec<String>,
}

fn parse_flags(args: &[String]) -> Result<Flags, YaswitchError> {
    let mut flags = Flags::default();
    let mut iter = args.iter();

    while let Some(arg) = iter.next() {
        let mut value = |name: &str| -> Result<String, YaswitchError> {
            iter.next().cloned().ok_or_else(|| {
                YaswitchError::new(
                    ReasonCode::PlannerInvalidTarget,
                    format!("{name} requires a value"),
                )
            })
        };

        match arg.as_str() {
            "--theme" => flags.theme = Some(value("--theme")?),
            "--root" => flags.root = Some(PathBuf::from(value("--root")?)),
            "--only" => flags.only = Some(value("--only")?),
            "--wallpaper" => flags.wallpaper = Some(value("--wallpaper")?),
            "--name" => flags.name = Some(value("--name")?),
            "--launcher" => flags.launcher = Some(value("--launcher")?),
            "--dry-run" => flags.dry_run = true,
            "--diff" => flags.diff = true,
            "--no-reload" => flags.no_reload = true,
            "--json" => flags.json = true,
            other if other.starts_with('-') => {
                return Err(YaswitchError::new(
                    ReasonCode::PlannerInvalidTarget,
                    format!("unknown option '{other}'"),
                ));
            }
            other => flags.positional.push(other.to_string()),
        }
    }

    Ok(flags)
}

/// Refuse options a command would otherwise ignore: a `--dry-run` that writes or
/// a `--json` that prints something else is worse than an error.
fn refuse(command: &str, options: &[(&str, bool)]) -> Result<(), YaswitchError> {
    match options.iter().find(|(_, given)| *given) {
        Some((option, _)) => Err(YaswitchError::new(
            ReasonCode::PlannerInvalidTarget,
            format!("{command} does not support {option}"),
        )),
        None => Ok(()),
    }
}

/// `--root` must be absolute so the sandbox check has something to anchor on.
fn resolve_root(flags: &Flags) -> Result<Option<PathBuf>, YaswitchError> {
    match &flags.root {
        Some(root) if root.is_absolute() => Ok(Some(root.clone())),
        Some(root) => std::path::absolute(root).map(Some).map_err(|error| {
            YaswitchError::new(
                ReasonCode::PathNotAbsolute,
                format!("failed to resolve --root {}: {error}", root.display()),
            )
        }),
        None => Ok(None),
    }
}

fn runtime_paths_for(flags: &Flags) -> Result<RuntimePaths, YaswitchError> {
    let root = resolve_root(flags)?;
    resolve_runtime_paths_with_root(root.as_deref())
}

fn planner_options(flags: &Flags, paths: &RuntimePaths, theme_dir: String) -> PlannerOptions {
    PlannerOptions {
        theme_dir,
        config_root: paths.app_config_dir.clone(),
        only: flags.only.clone(),
        dry_run: flags.dry_run,
        no_reload: flags.no_reload,
        home: paths.home.clone(),
    }
}

fn print_diffs(writes: &[PendingWrite]) {
    let mut changed = 0;
    for write in writes {
        if let Some(diff) = write.diff() {
            println!("{diff}\n");
            changed += 1;
        }
    }

    if changed == 0 {
        println!("no changes: every file already matches this theme");
    }
}

fn cmd_apply(args: &[String]) -> Result<(), YaswitchError> {
    let flags = parse_flags(args)?;
    refuse("--diff", &[("--json", flags.diff && flags.json)])?;
    let theme_dir = flags.theme.clone().ok_or_else(|| {
        YaswitchError::new(ReasonCode::PlannerInvalidTarget, "missing --theme <path>")
    })?;

    // The path outlives this process in the sway config and the state file.
    let theme_dir = std::path::absolute(&theme_dir).map_err(|error| {
        YaswitchError::new(
            ReasonCode::PathNotAbsolute,
            format!("failed to resolve --theme {theme_dir}: {error}"),
        )
    })?;
    // Saved state is compared as text, so drop any trailing slash.
    let theme_dir: PathBuf = theme_dir.components().collect();

    let paths = runtime_paths_for(&flags)?;
    let options = planner_options(&flags, &paths, theme_dir.to_string_lossy().to_string());
    let plan = build_preflight_plan(&options)?;

    if flags.diff {
        print_diffs(&plan_writes(&plan, &options)?);
        if flags.dry_run {
            return Ok(());
        }
    }

    let report = execute_plan(&plan, &options, &paths.state_dir, &paths.allowed_roots())?;

    if flags.json {
        println!("{}", report_to_json(&report)?);
    } else {
        print_human_report(&report, &paths);
    }

    Ok(())
}

fn cmd_cycle(args: &[String]) -> Result<(), YaswitchError> {
    let flags = parse_flags(args)?;
    refuse("--diff", &[("--json", flags.diff && flags.json)])?;
    let paths = runtime_paths_for(&flags)?;

    let themes_root = paths.config_dir.join("themes");
    let themes = list_theme_dirs(&themes_root)?;
    if themes.is_empty() {
        return Err(YaswitchError::new(
            ReasonCode::ThemeCycleNoThemes,
            format!(
                "no valid themes under {}; run `yaswitch install-themes`",
                themes_root.display()
            ),
        ));
    }

    let _lock = if flags.dry_run {
        None
    } else {
        Some(lock_cycle(&paths.state_dir)?)
    };
    let state_file = paths.state_dir.join("cycle_state.json");
    let next =
        active_theme_index(&state_file, &themes).map_or(0, |index| (index + 1) % themes.len());
    let next_theme = &themes[next];

    let options = planner_options(&flags, &paths, next_theme.to_string_lossy().to_string());
    let plan = build_preflight_plan(&options)?;

    if flags.diff {
        print_diffs(&plan_writes(&plan, &options)?);
        if flags.dry_run {
            return Ok(());
        }
    }

    let report = execute_plan(&plan, &options, &paths.state_dir, &paths.allowed_roots())?;

    if flags.json {
        println!("{}", report_to_json(&report)?);
    } else {
        println!("cycled to {}", next_theme.display());
        print_human_report(&report, &paths);
    }

    Ok(())
}

fn cmd_list(args: &[String]) -> Result<(), YaswitchError> {
    let flags = parse_flags(args)?;
    let paths = runtime_paths_for(&flags)?;
    let themes = discover_themes(
        &paths.config_dir.join("themes"),
        &paths.state_dir.join("cycle_state.json"),
    )?;

    if flags.json {
        let json = serde_json::to_string_pretty(&themes).map_err(|error| {
            YaswitchError::new(ReasonCode::ReportSerializationFailed, error.to_string())
        })?;
        println!("{json}");
    } else {
        for theme in &themes {
            println!("{} {}", if theme.active { "●" } else { "○" }, theme.name);
        }
    }

    Ok(())
}

fn cmd_pick(args: &[String]) -> Result<(), YaswitchError> {
    run_pick(args).inspect_err(|error| {
        // A sandboxed run must not reach the real desktop.
        if !args.iter().any(|arg| arg == "--root") {
            notify("Theme switch failed", &error.to_string());
        }
    })
}

fn run_pick(args: &[String]) -> Result<(), YaswitchError> {
    let flags = parse_flags(args)?;
    let paths = runtime_paths_for(&flags)?;
    let themes_root = paths.config_dir.join("themes");
    let state_file = paths.state_dir.join("cycle_state.json");
    let themes = discover_themes(&themes_root, &state_file)?;
    if themes.is_empty() {
        return Err(YaswitchError::new(
            ReasonCode::ThemeCycleNoThemes,
            format!(
                "no valid themes under {}; run `yaswitch install-themes`",
                themes_root.display()
            ),
        ));
    }

    let Some(theme) = pick_theme(&themes, flags.launcher.as_deref(), &paths.cache_dir)? else {
        return Ok(());
    };

    let options = planner_options(&flags, &paths, theme.path.to_string_lossy().to_string());
    let plan = build_preflight_plan(&options)?;
    let report = execute_plan(&plan, &options, &paths.state_dir, &paths.allowed_roots())?;

    if flags.json {
        println!("{}", report_to_json(&report)?);
    } else {
        println!("picked {}", theme.name);
        print_human_report(&report, &paths);
    }

    // Behind a keybinding nobody reads the report.
    let mut problems: Vec<String> = report
        .actions
        .iter()
        .filter(|action| action.action_status == ActionStatus::Failed)
        .map(|action| {
            let note = action.remediation_note.as_deref().unwrap_or_default();
            format!("{}: {note}", action.target)
        })
        .collect();
    let unwired = unwired_apps(&paths);
    let present = registry::APPS
        .iter()
        .filter(|app| app.is_present(&paths.app_config_dir))
        .count();
    // Some apps may be left out on purpose, but not all of them.
    if !unwired.is_empty() && unwired.len() == present {
        problems.push(format!(
            "No app reads the theme yet ({}). Run `yaswitch bootstrap` once.",
            unwired.join(", ")
        ));
    }
    if !problems.is_empty() && paths.sandbox_root.is_none() {
        notify(
            &format!("{} is only partly applied", theme.name),
            &problems.join("\n"),
        );
    }

    Ok(())
}

fn cmd_bootstrap(args: &[String]) -> Result<(), YaswitchError> {
    let flags = parse_flags(args)?;
    refuse("bootstrap", &[("--json", flags.json)])?;
    let paths = runtime_paths_for(&flags)?;

    // Bootstrap edits config files independently of any theme, so it borrows
    // the planner options only for the app selection and config root.
    let options = PlannerOptions {
        theme_dir: String::new(),
        config_root: paths.app_config_dir.clone(),
        only: flags.only.clone(),
        dry_run: flags.dry_run,
        no_reload: flags.no_reload,
        home: paths.home.clone(),
    };

    // Undo an interrupted run before planning. Otherwise its half-done edits
    // look finished here and are only reverted once the commit begins.
    if !flags.dry_run {
        Transaction::begin(&paths.state_dir)?.commit(false)?;
    }
    let writes = plan_bootstrap_writes(&options)?;

    if flags.diff {
        print_diffs(&writes);
        if flags.dry_run {
            return Ok(());
        }
    }

    if flags.dry_run {
        for write in &writes {
            let state = if write.is_noop() {
                "already wired"
            } else {
                "would wire"
            };
            println!("{state}: {} -> {}", write.app_id, write.path.display());
        }
        return Ok(());
    }

    let written = commit_writes(
        &writes,
        &paths.state_dir,
        &paths.allowed_roots(),
        &paths.home,
    )?;

    for write in &writes {
        let state = if write.is_noop() { "ok" } else { "wired" };
        println!("{state}: {} -> {}", write.app_id, write.path.display());
    }
    println!("\n{written} config file(s) updated");

    Ok(())
}

fn cmd_doctor(args: &[String]) -> Result<(), YaswitchError> {
    let flags = parse_flags(args)?;
    let paths = runtime_paths_for(&flags)?;

    if flags.json {
        let report = serde_json::json!({
            "paths": &paths,
            "sway_session": yaswitch::core::compositor::is_sway_session(
                &yaswitch::core::compositor::detect_current_session()
            ),
            "apps": registry::APPS.iter().map(|app| serde_json::json!({
                "id": app.id,
                "present": app.is_present(&paths.app_config_dir),
                "bootstrapped": app.bootstrap_is_wired(&paths.app_config_dir),
                "payload": app.payload_path(&paths.app_config_dir),
            })).collect::<Vec<_>>(),
        });

        let json = serde_json::to_string_pretty(&report).map_err(|error| {
            YaswitchError::new(ReasonCode::DoctorOutputFailed, error.to_string())
        })?;
        println!("{json}");
        return Ok(());
    }

    if let Some(root) = &paths.sandbox_root {
        println!("sandbox root: {}", root.display());
    }
    println!("config root:  {}", paths.app_config_dir.display());
    println!(
        "themes:       {}",
        paths.config_dir.join("themes").display()
    );
    println!("state:        {}", paths.state_dir.display());

    let session = yaswitch::core::compositor::detect_current_session();
    println!(
        "sway session: {}",
        if yaswitch::core::compositor::is_sway_session(&session) {
            "yes"
        } else {
            "no (SWAYSOCK unset; reloads will be skipped)"
        }
    );

    println!("\napps:");
    for app in registry::APPS {
        let status = if !app.is_present(&paths.app_config_dir) {
            "not installed"
        } else if app.bootstrap_is_wired(&paths.app_config_dir) {
            "ready"
        } else {
            "needs `yaswitch bootstrap`"
        };
        println!("  {:<8} {status}", app.id);
    }

    Ok(())
}

fn cmd_validate_theme(args: &[String]) -> Result<(), YaswitchError> {
    let flags = parse_flags(args)?;
    refuse("validate-theme", &[("--json", flags.json)])?;
    let theme_dir = flags
        .theme
        .clone()
        .or_else(|| flags.positional.first().cloned())
        .ok_or_else(|| {
            YaswitchError::new(
                ReasonCode::ThemeSchemaInvalid,
                "missing theme directory argument",
            )
        })?;

    let spec = yaswitch::core::theme_spec::load_theme_spec_from_dir(&theme_dir)?;
    println!("valid: {}", spec.theme_name);
    Ok(())
}

fn cmd_install_shortcut(args: &[String]) -> Result<(), YaswitchError> {
    let flags = parse_flags(args)?;
    refuse(
        "install-shortcut",
        &[("--dry-run", flags.dry_run), ("--json", flags.json)],
    )?;
    let paths = runtime_paths_for(&flags)?;
    let write = plan_shortcut_write(&paths.config_dir)?;
    let path = write.path.display().to_string();
    commit_writes(
        &[write],
        &paths.state_dir,
        &paths.allowed_roots(),
        &paths.home,
    )?;
    println!("installed shortcut config: {path}");
    println!("add to your sway config:  include {path}");
    Ok(())
}

fn cmd_install_themes(args: &[String]) -> Result<(), YaswitchError> {
    let flags = parse_flags(args)?;
    refuse(
        "install-themes",
        &[("--dry-run", flags.dry_run), ("--json", flags.json)],
    )?;
    let themes_root = runtime_paths_for(&flags)?.config_dir.join("themes");
    for (slug, installed) in install_starter_themes(&themes_root)? {
        println!(
            "{} {slug}",
            if installed {
                "installed    "
            } else {
                "kept existing"
            }
        );
    }
    println!("themes are in {}", themes_root.display());
    Ok(())
}

fn cmd_new(args: &[String]) -> Result<(), YaswitchError> {
    let flags = parse_flags(args)?;
    refuse(
        "new",
        &[("--dry-run", flags.dry_run), ("--json", flags.json)],
    )?;
    let wallpaper = flags.wallpaper.as_deref().ok_or_else(|| {
        YaswitchError::new(
            ReasonCode::WallpaperPathMissing,
            "missing --wallpaper <image>",
        )
    })?;
    let themes_root = runtime_paths_for(&flags)?.config_dir.join("themes");
    let theme = create_theme_from_wallpaper(
        &themes_root,
        std::path::Path::new(wallpaper),
        flags.name.as_deref(),
    )?;
    println!("created {}", theme.display());
    Ok(())
}

fn cmd_palette(args: &[String]) -> Result<(), YaswitchError> {
    let flags = parse_flags(args)?;
    let wallpaper = flags
        .wallpaper
        .clone()
        .or_else(|| flags.positional.first().cloned())
        .ok_or_else(|| {
            YaswitchError::new(
                ReasonCode::WallpaperPathMissing,
                "missing --wallpaper <path>",
            )
        })?;

    let palette = generate_palette_from_wallpaper(std::path::Path::new(&wallpaper))?;

    if flags.json {
        let json = serde_json::to_string_pretty(&palette).map_err(|error| {
            YaswitchError::new(ReasonCode::ReportSerializationFailed, error.to_string())
        })?;
        println!("{json}");
    } else {
        let swatches = std::io::IsTerminal::is_terminal(&std::io::stdout());
        println!("palette for {wallpaper}");
        for (slot, color) in palette.colors.iter().enumerate() {
            let channel = |at: usize| {
                u8::from_str_radix(color.get(at..at + 2).unwrap_or("00"), 16).unwrap_or(0)
            };
            let swatch = if swatches {
                format!(
                    "\x1b[48;2;{};{};{}m      \x1b[0m ",
                    channel(1),
                    channel(3),
                    channel(5)
                )
            } else {
                String::new()
            };
            println!("  {swatch}base{slot:02X}  {color}");
        }
    }

    Ok(())
}

/// Installed apps whose own config does not load the generated theme yet.
fn unwired_apps(paths: &RuntimePaths) -> Vec<&'static str> {
    registry::APPS
        .iter()
        .filter(|app| {
            app.is_present(&paths.app_config_dir) && !app.bootstrap_is_wired(&paths.app_config_dir)
        })
        .map(|app| app.id)
        .collect()
}

fn print_human_report(report: &yaswitch::core::report::ApplyReport, paths: &RuntimePaths) {
    println!("{}", report.status);

    for action in &report.actions {
        let outcome = match (action.action_type, action.action_status) {
            (ActionType::Reload, ActionStatus::Failed) => "failed",
            (ActionType::Reload, ActionStatus::Skipped) => "skipped",
            _ => continue,
        };
        let note = action.remediation_note.as_deref().unwrap_or_default();
        println!("reload {outcome}: {}: {note}", action.target);
    }

    let unwired = unwired_apps(paths);
    if !unwired.is_empty() {
        println!(
            "\nnot wired up yet: {}\n  run `yaswitch bootstrap` so these apps read the theme",
            unwired.join(", ")
        );
    }
}
