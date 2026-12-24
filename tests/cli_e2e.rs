//! End-to-end CLI coverage. Every run is pinned to a sandbox `--root`, so no
//! test here can reach a real config directory.

#[path = "support/sandbox.rs"]
mod sandbox;

use std::fs;
use std::process::Command;

use sandbox::{SandboxHome, theme_fixture, write_theme};

fn yaswitch(home: &SandboxHome, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_yaswitch"))
        .args(args)
        .arg("--root")
        .arg(&home.root)
        .output()
        .expect("expected yaswitch to run")
}

fn expect_success(output: &std::process::Output, what: &str) -> String {
    assert!(
        output.status.success(),
        "{what} failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

#[test]
fn apply_dry_run_writes_nothing_and_reports_json() {
    let home = SandboxHome::with_apps("cli-dry-run", &["kitty", "waybar"]);
    let theme = theme_fixture("valid-minimal");

    let output = yaswitch(
        &home,
        &[
            "apply",
            "--theme",
            &theme.to_string_lossy(),
            "--dry-run",
            "--json",
            "--no-reload",
        ],
    );
    let stdout = expect_success(&output, "apply --dry-run");

    let parsed: serde_json::Value =
        serde_json::from_str(&stdout).expect("expected valid json from apply");
    assert_eq!(parsed["status"], "planned");
    assert!(parsed.get("actions").is_some());
    assert!(parsed.get("summary").is_some());

    assert!(!home.exists("kitty/yaswitch.conf"));
}

#[test]
fn apply_diff_previews_the_exact_change() {
    let home = SandboxHome::with_apps("cli-diff", &["kitty"]);
    let theme = theme_fixture("valid-minimal");

    let output = yaswitch(
        &home,
        &[
            "apply",
            "--theme",
            &theme.to_string_lossy(),
            "--dry-run",
            "--diff",
            "--no-reload",
        ],
    );
    let stdout = expect_success(&output, "apply --diff");

    assert!(stdout.contains("+++"));
    assert!(stdout.contains("+background"));
    assert!(!home.exists("kitty/yaswitch.conf"));
}

#[test]
fn bootstrap_then_apply_themes_the_sandbox() {
    let home = SandboxHome::with_apps("cli-bootstrap-apply", &["kitty", "waybar", "sway"]);
    let theme = theme_fixture("valid-minimal");

    expect_success(&yaswitch(&home, &["bootstrap"]), "bootstrap");
    assert!(
        home.read("kitty/kitty.conf")
            .contains("include yaswitch.conf")
    );

    expect_success(
        &yaswitch(
            &home,
            &["apply", "--theme", &theme.to_string_lossy(), "--no-reload"],
        ),
        "apply",
    );

    assert!(home.read("kitty/yaswitch.conf").contains("#000000"));
    assert!(home.read("waybar/yaswitch.css").contains("#000000"));
    assert!(home.read("sway/yaswitch.conf").contains("client.focused"));
}

#[test]
fn the_sway_payload_carries_the_wallpaper() {
    let home = SandboxHome::with_apps("cli-wallpaper", &["sway"]);
    let theme = theme_fixture("valid-minimal");

    expect_success(
        &yaswitch(
            &home,
            &["apply", "--theme", &theme.to_string_lossy(), "--no-reload"],
        ),
        "apply",
    );

    let sway = home.read("sway/yaswitch.conf");
    assert!(sway.contains("output * bg"));
    assert!(sway.contains("wallpaper.png"));
    assert!(sway.contains(" fill"));
}

#[test]
fn cycle_advances_through_the_theme_directory() {
    let home = SandboxHome::with_apps("cli-cycle", &["kitty"]);
    let themes = home.config_root().join("yaswitch/themes");
    write_theme(&themes.join("alpha"), "Alpha", "#0A0A0A");
    write_theme(&themes.join("beta"), "Beta", "#0B0B0B");

    expect_success(&yaswitch(&home, &["cycle", "--no-reload"]), "first cycle");
    let first = home.read("kitty/yaswitch.conf");

    expect_success(&yaswitch(&home, &["cycle", "--no-reload"]), "second cycle");
    let second = home.read("kitty/yaswitch.conf");

    assert_ne!(first, second, "a second cycle must land on the other theme");
    assert!(first.contains("#0A0A0A") || first.contains("#0B0B0B"));
    assert!(second.contains("#0A0A0A") || second.contains("#0B0B0B"));

    let state = fs::read_to_string(home.state_dir().join("cycle_state.json"))
        .expect("expected cycle state file");
    assert!(state.contains("alpha") || state.contains("beta"));
}

#[test]
fn a_relative_theme_path_gives_sway_an_absolute_wallpaper() {
    let home = SandboxHome::with_apps("cli-relative", &["sway"]);

    expect_success(
        &yaswitch(
            &home,
            &["apply", "--theme", "examples/themes/minimal", "--no-reload"],
        ),
        "apply",
    );

    let expected = format!(
        "{}/examples/themes/minimal/wallpaper.png",
        env!("CARGO_MANIFEST_DIR")
    );
    assert!(home.read("sway/yaswitch.conf").contains(&expected));
}

#[test]
fn cycle_continues_from_the_theme_apply_used() {
    let home = SandboxHome::with_apps("cli-apply-cycle", &["kitty"]);
    let themes = home.config_root().join("yaswitch/themes");
    write_theme(&themes.join("alpha"), "Alpha", "#0A0A0A");
    write_theme(&themes.join("beta"), "Beta", "#0B0B0B");

    let alpha = format!("{}/", themes.join("alpha").display());
    expect_success(
        &yaswitch(&home, &["apply", "--theme", &alpha, "--no-reload"]),
        "apply",
    );
    expect_success(&yaswitch(&home, &["cycle", "--no-reload"]), "cycle");

    assert!(home.read("kitty/yaswitch.conf").contains("#0B0B0B"));
}

#[test]
fn cycle_fails_cleanly_with_no_themes_installed() {
    let home = SandboxHome::with_apps("cli-cycle-empty", &["kitty"]);
    let output = yaswitch(&home, &["cycle", "--no-reload"]);

    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("THEME_CYCLE_NO_THEMES"),
        "expected a THEME_CYCLE_NO_THEMES reason code"
    );
}

#[test]
fn doctor_reports_per_app_status() {
    let home = SandboxHome::with_apps("cli-doctor", &["kitty"]);
    let stdout = expect_success(&yaswitch(&home, &["doctor", "--json"]), "doctor --json");

    let parsed: serde_json::Value =
        serde_json::from_str(&stdout).expect("expected valid doctor json");
    assert!(parsed["paths"]["config_dir"].is_string());
    assert!(parsed["paths"]["state_dir"].is_string());

    let apps = parsed["apps"].as_array().expect("expected an apps array");
    let kitty = apps
        .iter()
        .find(|app| app["id"] == "kitty")
        .expect("expected kitty in doctor output");
    assert_eq!(kitty["present"], true);
    assert_eq!(kitty["bootstrapped"], false);

    let rofi = apps
        .iter()
        .find(|app| app["id"] == "rofi")
        .expect("expected rofi in doctor output");
    assert_eq!(rofi["present"], false);

    expect_success(&yaswitch(&home, &["bootstrap"]), "bootstrap");
    let stdout = expect_success(
        &yaswitch(&home, &["doctor", "--json"]),
        "doctor after wiring",
    );
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("expected doctor json");
    let kitty = parsed["apps"]
        .as_array()
        .expect("expected apps array")
        .iter()
        .find(|app| app["id"] == "kitty")
        .expect("expected kitty entry");
    assert_eq!(kitty["bootstrapped"], true);
}

#[test]
fn only_limits_the_run_to_one_app() {
    let home = SandboxHome::with_apps("cli-only", &["kitty", "waybar"]);
    let theme = theme_fixture("valid-minimal");

    expect_success(
        &yaswitch(
            &home,
            &[
                "apply",
                "--theme",
                &theme.to_string_lossy(),
                "--only",
                "kitty",
                "--no-reload",
            ],
        ),
        "apply --only kitty",
    );

    assert!(home.exists("kitty/yaswitch.conf"));
    assert!(!home.exists("waybar/yaswitch.css"));
}

#[test]
fn an_unknown_app_is_rejected() {
    let home = SandboxHome::with_apps("cli-unknown-app", &["kitty"]);
    let theme = theme_fixture("valid-minimal");

    let output = yaswitch(
        &home,
        &[
            "apply",
            "--theme",
            &theme.to_string_lossy(),
            "--only",
            "emacs",
            "--no-reload",
        ],
    );

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("PLANNER_INVALID_TARGET"));
}

