//! Every registry entry, checked against realistic configs and, where the app
//! is installed, against the app's own config checker.

#[path = "support/sandbox.rs"]
mod sandbox;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use sandbox::{SandboxHome, theme_fixture, write_theme};
use yaswitch::apps::registry::{APPS, is_login_home};
use yaswitch::core::executor::{commit_writes, execute_plan, plan_bootstrap_writes};
use yaswitch::core::planner::{ActionType, PlannerOptions, build_preflight_plan};
use yaswitch::core::template_engine::render_template;
use yaswitch::core::theme_spec::load_theme_spec_from_dir;

/// Configs as users have them: colours of their own, and a last section or
/// rule that an appended include must not end up inside.
const CONFIGS: &[(&str, &str)] = &[
    (
        "kitty/kitty.conf",
        "font_size 12\nbackground #ff0000\ninclude current-theme.conf\n",
    ),
    (
        "waybar/style.css",
        "@define-color mine #ff0000;\nwindow#waybar { background: @mine; }\n",
    ),
    (
        "rofi/config.rasi",
        "configuration { show-icons: true; }\n@theme \"mine.rasi\"\n",
    ),
    (
        "rofi/mine.rasi",
        "* { bg: #ff0000; }\nwindow { background-color: @bg; }\n\
         element selected.normal { background-color: @bg; }\n",
    ),
    (
        "sway/config",
        "set $mod Mod4\nclient.focused #ff0000 #ff0000 #ff0000 #ff0000 #ff0000\n",
    ),
    (
        "btop/btop.conf",
        "color_theme = \"Default\"\ntheme_background = true\n",
    ),
    ("gtk-3.0/gtk.css", "window { background-color: #ff0000; }\n"),
    ("gtk-4.0/gtk.css", "window { background-color: #ff0000; }\n"),
    (
        "ghostty/config.ghostty",
        "config-file = yaswitch-other.conf\nbackground = #ff0000\n",
    ),
    ("ghostty/yaswitch-other.conf", "foreground = #ff0000\n"),
    (
        "fuzzel/fuzzel.ini",
        "width=40\n[colors]\nbackground=ff0000ff\n[border]\nwidth=3\n",
    ),
    ("nvim/init.vim", "set number\ncolorscheme habamax\n"),
];

fn options_for(home: &SandboxHome, theme: &Path) -> PlannerOptions {
    PlannerOptions {
        theme_dir: theme.to_string_lossy().to_string(),
        config_root: home.config_root(),
        only: None,
        dry_run: false,
        no_reload: true,
        home: home.root.clone(),
    }
}

