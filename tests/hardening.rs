//! Regressions for ways an apply could lose data, act on the wrong session or
//! misreport what it did.

#[path = "support/sandbox.rs"]
mod sandbox;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};
use std::time::{Duration, Instant};

use sandbox::{SandboxHome, theme_fixture, write_theme};

fn yaswitch(home: &SandboxHome, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_yaswitch"));
    command
        .args(args)
        .arg("--root")
        .arg(&home.root)
        .env_remove("SWAYSOCK")
        .env_remove("WAYLAND_DISPLAY");
    command
}

fn run(home: &SandboxHome, args: &[&str]) -> Output {
    yaswitch(home, args).output().expect("expected a run")
}

fn ok(output: Output) -> String {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn fails_with(output: Output, code: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "expected {code}, got success");
    assert!(stderr.contains(code), "expected {code}, got: {stderr}");
}

fn fixture() -> String {
    theme_fixture("valid-minimal").to_string_lossy().to_string()
}

fn themes_dir(home: &SandboxHome) -> PathBuf {
    home.config_root().join("yaswitch/themes")
}

fn active_themes(home: &SandboxHome) -> Vec<String> {
    let json: serde_json::Value =
        serde_json::from_str(&ok(run(home, &["list", "--json"]))).expect("expected list json");
    json.as_array()
        .expect("expected an array")
        .iter()
        .filter(|theme| theme["active"] == true)
        .map(|theme| theme["slug"].as_str().unwrap_or_default().to_string())
        .collect()
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .expect("expected metadata")
        .is_symlink()
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path)
        .expect("expected metadata")
        .permissions()
        .mode()
        & 0o777
}

/// Move `relative` out to a dotfiles directory and link it back.
fn into_dotfiles(home: &SandboxHome, relative: &str) -> PathBuf {
    let link = home.config_root().join(relative);
    let real = home.root.join("dotfiles").join(relative);
    fs::create_dir_all(real.parent().expect("expected parent")).expect("expected dotfiles dir");
    fs::rename(&link, &real).expect("expected move");
    symlink(&real, &link).expect("expected symlink");
    real
}

// --- symlinks and permissions ---

#[test]
fn a_symlinked_app_directory_is_written_through() {
    let home = SandboxHome::with_apps("link-dir", &["kitty"]);
    let real = into_dotfiles(&home, "kitty");

    ok(run(&home, &["bootstrap"]));
    ok(run(&home, &["apply", "--theme", &fixture(), "--no-reload"]));

    assert!(is_symlink(&home.app_dir("kitty")));
    assert!(real.join("yaswitch.conf").exists());
}

#[test]
fn a_symlinked_config_file_stays_a_symlink() {
    let home = SandboxHome::with_apps("link-file", &["kitty"]);
    let real = into_dotfiles(&home, "kitty/kitty.conf");

    ok(run(&home, &["bootstrap"]));

    assert!(is_symlink(&home.app_dir("kitty").join("kitty.conf")));
    let content = fs::read_to_string(real).expect("expected dotfile");
    assert!(content.contains("font_size 12") && content.contains("include yaswitch.conf"));
}

#[test]
fn a_dangling_symlink_is_filled_in_rather_than_replaced() {
    let home = SandboxHome::with_apps("link-dangling", &["kitty"]);
    let dotfiles = home.root.join("dotfiles");
    fs::create_dir_all(&dotfiles).expect("expected dotfiles dir");
    let link = home.app_dir("kitty").join("yaswitch.conf");
    symlink("../../dotfiles/theme.conf", &link).expect("expected symlink");

    ok(run(&home, &["apply", "--theme", &fixture(), "--no-reload"]));

    assert!(is_symlink(&link));
    assert!(dotfiles.join("theme.conf").exists());
}

