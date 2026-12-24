//! Reload signals must never escape the home they belong to.
//!
//! `pkill -x waybar` matches by name alone, so a sandboxed run used to signal
//! the real session's bar as well. These tests pin the replacement behaviour.

#[path = "support/sandbox.rs"]
mod sandbox;

use std::path::Path;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

use sandbox::SandboxHome;
use yaswitch::core::executor::signal_processes;

/// A long-lived process with a chosen `$HOME`, standing in for a running app.
fn spawn_with_home(home: &Path) -> Child {
    Command::new("sleep")
        .arg("30")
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
        signal_processes("sleep", "TERM", &mine.root).expect("expected the /proc scan to work");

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
        signal_processes("sleep", "TERM", &empty.root).expect("expected the /proc scan to work");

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
