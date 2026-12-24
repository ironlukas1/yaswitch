//! Reload signals must never escape the home they belong to.
//!
//! `pkill -x waybar` matches by name alone, so a sandboxed run used to signal
//! the real session's bar as well. These tests pin the replacement behaviour.

#[path = "support/sandbox.rs"]
mod sandbox;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

use sandbox::SandboxHome;
use yaswitch::core::executor::signal_processes;

/// A process with a chosen `$HOME` that exits on USR1, standing in for a running app.
fn spawn_with_home(home: &Path) -> Child {
    Command::new("sh")
        .args(["-c", "trap 'exit 0' USR1; while :; do sleep 0.05; done"])
        .env("HOME", home)
        .spawn()
        .expect("expected to spawn a test process")
}

/// Whether the process exited within the timeout.
fn exited_within(child: &mut Child, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) => sleep(Duration::from_millis(50)),
            Err(_) => return false,
        }
    }
    false
}

#[test]
fn only_processes_in_the_target_home_are_signalled() {
    let mine = SandboxHome::new("reload-mine");
    let theirs = SandboxHome::new("reload-theirs");

    let mut inside = spawn_with_home(&mine.root);
    let mut outside = spawn_with_home(&theirs.root);
    sleep(Duration::from_millis(200));

    let signalled =
        signal_processes("sh", "USR1", &mine.root).expect("expected the /proc scan to work");

    assert_eq!(signalled, 1, "exactly one process should have matched");
    assert!(
        exited_within(&mut inside, Duration::from_secs(5)),
        "the process in the target home should have been signalled"
    );
    assert!(
        !exited_within(&mut outside, Duration::from_millis(300)),
        "a process in a different home must be left alone"
    );

    let _ = outside.kill();
    let _ = outside.wait();
}

#[test]
fn a_home_that_owns_nothing_signals_nothing() {
    let empty = SandboxHome::new("reload-empty");
    let theirs = SandboxHome::new("reload-bystander");

    let mut bystander = spawn_with_home(&theirs.root);
    sleep(Duration::from_millis(200));

    let signalled =
        signal_processes("sh", "USR1", &empty.root).expect("expected the /proc scan to work");

    assert_eq!(signalled, 0);
    assert!(!exited_within(&mut bystander, Duration::from_millis(300)));

    let _ = bystander.kill();
    let _ = bystander.wait();
}

#[test]
fn an_unknown_process_name_is_not_an_error() {
    let home = SandboxHome::new("reload-unknown");

    // An app that is not running is a normal state, not a failed reload.
    let signalled = signal_processes("definitely-not-running", "USR1", &home.root)
        .expect("expected a missing process to be handled cleanly");

    assert_eq!(signalled, 0);
}

/// Python kittens and a kitty that is still starting are also named `kitty`,
/// and USR1 would terminate them.
#[test]
fn a_process_that_the_signal_would_kill_is_left_alone() {
    let home = SandboxHome::new("reload-default-action");
    let mut helper = Command::new("sleep")
        .arg("30")
        .env("HOME", &home.root)
        .spawn()
        .expect("expected to spawn a test process");
    sleep(Duration::from_millis(200));

    let signalled =
        signal_processes("sleep", "USR1", &home.root).expect("expected the /proc scan to work");

    assert_eq!(signalled, 0);
    assert!(!exited_within(&mut helper, Duration::from_millis(300)));
    let _ = helper.kill();
    let _ = helper.wait();
}

#[test]
fn one_failing_process_does_not_stop_the_others_from_being_signalled() {
    let home = SandboxHome::with_apps("reload-one-fails", &["kitty"]);
    let bin = home.root.join("bin");
    fs::create_dir_all(&bin).expect("expected bin dir");
    std::os::unix::fs::symlink("/bin/sh", bin.join("kitty")).expect("expected a shell named kitty");
    let app = || {
        Command::new(bin.join("kitty"))
            .args(["-c", "trap 'exit 0' USR1; while :; do sleep 0.05; done"])
            .env("HOME", &home.root)
            .spawn()
            .expect("expected to spawn a test process")
    };
    let mut apps = [app(), app(), app()];
    sleep(Duration::from_millis(200));
    // The lowest PID is scanned first.
    apps.sort_by_key(Child::id);
    fs::write(
        bin.join("kill"),
        format!(
            "#!/bin/sh\n[ \"$2\" = {} ] && exit 1\nkill \"$@\"\n",
            apps[0].id()
        ),
    )
    .expect("expected fake kill");
    fs::set_permissions(bin.join("kill"), fs::Permissions::from_mode(0o755))
        .expect("expected chmod");

    let output = Command::new(env!("CARGO_BIN_EXE_yaswitch"))
        .args(["apply", "--theme"])
        .arg(sandbox::theme_fixture("valid-minimal"))
        .arg("--root")
        .arg(&home.root)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env_remove("SWAYSOCK")
        .output()
        .expect("expected a run");

    let exited: Vec<bool> = apps
        .iter_mut()
        .map(|app| exited_within(app, Duration::from_secs(1)))
        .collect();
    for app in &mut apps {
        let _ = app.kill();
        let _ = app.wait();
    }
    assert_eq!(exited, [false, true, true]);
    assert!(String::from_utf8_lossy(&output.stdout).contains("reload failed: kitty"));
}
