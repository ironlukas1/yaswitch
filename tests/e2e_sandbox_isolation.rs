//! The guarantee the sandbox rests on: with `--root` set, nothing outside that
//! root is opened for writing, whatever the real environment looks like.

#[path = "support/evidence.rs"]
mod evidence;

#[path = "support/sandbox.rs"]
mod sandbox;

use std::process::Command;

use sandbox::{SandboxHome, theme_fixture};

fn real_home() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").map(std::path::PathBuf::from)
}

#[test]
fn a_sandboxed_apply_writes_only_inside_the_sandbox() {
    let home = SandboxHome::with_apps("isolation", &["kitty", "waybar", "sway", "btop"]);

    // Snapshot the real config dir so an escape would be visible.
    let real_config = real_home().map(|home| home.join(".config"));
    let before = real_config.as_ref().map(|path| snapshot_dir(path));

    let output = Command::new(env!("CARGO_BIN_EXE_yaswitch"))
        .args([
            "apply",
            "--theme",
            &theme_fixture("valid-minimal").to_string_lossy(),
            "--no-reload",
        ])
        .arg("--root")
        .arg(&home.root)
        .output()
        .expect("expected sandboxed apply to run");

    assert!(
        output.status.success(),
        "sandboxed apply failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    assert!(home.exists("kitty/yaswitch.conf"));
    assert!(home.exists("waybar/yaswitch.css"));

    if let (Some(real_config), Some(before)) = (real_config.as_ref(), before) {
        assert_eq!(
            before,
            snapshot_dir(real_config),
            "a sandboxed run must not change the real config directory"
        );
    }

    let _ = evidence::write_evidence(
        "sandbox-isolation.txt",
        &format!("sandboxed_apply_ok root={}", home.root.display()),
    )
    .expect("expected evidence write for sandbox isolation");
}

#[test]
fn bootstrap_is_also_sandboxed() {
    let home = SandboxHome::with_apps("isolation-bootstrap", &["kitty"]);
    let real_config = real_home().map(|home| home.join(".config/kitty"));
    let before = real_config
        .as_ref()
        .filter(|path| path.exists())
        .map(|path| snapshot_dir(path));

    let output = Command::new(env!("CARGO_BIN_EXE_yaswitch"))
        .arg("bootstrap")
        .arg("--root")
        .arg(&home.root)
        .output()
        .expect("expected sandboxed bootstrap to run");

    assert!(output.status.success());
    assert!(home.read("kitty/kitty.conf").contains("yaswitch"));

    if let (Some(real_config), Some(before)) = (real_config.as_ref(), before) {
        assert_eq!(
            before,
            snapshot_dir(real_config),
            "bootstrap must not touch the real kitty config"
        );
    }
}

/// Names and sizes of a directory's entries: enough to notice any write.
fn snapshot_dir(dir: &std::path::Path) -> Vec<(String, u64)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut snapshot: Vec<(String, u64)> = entries
        .filter_map(Result::ok)
        .map(|entry| {
            let len = entry.metadata().map(|meta| meta.len()).unwrap_or_default();
            (entry.file_name().to_string_lossy().to_string(), len)
        })
        .collect();

    snapshot.sort();
    snapshot
}