#[test]
fn two_apps_sharing_one_directory_apply_cleanly() {
    let home = SandboxHome::with_apps("link-shared", &["gtk-3.0"]);
    symlink("gtk-3.0", home.app_dir("gtk-4.0")).expect("expected symlink");

    ok(run(&home, &["bootstrap"]));
    ok(run(&home, &["apply", "--theme", &fixture(), "--no-reload"]));
    assert!(home.read("gtk-3.0/yaswitch.css").contains("#000000"));
}

#[test]
fn a_sandbox_that_links_outside_its_root_is_refused() {
    let outside = SandboxHome::with_apps("link-outside-real", &["kitty"]);
    let before = outside.read("kitty/kitty.conf");

    let by_dir = SandboxHome::new("link-outside-dir");
    symlink(outside.app_dir("kitty"), by_dir.app_dir("kitty")).expect("expected symlink");
    fails_with(run(&by_dir, &["bootstrap"]), "PATH_OUTSIDE_ALLOWED_ROOT");

    let by_file = SandboxHome::with_apps("link-outside-file", &["kitty"]);
    let config = by_file.app_dir("kitty").join("kitty.conf");
    fs::remove_file(&config).expect("expected removal");
    symlink(outside.app_dir("kitty").join("kitty.conf"), &config).expect("expected symlink");
    fails_with(run(&by_file, &["bootstrap"]), "PATH_OUTSIDE_ALLOWED_ROOT");

    assert_eq!(outside.read("kitty/kitty.conf"), before);
    assert!(!outside.exists("kitty/yaswitch.conf"));
}

#[test]
fn rewriting_keeps_the_file_mode_and_new_files_are_not_executable() {
    let home = SandboxHome::with_apps("modes", &["kitty"]);
    let config = home.app_dir("kitty").join("kitty.conf");
    fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).expect("expected chmod");

    ok(run(&home, &["bootstrap"]));

    assert_eq!(mode(&config), 0o600);
    let payload = mode(&home.app_dir("kitty").join("yaswitch.conf"));
    assert_eq!(payload & 0o600, 0o600);
    assert_eq!(payload & 0o133, 0);
}

// --- unreadable configs ---

#[test]
fn a_config_that_is_not_utf8_is_never_overwritten() {
    let home = SandboxHome::with_apps("non-utf8", &["kitty"]);
    let config = home.app_dir("kitty").join("kitty.conf");
    let original = b"font_family Caf\xe9\n";
    fs::write(&config, original).expect("expected write");

    fails_with(run(&home, &["bootstrap"]), "TRANSACTION_IO_FAILED");

    assert_eq!(fs::read(&config).expect("expected read"), original);
}

#[test]
fn an_unreadable_config_is_never_overwritten() {
    let home = SandboxHome::with_apps("unreadable", &["kitty"]);
    let config = home.app_dir("kitty").join("kitty.conf");
    fs::set_permissions(&config, fs::Permissions::from_mode(0o200)).expect("expected chmod");
    if fs::read(&config).is_ok() {
        return; // root reads everything
    }

    fails_with(run(&home, &["bootstrap"]), "TRANSACTION_IO_FAILED");

    fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).expect("expected chmod");
    assert_eq!(home.read("kitty/kitty.conf"), "font_size 12\n");
}

// --- crash recovery ---

#[test]
fn a_lock_file_left_by_a_killed_process_does_not_block() {
    let home = SandboxHome::with_apps("stale-lock", &["kitty"]);
    let locks = home.state_dir().join("locks");
    fs::create_dir_all(&locks).expect("expected lock dir");
    fs::write(locks.join("apply.lock"), "").expect("expected lock file");

    ok(run(&home, &["apply", "--theme", &fixture(), "--no-reload"]));
}

#[test]
fn applying_repeatedly_does_not_accumulate_state() {
    let home = SandboxHome::with_apps("growth", &["kitty"]);
    write_theme(&themes_dir(&home).join("a"), "A", "#0A0A0A");
    write_theme(&themes_dir(&home).join("b"), "B", "#0B0B0B");

    for _ in 0..6 {
        ok(run(&home, &["cycle", "--no-reload"]));
    }

    let left = fs::read_dir(home.state_dir().join("transactions"))
        .map(Iterator::count)
        .unwrap_or_default();
    assert_eq!(left, 0, "regenerated files need no lasting backup");
}

