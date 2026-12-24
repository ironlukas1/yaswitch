#[path = "support/evidence.rs"]
mod evidence;

#[path = "support/sandbox.rs"]
mod sandbox;

use std::fs;

use sandbox::{SandboxHome, theme_fixture};

/// Tapping the cycle key faster than an apply completes is normal use, so a
/// press that arrives mid-apply must wait rather than be silently dropped.
#[test]
fn rapid_consecutive_applies_all_land() {
    use std::sync::mpsc;
    use std::thread;

    let home = SandboxHome::with_apps("rapid-apply", &["kitty", "waybar"]);
    let theme = theme_fixture("valid-minimal");
    let (tx, rx) = mpsc::channel();

    let handles: Vec<_> = (0..4)
        .map(|_| {
            let root = home.root.clone();
            let theme = theme.clone();
            let tx = tx.clone();
            thread::spawn(move || {
                let output = std::process::Command::new(env!("CARGO_BIN_EXE_yaswitch"))
                    .args(["apply", "--theme", &theme.to_string_lossy(), "--no-reload"])
                    .arg("--root")
                    .arg(&root)
                    .output()
                    .expect("expected apply to run");
                tx.send((
                    output.status.success(),
                    String::from_utf8_lossy(&output.stderr).to_string(),
                ))
                .expect("expected result send");
            })
        })
        .collect();

    drop(tx);
    for handle in handles {
        handle.join().expect("expected apply thread to finish");
    }

    let results: Vec<_> = rx.iter().collect();
    assert_eq!(results.len(), 4);
    for (success, stderr) in &results {
        assert!(
            success,
            "a concurrent apply was dropped instead of queued: {stderr}"
        );
    }

    assert!(home.exists("kitty/yaswitch.conf"));
    assert!(home.exists("waybar/yaswitch.css"));
}

#[test]
fn e2e_apply_lock_contention() {
    let home = SandboxHome::with_apps("lock-contention", &["kitty"]);
    let lock_path = home.state_dir().join("locks").join("apply.lock");

    fs::create_dir_all(lock_path.parent().expect("lock path must have parent"))
        .expect("expected lock parent dir creation");
    let lock = fs::File::create(&lock_path).expect("expected lock file creation");
    lock.lock().expect("expected to hold the lock");

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_yaswitch"))
        .args([
            "apply",
            "--theme",
            &theme_fixture("valid-minimal").to_string_lossy(),
            "--no-reload",
            "--json",
        ])
        .arg("--root")
        .arg(&home.root)
        .output()
        .expect("expected apply command execution under lock contention");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("TRANSACTION_LOCK_BUSY"),
        "expected a lock-busy reason code, got: {stderr}"
    );

    assert!(
        !home.exists("kitty/yaswitch.conf"),
        "a contended apply must not write anything"
    );

    let proof = format!(
        "lock_contention_ok lock={} stderr_contains_busy=true no_partial_write=true",
        lock_path.display()
    );
    let _ = evidence::write_evidence("task-22-e2e-reliability-error.txt", &proof)
        .expect("expected evidence write for lock contention");
}