#[test]
fn install_shortcut_generates_a_sway_include() {
    let home = SandboxHome::with_apps("cli-shortcut", &["sway"]);
    expect_success(&yaswitch(&home, &["install-shortcut"]), "install-shortcut");

    let content = home.read("yaswitch/shortcuts/sway-cycle.conf");
    // Without --no-repeat, holding the keys opens and closes the picker in a loop.
    assert!(content.contains("bindsym --no-repeat Mod4+Shift+t"));
    assert!(content.contains("yaswitch pick"));
}

#[test]
fn apply_refuses_a_theme_that_still_uses_targets() {
    let home = SandboxHome::with_apps("cli-legacy-theme", &["kitty"]);
    let theme_dir = home.root.join("legacy-theme");
    write_theme(&theme_dir, "Legacy", "#123456");

    let mut yaml = fs::read_to_string(theme_dir.join("theme.yaml")).expect("expected theme read");
    yaml.push_str("targets:\n  kitty:\n    template: \"k.tmpl\"\n");
    fs::write(theme_dir.join("theme.yaml"), yaml).expect("expected theme write");

    let output = yaswitch(
        &home,
        &[
            "apply",
            "--theme",
            &theme_dir.to_string_lossy(),
            "--no-reload",
        ],
    );

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("THEME_SCHEMA_INVALID"));
    assert!(
        stderr.contains("hint"),
        "expected a migration hint: {stderr}"
    );
}
