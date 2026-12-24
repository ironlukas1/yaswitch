//! `yaswitch pick` against stub launchers. PATH holds only the stubs, so no
//! real picker or notification can appear on the desktop running the tests.

#[path = "support/sandbox.rs"]
mod sandbox;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Output};
use std::sync::Mutex;

use sandbox::{SandboxHome, write_theme};

/// Executing a script another test thread is still writing fails with ETXTBSY.
static STUBS: Mutex<()> = Mutex::new(());

const AWKWARD_NAME: &str = "It's 'ž' $(x) 波";

fn home_with_themes(label: &str) -> SandboxHome {
    let home = SandboxHome::with_apps(label, &["kitty"]);
    let themes = home.config_root().join("yaswitch/themes");
    write_theme(&themes.join("a first"), "First", "#111111");
    write_theme(&themes.join("b 'second' ž"), AWKWARD_NAME, "#222222");
    home
}

/// Each stub is `(name, shell body)`; `$LOG` is a file it can record into.
fn pick(home: &SandboxHome, stubs: &[(&str, &str)], args: &[&str]) -> Output {
    let _guard = STUBS.lock().unwrap_or_else(|error| error.into_inner());
    let bin = home.root.join("bin");
    fs::create_dir_all(&bin).expect("expected stub dir");
    for (name, body) in stubs {
        let path = bin.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("expected stub write");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("expected stub chmod");
    }

    Command::new(env!("CARGO_BIN_EXE_yaswitch"))
        .args(["pick", "--no-reload"])
        .args(args)
        .env("HOME", &home.root)
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("XDG_STATE_HOME")
        .env_remove("XDG_CACHE_HOME")
        .env("PATH", &bin)
        .env("LOG", home.root.join("log"))
        .env_remove("SWAYSOCK")
        .output()
        .expect("expected yaswitch to run")
}

fn log(home: &SandboxHome) -> String {
    fs::read_to_string(home.root.join("log")).unwrap_or_default()
}