#[test]
fn bootstrap_keeps_a_backup_of_the_users_config() {
    let home = SandboxHome::with_apps("bootstrap-backup", &["kitty"]);
    ok(run(&home, &["bootstrap"]));
    ok(run(&home, &["apply", "--theme", &fixture(), "--no-reload"]));

    let backups: Vec<String> = fs::read_dir(home.state_dir().join("transactions"))
        .expect("expected transactions")
        .flatten()
        .flat_map(|tx| fs::read_dir(tx.path().join("backups")).expect("expected backups"))
        .flatten()
        .map(|file| fs::read_to_string(file.path()).expect("expected backup"))
        .collect();
    assert_eq!(backups, ["font_size 12\n"]);
}

// --- wallpaper paths ---

#[test]
fn a_missing_wallpaper_stops_the_apply_before_any_write() {
    let home = SandboxHome::with_apps("no-wallpaper", &["kitty", "sway"]);
    let theme = home.root.join("theme");
    write_theme(&theme, "Broken", "#123456");
    fs::remove_file(theme.join("wallpaper.png")).expect("expected removal");

    fails_with(
        run(
            &home,
            &["apply", "--theme", &theme.to_string_lossy(), "--no-reload"],
        ),
        "WALLPAPER_PATH_MISSING",
    );
    assert!(!home.exists("kitty/yaswitch.conf"));
}

#[test]
fn a_relative_theme_path_is_rendered_absolute() {
    let home = SandboxHome::with_apps("relative-theme", &["sway"]);
    write_theme(&home.root.join("mine"), "Mine", "#123456");

    ok(
        yaswitch(&home, &["apply", "--theme", "mine", "--no-reload"])
            .current_dir(&home.root)
            .output()
            .expect("expected a run"),
    );

    let expected = home.root.join("mine/wallpaper.png");
    assert!(
        home.read("sway/yaswitch.conf")
            .contains(&*expected.to_string_lossy())
    );
}

// --- reload ---

/// A stand-in `swaymsg` that logs its last argument, and a process playing the
/// sway that owns the socket.
struct FakeSway {
    bin: PathBuf,
    log: PathBuf,
    socket: String,
    owner: Child,
}

impl FakeSway {
    fn new(home: &SandboxHome, owner_home: &Path, body: &str) -> Self {
        let bin = home.root.join("bin");
        let log = home.root.join("swaymsg.log");
        fs::create_dir_all(&bin).expect("expected bin dir");
        fs::write(
            bin.join("swaymsg"),
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$2\" >> '{}'\n{body}\n",
                log.display()
            ),
        )
        .expect("expected fake swaymsg");
        fs::set_permissions(bin.join("swaymsg"), fs::Permissions::from_mode(0o755))
            .expect("expected chmod");

        let owner = Command::new("sleep")
            .arg("30")
            .env("HOME", owner_home)
            .spawn()
            .expect("expected owner process");
        let socket = format!("/nonexistent/sway-ipc.1000.{}.sock", owner.id());
        std::thread::sleep(Duration::from_millis(100));
        Self {
            bin,
            log,
            socket,
            owner,
        }
    }

    fn apply(&self, home: &SandboxHome, extra: &[&str]) -> Output {
        let theme = fixture();
        let mut args = vec!["apply", "--theme", &theme, "--only", "sway"];
        args.extend(extra);
        yaswitch(home, &args)
            .env("SWAYSOCK", &self.socket)
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin.display()))
            .output()
            .expect("expected a run")
    }

    fn sent(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }
}

impl Drop for FakeSway {
    fn drop(&mut self) {
        let _ = self.owner.kill();
        let _ = self.owner.wait();
    }
}

