//! Docs drift is easy to miss, so the claims that matter are asserted here.

use std::fs;
use std::process::Command;

use yaswitch::apps::registry;

#[test]
fn readme_documents_every_registry_app() {
    let readme = fs::read_to_string("README.md").expect("expected README");

    for app in registry::APPS {
        assert!(
            readme.contains(app.id),
            "README does not mention the '{}' app",
            app.id
        );
    }
}

#[test]
fn docs_do_not_advertise_compositors_we_dropped() {
    for path in [
        "README.md",
        "docs/shortcuts.md",
        "docs/integration/shortcuts.md",
        "docs/testing.md",
    ] {
        let content = fs::read_to_string(path)
            .unwrap_or_else(|error| panic!("expected {path}: {error}"))
            .to_lowercase();

        for dropped in ["hyprland", "niri", "dwl", "mangowm"] {
            assert!(
                !content.contains(dropped),
                "{path} still references the dropped compositor '{dropped}'"
            );
        }

        assert!(
            !content.contains("--compositor"),
            "{path} still documents the removed --compositor flag"
        );
    }
}

#[test]
fn docs_describe_the_schema_without_targets() {
    let readme = fs::read_to_string("README.md").expect("expected README");

    assert!(readme.contains("schema_version"));
    assert!(readme.contains("palette"));
    assert!(readme.contains("wallpaper"));
    assert!(
        !readme.contains("targets:"),
        "README still shows a `targets:` block"
    );
}

#[test]
fn the_example_theme_matches_the_current_schema() {
    let spec = yaswitch::core::theme_spec::load_theme_spec_from_dir("examples/themes/minimal")
        .expect("expected the shipped example theme to be valid");

    assert_eq!(spec.schema_version, 1);
}

#[test]
fn the_sandbox_script_is_executable_and_documented() {
    let script = fs::read_to_string("scripts/sandbox.sh").expect("expected the sandbox script");
    let testing = fs::read_to_string("docs/testing.md").expect("expected the testing doc");

    for command in ["init", "diff", "apply", "sway", "headless", "reset"] {
        assert!(
            script.contains(&format!("cmd_{command}")),
            "sandbox.sh is missing the '{command}' command"
        );
    }

    for referenced in ["init", "diff", "sway"] {
        assert!(
            testing.contains(&format!("sandbox.sh {referenced}")),
            "docs/testing.md does not show 'sandbox.sh {referenced}'"
        );
    }
}

#[test]
fn shortcut_docs_show_the_generated_binding() {
    let binding = yaswitch::core::cycle::CYCLE_SHORTCUT
        .lines()
        .find(|line| line.starts_with("bindsym "))
        .expect("expected a binding");
    for path in ["docs/shortcuts.md", "docs/integration/shortcuts.md"] {
        let content = fs::read_to_string(path).expect("expected the shortcut docs");
        assert!(
            content.contains(binding),
            "{path} does not show '{binding}'"
        );
    }
}

#[test]
fn the_sandbox_script_refuses_to_delete_a_directory_it_did_not_create() {
    let dir = std::env::temp_dir().join(format!("yaswitch-not-a-sandbox-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("expected a temp directory");
    fs::write(dir.join("precious"), "keep").expect("expected a file");

    let status = Command::new("scripts/sandbox.sh")
        .arg("reset")
        .env("YASWITCH_SANDBOX", &dir)
        .status()
        .expect("expected sandbox.sh to run");
    let survived = dir.join("precious").exists();
    fs::remove_dir_all(&dir).expect("expected cleanup to work");

    assert!(!status.success());
    assert!(survived);
}

/// `systemctl --user` finds the user manager through `$XDG_RUNTIME_DIR`, not the
/// bus, so an `exec` line copied from the real sway config would reach it.
#[test]
fn the_nested_session_gets_a_runtime_dir_of_its_own() {
    let dir = std::env::temp_dir().join(format!("yaswitch-nested-{}", std::process::id()));
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).expect("expected bin dir");
    for tool in ["dbus-run-session", "sway"] {
        let file = bin.join(tool);
        fs::write(
            &file,
            "#!/bin/sh\necho \"RUNTIME=$XDG_RUNTIME_DIR WL=$WAYLAND_DISPLAY SOCK=$SWAYSOCK\"\n",
        )
        .expect("expected fake tool");
        fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .expect("expected chmod");
    }

    let output = Command::new("bash")
        .args([
            "-c",
            ". scripts/sandbox.sh; BIN=true; run_nested_session wayland no",
        ])
        .env("YASWITCH_SANDBOX", dir.join("box"))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("XDG_RUNTIME_DIR", "/run/user/real")
        .env("WAYLAND_DISPLAY", "wayland-1")
        .env("SWAYSOCK", "/run/user/real/sway.sock")
        .output()
        .expect("expected sandbox.sh to run");
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    fs::remove_dir_all(&dir).expect("expected cleanup to work");

    let expected = format!(
        "RUNTIME={} WL=/run/user/real/wayland-1 SOCK=",
        dir.join("box/run").display()
    );
    assert!(stdout.lines().any(|line| line == expected), "{stdout}");
}
