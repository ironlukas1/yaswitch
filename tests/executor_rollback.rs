#[path = "support/sandbox.rs"]
mod sandbox;

use std::fs;

use sandbox::{SandboxHome, theme_fixture};
use yaswitch::core::executor::{PendingWrite, commit_writes};
use yaswitch::core::paths::RuntimePaths;
use yaswitch::core::result::ReasonCode;

fn allowed_roots(home: &SandboxHome) -> Vec<std::path::PathBuf> {
    RuntimePaths::from_env_with_root(&Default::default(), Some(&home.root))
        .expect("expected sandbox runtime paths")
        .allowed_roots()
}

/// A write whose path escapes the sandbox, used to fail a batch mid-flight.
fn escaping_write(home: &SandboxHome) -> PendingWrite {
    PendingWrite {
        app_id: "kitty".to_string(),
        path: home.root.join("outside-the-sandbox.conf"),
        before: String::new(),
        after: "should never land".to_string(),
    }
}

#[test]
fn a_failed_write_rolls_the_whole_batch_back() {
    let home = SandboxHome::with_apps("rollback-batch", &["kitty", "waybar"]);
    let kitty_payload = home.app_dir("kitty").join("yaswitch.conf");
    fs::write(&kitty_payload, "original\n").expect("expected baseline payload");

    let writes = vec![
        PendingWrite {
            app_id: "kitty".to_string(),
            path: kitty_payload.clone(),
            before: "original\n".to_string(),
            after: "rewritten\n".to_string(),
        },
        escaping_write(&home),
    ];

    let error = commit_writes(
        &writes,
        &home.state_dir(),
        &allowed_roots(&home),
        &home.root,
    )
    .expect_err("expected the escaping write to abort the batch");

    assert_eq!(error.code(), ReasonCode::PathOutsideAllowedRoot);
    assert_eq!(
        fs::read_to_string(&kitty_payload).expect("expected payload to still exist"),
        "original\n",
        "the earlier write must be rolled back"
    );
}

#[test]
fn rollback_removes_files_that_did_not_exist_before() {
    let home = SandboxHome::with_apps("rollback-new-file", &["kitty"]);
    let kitty_payload = home.app_dir("kitty").join("yaswitch.conf");

    let writes = vec![
        PendingWrite {
            app_id: "kitty".to_string(),
            path: kitty_payload.clone(),
            before: String::new(),
            after: "new content\n".to_string(),
        },
        escaping_write(&home),
    ];

    commit_writes(
        &writes,
        &home.state_dir(),
        &allowed_roots(&home),
        &home.root,
    )
    .expect_err("expected the batch to fail");

    assert!(
        !kitty_payload.exists(),
        "a file created during a failed apply must not survive"
    );
}

#[test]
fn a_no_op_write_is_skipped_entirely() {
    let home = SandboxHome::with_apps("rollback-noop", &["kitty"]);
    let kitty_payload = home.app_dir("kitty").join("yaswitch.conf");
    fs::write(&kitty_payload, "same\n").expect("expected baseline payload");

    let writes = vec![PendingWrite {
        app_id: "kitty".to_string(),
        path: kitty_payload.clone(),
        before: "same\n".to_string(),
        after: "same\n".to_string(),
    }];

    let written = commit_writes(
        &writes,
        &home.state_dir(),
        &allowed_roots(&home),
        &home.root,
    )
    .expect("expected a no-op batch to succeed");

    assert_eq!(written, 0);
}

#[test]
fn the_theme_directory_is_never_written_to() {
    let home = SandboxHome::with_apps("rollback-theme-dir", &["kitty"]);
    let theme_dir = theme_fixture("valid-minimal");

    let before: Vec<_> = fs::read_dir(&theme_dir)
        .expect("expected theme fixture read")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name())
        .collect();

    let options = yaswitch::core::planner::PlannerOptions {
        theme_dir: theme_dir.to_string_lossy().to_string(),
        config_root: home.config_root(),
        only: None,
        dry_run: false,
        no_reload: true,
        home: home.root.clone(),
    };
    let plan = yaswitch::core::planner::build_preflight_plan(&options).expect("expected planning");
    yaswitch::core::executor::execute_plan(
        &plan,
        &options,
        &home.state_dir(),
        &allowed_roots(&home),
    )
    .expect("expected apply to succeed");

    let after: Vec<_> = fs::read_dir(&theme_dir)
        .expect("expected theme fixture read")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name())
        .collect();

    assert_eq!(before.len(), after.len(), "apply must not add theme files");
}