#[test]
fn a_sandboxed_run_never_talks_to_another_homes_sway() {
    let home = SandboxHome::with_apps("ipc-foreign", &["sway"]);
    let other = SandboxHome::new("ipc-foreign-owner");
    let sway = FakeSway::new(&home, &other.root, "exit 0");

    let report: serde_json::Value =
        serde_json::from_str(&ok(sway.apply(&home, &["--json"]))).expect("expected json");

    assert_eq!(sway.sent(), "", "swaymsg must not run at all");
    assert!(
        report["reason_codes"]
            .to_string()
            .contains("COMPOSITOR_SOCKET_UNAVAILABLE")
    );
}

#[test]
fn a_sway_in_this_home_receives_colours_and_wallpaper() {
    let home = SandboxHome::with_apps("ipc-own", &["sway"]);
    let sway = FakeSway::new(&home, &home.root, "echo noise; exit 0");

    let report: serde_json::Value =
        serde_json::from_str(&ok(sway.apply(&home, &["--json"]))).expect("expected clean json");

    assert!(sway.sent().contains("client.focused "));
    assert!(sway.sent().contains("output * bg "));
    assert_eq!(report["summary"]["failed_actions"], 0);
    let actions = report["actions"].as_array().expect("expected actions");
    assert!(actions.iter().all(|a| a["action_status"] == "applied"));
}

#[test]
fn a_rejected_reload_is_visible_in_both_reports() {
    let home = SandboxHome::with_apps("ipc-reject", &["sway"]);
    let sway = FakeSway::new(&home, &home.root, "exit 2");

    let human = ok(sway.apply(&home, &[]));
    assert!(human.contains("reload failed: sway"), "{human}");

    let json: serde_json::Value =
        serde_json::from_str(&ok(sway.apply(&home, &["--json"]))).expect("expected json");
    assert_eq!(json["summary"]["failed_actions"], 1);
    assert!(json["reason_codes"].to_string().contains("RELOAD_FAILED"));
}

#[test]
fn a_hanging_swaymsg_is_given_up_on() {
    let home = SandboxHome::with_apps("ipc-hang", &["sway"]);
    let sway = FakeSway::new(&home, &home.root, "exec sleep 8");

    let started = Instant::now();
    let human = ok(sway.apply(&home, &[]));

    assert!(started.elapsed() < Duration::from_secs(6));
    assert!(human.contains("reload failed: sway"), "{human}");
}

// --- active theme ---

#[test]
fn apply_records_the_active_theme_only_on_success() {
    let home = SandboxHome::with_apps("active-apply", &["kitty"]);
    let themes = themes_dir(&home);
    for name in ["a", "b", "c"] {
        write_theme(&themes.join(name), name, "#0A0A0A");
    }
    let path = |name: &str| themes.join(name).to_string_lossy().to_string();

    ok(run(
        &home,
        &["apply", "--theme", &path("b"), "--no-reload", "--dry-run"],
    ));
    assert!(active_themes(&home).is_empty());

    ok(run(
        &home,
        &["apply", "--theme", &(path("b") + "/"), "--no-reload"],
    ));
    assert_eq!(active_themes(&home), ["b"]);

    fs::write(
        home.app_dir("kitty").join("yaswitch.conf"),
        b"\xff not utf-8",
    )
    .expect("expected write");
    fails_with(
        run(&home, &["apply", "--theme", &path("a"), "--no-reload"]),
        "TRANSACTION_IO_FAILED",
    );
    assert_eq!(active_themes(&home), ["b"]);
    fs::remove_file(home.app_dir("kitty").join("yaswitch.conf")).expect("expected removal");

    ok(run(&home, &["cycle", "--no-reload"]));
    assert_eq!(active_themes(&home), ["c"]);
}