/// A home with every app configured, bootstrapped and themed all in `hex`.
fn themed_home(label: &str, hex: &str) -> (SandboxHome, PlannerOptions) {
    let home = SandboxHome::new(label);
    for (path, content) in CONFIGS {
        let path = home.config_root().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    let theme = home.root.join("theme");
    write_theme(&theme, "Test", hex);
    let options = options_for(&home, &theme);
    let roots: Vec<_> = APPS
        .iter()
        .map(|app| app.config_dir(&options.config_root))
        .collect();

    let writes = plan_bootstrap_writes(&options).unwrap();
    commit_writes(&writes, &home.state_dir(), &roots, &home.root).unwrap();
    let plan = build_preflight_plan(&options).unwrap();
    execute_plan(&plan, &options, &home.state_dir(), &roots).unwrap();
    (home, options)
}

/// Run an installed app cut off from the live session, or `None` without it.
fn run(home: &SandboxHome, program: &str, args: &[&str]) -> Option<Output> {
    let runtime = home.root.join("run");
    fs::create_dir_all(&runtime).unwrap();
    let result = Command::new(program)
        .args(args)
        .env("HOME", &home.root)
        .env("XDG_CONFIG_HOME", home.config_root())
        .env("XDG_DATA_HOME", home.root.join("data"))
        .env("XDG_STATE_HOME", home.root.join("state"))
        .env("XDG_CACHE_HOME", home.root.join("cache"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("WLR_BACKENDS", "headless")
        .env("WLR_LIBINPUT_NO_DEVICES", "1")
        .env_remove("SWAYSOCK")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .output();
    match result {
        Ok(output) => Some(output),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("skipped: {program} is not installed");
            None
        }
        Err(error) => panic!("failed to run {program}: {error}"),
    }
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn every_template_renders_completely() {
    let theme = theme_fixture("valid-minimal");
    let context = load_theme_spec_from_dir(&theme)
        .unwrap()
        .render_context(&theme);

    for app in APPS {
        let rendered = render_template(app.template, &context)
            .unwrap_or_else(|error| panic!("{}: {error:?}", app.id));
        assert!(!rendered.contains("{{"), "{} has a placeholder", app.id);
    }
}

#[test]
fn palettes_without_a_hash_render_the_same() {
    let home = SandboxHome::new("no-hash");
    let render = |name: &str, hex: &str| {
        let theme = home.root.join(name);
        write_theme(&theme, name, hex);
        load_theme_spec_from_dir(&theme).unwrap().palette.context()
    };
    let context = render("with", "#A1b2c3");

    assert_eq!(context, render("without", "A1b2c3"));
    assert_eq!(context["base0D"], "#A1b2c3");
    assert_eq!(context["base0D_hex"], "A1b2c3");
}

#[test]
fn the_variant_follows_the_background_brightness() {
    let home = SandboxHome::new("variant");
    for (hex, variant) in [
        ("#1e1e2e", "dark"),
        ("#0000ff", "dark"),
        ("#eff1f5", "light"),
        ("fdf6e3", "light"),
    ] {
        let theme = home.root.join("theme");
        write_theme(&theme, "Variant", hex);
        let palette = load_theme_spec_from_dir(&theme).unwrap().palette;
        assert_eq!(palette.context()["variant"], variant, "{hex}");
    }
}

#[test]
fn bootstrap_is_idempotent_and_keeps_every_user_line() {
    let (home, options) = themed_home("idempotent", "#123456");

    for app in APPS {
        assert!(app.bootstrap_is_wired(&options.config_root), "{}", app.id);
    }
    for (path, before) in CONFIGS {
        let after = home.read(path);
        for line in before.lines().filter(|line| !line.contains("color_theme")) {
            assert!(after.contains(line), "{path} lost `{line}`");
        }
    }
    let second = plan_bootstrap_writes(&options).unwrap();
    assert!(second.iter().all(|write| write.is_noop()));
    assert!(!home.exists("nvim/init.lua"), "would clash with init.vim");
}

#[test]
fn a_sandboxed_run_never_sets_the_desktop_preference() {
    let (home, mut options) = themed_home("color-scheme", "#123456");
    options.no_reload = false;
    assert!(!is_login_home(&home.root));

    let plan = build_preflight_plan(&options).unwrap();
    let action = plan
        .actions
        .iter()
        .find(|action| action.id == "reload-gtk-4")
        .unwrap();
    assert_eq!(action.action_type, ActionType::SafeSkip);
}

/// `--root /srv/http` names the home of a passwd entry, but not of this desktop.
#[test]
fn another_accounts_home_is_not_this_login_home() {
    let me = std::os::unix::fs::MetadataExt::uid(&fs::metadata("/proc/self").unwrap());
    for entry in fs::read_to_string("/etc/passwd").unwrap().lines() {
        let fields: Vec<&str> = entry.split(':').collect();
        assert_eq!(
            is_login_home(Path::new(fields[5])),
            fields[2] == me.to_string(),
            "{entry}"
        );
    }
}

#[test]
fn sway_accepts_the_config() {
    let (home, _) = themed_home("check-sway", "#123456");
    let config = home.config_root().join("sway/config");
    if let Some(output) = run(&home, "sway", &["-C", "-c", &config.to_string_lossy()]) {
        assert!(output.status.success(), "{}", text(&output));
        assert!(!text(&output).contains("Error"), "{}", text(&output));
    }
}

#[test]
fn ghostty_accepts_the_config_and_the_theme_wins() {
    let (home, _) = themed_home("check-ghostty", "#123456");
    if let Some(output) = run(&home, "ghostty", &["+validate-config"]) {
        assert!(output.status.success(), "{}", text(&output));
        let shown = text(&run(&home, "ghostty", &["+show-config"]).unwrap());
        assert!(shown.contains("background = #123456"), "{shown}");
        assert!(shown.contains("foreground = #123456"), "{shown}");
    }
}

#[test]
fn fuzzel_accepts_the_config() {
    let (home, _) = themed_home("check-fuzzel", "#123456");
    if let Some(output) = run(&home, "fuzzel", &["--check-config"]) {
        assert!(output.status.success(), "{}", text(&output));
    }
}

#[test]
fn rofi_lets_the_theme_win_over_the_users_theme() {
    let (home, _) = themed_home("check-rofi", "#123456");
    if let Some(output) = run(&home, "rofi", &["-dump-theme"]) {
        let dump = text(&output);
        assert!(output.status.success(), "{dump}");
        let selected = dump.split("element selected.normal {").nth(1).unwrap();
        let selected = selected.split('}').next().unwrap();
        assert!(selected.contains("var(base0D)"), "{dump}");
        assert!(dump.contains("rgba ( 18, 52, 86, 100 % )"), "{dump}");
    }
}

#[test]
fn neovim_loads_the_colorscheme_after_the_users_own() {
    let (home, _) = themed_home("check-nvim", "#eff1f5");
    let args = [
        "--headless",
        "+autocmd VimEnter * lua io.write(vim.g.colors_name, vim.o.background, \
         vim.api.nvim_get_hl(0, {name='Normal'}).bg) vim.cmd('qa')",
    ];
    if let Some(output) = run(&home, "nvim", &args) {
        assert_eq!(text(&output), format!("yaswitchlight{}", 0xef_f1f5));
    }
}