/// The notification is not waited for by yaswitch.
fn wait_for_log(home: &SandboxHome) -> String {
    for _ in 0..100 {
        if !log(home).is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    log(home)
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

fn applied(home: &SandboxHome) -> bool {
    home.exists("kitty/yaswitch.conf")
}

#[test]
fn quickshell_is_preferred_and_its_choice_is_applied() {
    let home = home_with_themes("pick-qs");
    let output = pick(
        &home,
        &[
            (
                "quickshell",
                r#"/bin/cat "$YASWITCH_PICKER_DIR/themes.json" > "$LOG"; printf 1 > "$YASWITCH_PICKER_DIR/result""#,
            ),
            ("fuzzel", "exit 9"),
        ],
        &[],
    );

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(home.read("kitty/yaswitch.conf").contains("#222222"));
    let themes: serde_json::Value = serde_json::from_str(&log(&home)).expect("expected json");
    assert_eq!(themes[1]["name"], AWKWARD_NAME);
    assert!(
        home.root
            .join(".cache/yaswitch/picker/picker.qml")
            .is_file()
    );
}

#[test]
fn cancelling_applies_nothing_and_succeeds() {
    for (launcher, body) in [
        (
            "quickshell",
            r#"printf cancel > "$YASWITCH_PICKER_DIR/result""#,
        ),
        ("fuzzel", "exit 2"),
        ("fuzzel", "exit 1"),
        ("rofi", "exit 1"),
        (
            "rofi",
            "echo 'Helpers.IconFetcher-WARNING **: x' >&2; exit 1",
        ),
    ] {
        let home = home_with_themes("pick-cancel");
        let output = pick(&home, &[(launcher, body)], &["--launcher", launcher]);
        assert!(output.status.success(), "{launcher}: {}", stderr(&output));
        assert!(!applied(&home), "{launcher} cancel applied a theme");
    }
}

#[test]
fn a_crashed_launcher_is_an_error_with_a_notification() {
    for (launcher, body) in [
        ("quickshell", "echo boom; exit 255"),
        ("quickshell", "echo boom; exit 0"),
        ("fuzzel", "echo boom >&2; exit 1"),
        ("rofi", "echo boom >&2; exit 1"),
        ("fuzzel", "echo boom"),
        ("rofi", "echo 7 boom"),
    ] {
        let home = home_with_themes("pick-crash");
        // An older choice must not be mistaken for this run's.
        let picker = home.root.join(".cache/yaswitch/picker");
        fs::create_dir_all(&picker).expect("expected picker dir");
        fs::write(picker.join("result"), "1").expect("expected stale result");

        let output = pick(
            &home,
            &[
                (launcher, body),
                (
                    "notify-send",
                    r#"printf '%s\n' "$@" > "$LOG.tmp"; /bin/mv "$LOG.tmp" "$LOG""#,
                ),
            ],
            &["--launcher", launcher],
        );
        assert_eq!(output.status.code(), Some(1), "{launcher}: {body}");
        assert!(stderr(&output).contains("boom"), "{}", stderr(&output));
        assert!(!applied(&home));

        let message = wait_for_log(&home);
        assert!(message.contains("boom"), "{launcher}: no notification");
    }
}

#[test]
fn menus_print_an_index_and_fuzzel_gets_only_icons_it_can_draw() {
    for (launcher, index_flag) in [("fuzzel", "--index"), ("rofi", "-format i")] {
        let home = home_with_themes("pick-menu");
        let first = home
            .config_root()
            .join("yaswitch/themes/a first/theme.yaml");
        let yaml = fs::read_to_string(&first).expect("expected theme read");
        let png = yaml.replace(".jpg", ".png");
        let jpg = yaml.replace(".png", ".jpg");
        fs::write(&first, png).expect("expected theme write");
        let second = home
            .config_root()
            .join("yaswitch/themes/b 'second' ž/theme.yaml");
        fs::write(
            &second,
            jpg.replace("First", "Second").replace("#111111", "#222222"),
        )
        .expect("expected theme write");
        fs::rename(
            second.with_file_name("wallpaper.png"),
            second.with_file_name("wallpaper.jpg"),
        )
        .expect("expected wallpaper rename");

        let output = pick(
            &home,
            &[(launcher, r#"{ echo "$@"; /bin/cat; } > "$LOG"; echo 1"#)],
            &["--launcher", launcher],
        );
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(home.read("kitty/yaswitch.conf").contains("#222222"));

        let log = log(&home);
        let lines: Vec<&str> = log.lines().collect();
        assert_eq!(lines.len(), 3, "{log}");
        assert!(lines[0].contains(index_flag));
        assert!(lines[1].contains("\0icon\x1f"), "png icon missing: {log}");
        assert_eq!(lines[2].contains("\0icon\x1f"), launcher == "rofi", "{log}");
    }
}

#[test]
fn a_second_press_closes_the_open_overlay() {
    let home = home_with_themes("pick-twice");
    let picker = home.root.join(".cache/yaswitch/picker");
    fs::create_dir_all(&picker).expect("expected picker dir");
    let lock = fs::File::create(picker.join("lock")).expect("expected lock file");
    lock.lock().expect("expected lock");

    let output = pick(&home, &[("quickshell", r#"echo "$@" >> "$LOG""#)], &[]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(!applied(&home));
    let log = log(&home);
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.starts_with("ipc --path") && log.contains("call picker cancel"));
}

#[test]
fn an_impatient_press_does_not_close_an_overlay_that_just_opened() {
    let home = home_with_themes("pick-impatient");
    let picker = home.root.join(".cache/yaswitch/picker");
    fs::create_dir_all(&picker).expect("expected picker dir");
    let lock = fs::File::create(picker.join("lock")).expect("expected lock file");
    lock.lock().expect("expected lock");
    // Written by whichever run opens the overlay.
    fs::write(picker.join("themes.json"), "[]").expect("expected themes file");

    let output = pick(&home, &[("quickshell", r#"echo "$@" >> "$LOG""#)], &[]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(log(&home), "");
}

#[test]
fn the_overlay_gets_usable_colours_and_a_private_directory() {
    let home = home_with_themes("pick-colours");
    write_theme(
        &home.config_root().join("yaswitch/themes/a first"),
        "No hash",
        "abcdef",
    );
    let output = pick(
        &home,
        &[(
            "quickshell",
            r#"/bin/cat "$YASWITCH_PICKER_DIR/themes.json" > "$LOG"; printf cancel > "$YASWITCH_PICKER_DIR/result""#,
        )],
        &[],
    );

    assert!(output.status.success(), "{}", stderr(&output));
    let themes: serde_json::Value = serde_json::from_str(&log(&home)).expect("expected json");
    assert_eq!(themes[0]["palette"]["base0D"], "#abcdef");
    let mode = fs::metadata(home.root.join(".cache/yaswitch/picker"))
        .expect("expected picker dir")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn an_apply_that_leaves_an_app_unthemed_is_announced() {
    let home = home_with_themes("pick-unwired");
    let stubs = [
        ("rofi", "echo 0"),
        (
            "notify-send",
            r#"printf '%s\n' "$@" > "$LOG.tmp"; /bin/mv "$LOG.tmp" "$LOG""#,
        ),
    ];
    let output = pick(&home, &stubs, &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(applied(&home));
    let message = wait_for_log(&home);
    assert!(message.contains("kitty") && message.contains("yaswitch bootstrap"));
}

#[test]
fn missing_and_unknown_launchers_are_errors() {
    let home = home_with_themes("pick-none");
    let output = pick(&home, &[], &[]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("install quickshell"));

    let output = pick(&home, &[], &["--launcher", "rofi"]);
    assert!(stderr(&output).contains("failed to start rofi"));

    let output = pick(&home, &[], &["--launcher", "dmenu"]);
    assert!(stderr(&output).contains("unknown launcher 'dmenu'"));
}

#[test]
fn a_sandboxed_pick_sends_no_desktop_notification() {
    let home = home_with_themes("pick-quiet");
    let root = home.root.to_string_lossy().to_string();
    let notifier = ("notify-send", r#"echo sent > "$LOG""#);

    let output = pick(
        &home,
        &[("rofi", "echo boom >&2; exit 1"), notifier],
        &["--launcher", "rofi", "--root", &root],
    );
    assert_eq!(output.status.code(), Some(1));

    // Picks a theme while no app is wired up, which is also worth a notice.
    let output = pick(
        &home,
        &[("rofi", "echo 1"), notifier],
        &["--launcher", "rofi", "--root", &root],
    );
    assert!(output.status.success(), "{}", stderr(&output));

    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(log(&home), "");
}

#[test]
fn a_sandboxed_pick_refuses_picker_files_that_link_outside() {
    for link in ["", "lock", "picker.qml", "themes.json", "result"] {
        let home = home_with_themes("pick-escape");
        let outside = SandboxHome::with_apps("pick-outside", &[]);
        let target = outside.root.join("target");
        let cache = home.root.join(".cache/yaswitch");
        if link.is_empty() {
            fs::create_dir_all(&cache).expect("expected cache dir");
            fs::create_dir(&target).expect("expected outside dir");
            std::os::unix::fs::symlink(&target, cache.join("picker")).expect("expected link");
        } else {
            fs::create_dir_all(cache.join("picker")).expect("expected picker dir");
            fs::write(&target, "original").expect("expected outside file");
            std::os::unix::fs::symlink(&target, cache.join("picker").join(link))
                .expect("expected link");
        }

        let root = home.root.to_string_lossy().to_string();
        let output = pick(
            &home,
            &[(
                "quickshell",
                r#"printf cancel > "$YASWITCH_PICKER_DIR/result""#,
            )],
            &["--root", &root],
        );

        assert!(!output.status.success(), "'{link}' was followed");
        assert!(stderr(&output).contains("PATH_OUTSIDE_ALLOWED_ROOT"));
        if link.is_empty() {
            assert_eq!(fs::read_dir(&target).expect("expected dir").count(), 0);
        } else {
            assert_eq!(
                fs::read_to_string(&target).expect("expected file"),
                "original"
            );
        }
    }
}