#[test]
fn cycle_survives_a_deleted_active_theme_and_a_damaged_state_file() {
    let home = SandboxHome::with_apps("active-deleted", &["kitty"]);
    let themes = themes_dir(&home);
    for name in ["a", "b"] {
        write_theme(&themes.join(name), name, "#0A0A0A");
    }
    ok(run(&home, &["cycle", "--no-reload"]));
    assert_eq!(active_themes(&home), ["a"]);

    fs::remove_dir_all(themes.join("a")).expect("expected removal");
    ok(run(&home, &["cycle", "--no-reload"]));
    assert_eq!(active_themes(&home), ["b"]);

    fs::write(home.state_dir().join("cycle_state.json"), b"\xff").expect("expected write");
    ok(run(&home, &["cycle", "--no-reload"]));
    assert_eq!(active_themes(&home), ["b"]);
}

// --- broken themes ---

#[test]
fn a_broken_theme_is_skipped_and_named_on_stderr() {
    let home = SandboxHome::with_apps("broken-theme", &["kitty"]);
    let themes = themes_dir(&home);
    write_theme(&themes.join("good"), "Good", "#0A0A0A");
    write_theme(&themes.join("no-image"), "No image", "#0A0A0A");
    fs::remove_file(themes.join("no-image/wallpaper.png")).expect("expected removal");
    fs::create_dir_all(themes.join("bad-yaml")).expect("expected dir");
    fs::write(themes.join("bad-yaml/theme.yaml"), "{ nope").expect("expected write");

    let output = run(&home, &["list"]);
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let stdout = ok(output);

    assert_eq!(stdout.lines().count(), 1);
    assert!(stdout.contains("Good"));
    assert!(stderr.contains("bad-yaml") && stderr.contains("no-image"));
}

// --- commands that take no lock of their own, flags and links ---

#[test]
fn bootstrap_after_an_interrupted_bootstrap_wires_the_app() {
    let home = SandboxHome::with_apps("bootstrap-crash", &["kitty"]);
    let config = home.app_dir("kitty").join("kitty.conf");
    let wired = "font_size 12\n\n# yaswitch:begin\ninclude yaswitch.conf\n# yaswitch:end\n";
    let mut tx = yaswitch::core::transaction::Transaction::begin(&home.state_dir())
        .expect("expected transaction");
    tx.write_file_atomic(&config, wired)
        .expect("expected write");
    drop(tx);

    ok(run(&home, &["bootstrap"]));

    assert_eq!(home.read("kitty/kitty.conf"), wired);
}

#[test]
fn simultaneous_cycles_each_advance_one_theme() {
    let home = SandboxHome::with_apps("cycle-race", &["kitty"]);
    for slug in ["a", "b", "c", "d", "e", "f"] {
        write_theme(&themes_dir(&home).join(slug), slug, "#0A0A0A");
    }

    let runs: Vec<Child> = (0..5)
        .map(|_| {
            yaswitch(&home, &["cycle", "--no-reload"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .expect("expected a run")
        })
        .collect();
    for mut run in runs {
        assert!(run.wait().expect("expected an exit").success());
    }

    assert_eq!(active_themes(&home), ["e"]);
}

#[test]
fn the_active_theme_record_is_replaced_and_never_truncated() {
    let home = SandboxHome::with_apps("state-atomic", &["kitty"]);
    let themes = themes_dir(&home);
    write_theme(&themes.join("a"), "A", "#0A0A0A");
    write_theme(&themes.join("b"), "B", "#0B0B0B");
    ok(run(&home, &["cycle", "--no-reload"]));
    let old = home.root.join("old-state");
    fs::hard_link(home.state_dir().join("cycle_state.json"), &old).expect("expected link");

    ok(run(&home, &["cycle", "--no-reload"]));

    assert!(
        fs::read_to_string(old)
            .expect("expected state")
            .contains("themes/a")
    );
    assert_eq!(active_themes(&home), ["b"]);
}

#[test]
fn dry_run_is_refused_by_commands_that_cannot_honour_it() {
    let home = SandboxHome::new("dry-run-refused");
    let picture = "tests/fixtures/wallpapers/sample-a.png";
    for args in [
        &["install-themes", "--dry-run"][..],
        &["install-shortcut", "--dry-run"],
        &["new", "--wallpaper", picture, "--dry-run"],
    ] {
        fails_with(run(&home, args), "--dry-run");
    }
    assert!(!home.exists("yaswitch"));
}

#[test]
fn json_is_refused_where_stdout_would_not_be_one_json_document() {
    let home = SandboxHome::with_apps("json-refused", &["kitty"]);
    write_theme(&themes_dir(&home).join("a"), "A", "#0A0A0A");
    let theme = fixture();
    for args in [
        &["apply", "--theme", &theme, "--diff", "--json"][..],
        &["cycle", "--diff", "--json"],
        &["bootstrap", "--json"],
        &["install-themes", "--json"],
        &["install-shortcut", "--json"],
        &["validate-theme", &theme, "--json"],
    ] {
        let output = run(&home, args);
        assert!(output.stdout.is_empty(), "{args:?}");
        fails_with(output, "--json");
    }
    assert!(!home.exists("kitty/yaswitch.conf"));
}

#[test]
fn a_sandbox_whose_own_directories_link_outside_is_refused() {
    let outside = SandboxHome::new("own-link-real");
    for (label, link, args) in [
        ("themes", ".config/yaswitch/themes", ["install-themes"]),
        (
            "shortcuts",
            ".config/yaswitch/shortcuts",
            ["install-shortcut"],
        ),
    ] {
        let home = SandboxHome::new(label);
        let real = outside.root.join(label);
        fs::create_dir_all(&real).expect("expected dir");
        fs::create_dir_all(home.config_root().join("yaswitch")).expect("expected dir");
        symlink(&real, home.root.join(link)).expect("expected symlink");

        fails_with(run(&home, &args), "PATH_OUTSIDE_ALLOWED_ROOT");
        assert_eq!(fs::read_dir(&real).expect("expected dir").count(), 0);
    }
}

#[test]
fn reinstalling_the_shortcut_keeps_a_backup_of_an_edited_one() {
    let home = SandboxHome::new("shortcut-edited");
    ok(run(&home, &["install-shortcut"]));
    let file = home
        .config_root()
        .join("yaswitch/shortcuts/sway-cycle.conf");
    fs::write(&file, "bindsym Mod4+t exec yaswitch pick\n").expect("expected edit");

    ok(run(&home, &["install-shortcut"]));

    let kept = fs::read_dir(home.state_dir().join("transactions"))
        .expect("expected transactions")
        .flatten()
        .any(|tx| {
            fs::read_to_string(tx.path().join("backups/0.bak"))
                .is_ok_and(|text| text.contains("Mod4+t"))
        });
    assert!(kept);
}

#[test]
fn a_cycle_waits_for_a_slow_reload_of_the_previous_one() {
    let home = SandboxHome::with_apps("cycle-slow", &["sway"]);
    for name in ["a", "b", "c"] {
        write_theme(&themes_dir(&home).join(name), name, "#101010");
    }
    let bin = home.root.join("bin");
    fs::create_dir_all(&bin).expect("expected bin dir");
    let swaymsg = bin.join("swaymsg");
    fs::write(&swaymsg, "#!/bin/sh\nexec /usr/bin/env sleep 3\n").expect("expected stub");
    fs::set_permissions(&swaymsg, fs::Permissions::from_mode(0o755)).expect("expected chmod");
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").expect("expected PATH")
    );

    let start = || {
        Command::new(env!("CARGO_BIN_EXE_yaswitch"))
            .args(["cycle", "--only", "sway"])
            .env("HOME", &home.root)
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_STATE_HOME")
            .env_remove("XDG_CACHE_HOME")
            .env("PATH", &path)
            .env("SWAYSOCK", home.root.join("stub.sock"))
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("expected yaswitch to start")
    };
    let mut first = start();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let mut second = start();

    assert!(first.wait().expect("expected exit").success());
    assert!(second.wait().expect("expected exit").success());
    assert_eq!(active_themes(&home), ["b"]);
}
