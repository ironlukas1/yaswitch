#[path = "support/sandbox.rs"]
mod sandbox;

use std::fs;

use sandbox::{SandboxHome, theme_fixture};
use yaswitch::core::executor::{commit_writes, execute_plan, plan_bootstrap_writes, plan_writes};
use yaswitch::core::paths::RuntimePaths;
use yaswitch::core::planner::{PlannerOptions, build_preflight_plan};
use yaswitch::core::result::ReasonCode;

fn options_for(home: &SandboxHome, dry_run: bool) -> PlannerOptions {
    PlannerOptions {
        theme_dir: theme_fixture("valid-minimal").to_string_lossy().to_string(),
        config_root: home.config_root(),
        only: None,
        // Reloads shell out to pkill/swaymsg; tests stay off the real session.
        no_reload: true,
        home: home.root.clone(),
        dry_run,
    }
}

fn allowed_roots(home: &SandboxHome) -> Vec<std::path::PathBuf> {
    RuntimePaths::from_env_with_root(&Default::default(), Some(&home.root))
        .expect("expected sandbox runtime paths")
        .allowed_roots()
}

#[test]
fn apply_writes_the_palette_into_every_detected_app() {
    let home = SandboxHome::with_apps("apply-all", &["kitty", "waybar", "btop"]);
    let options = options_for(&home, false);
    let plan = build_preflight_plan(&options).expect("expected planning to succeed");

    let report = execute_plan(&plan, &options, &home.state_dir(), &allowed_roots(&home))
        .expect("expected apply to succeed");

    assert_eq!(report.status, "applied");
    assert!(home.read("kitty/yaswitch.conf").contains("background"));
    assert!(home.read("kitty/yaswitch.conf").contains("#000000"));
    assert!(home.read("waybar/yaswitch.css").contains("#000000"));
    assert!(home.read("btop/themes/yaswitch.theme").contains("main_bg"));
}

#[test]
fn apply_never_touches_an_app_that_is_not_installed() {
    let home = SandboxHome::with_apps("apply-absent", &["kitty"]);
    let options = options_for(&home, false);
    let plan = build_preflight_plan(&options).expect("expected planning to succeed");

    execute_plan(&plan, &options, &home.state_dir(), &allowed_roots(&home))
        .expect("expected apply to succeed");

    assert!(home.exists("kitty/yaswitch.conf"));
    assert!(!home.exists("rofi"));
    assert!(!home.exists("gtk-3.0"));
}

#[test]
fn apply_leaves_the_users_own_config_untouched() {
    let home = SandboxHome::with_apps("apply-untouched", &["kitty"]);
    let before = home.read("kitty/kitty.conf");

    let options = options_for(&home, false);
    let plan = build_preflight_plan(&options).expect("expected planning to succeed");
    execute_plan(&plan, &options, &home.state_dir(), &allowed_roots(&home))
        .expect("expected apply to succeed");

    assert_eq!(home.read("kitty/kitty.conf"), before);
}

#[test]
fn dry_run_writes_nothing() {
    let home = SandboxHome::with_apps("apply-dry-run", &["kitty"]);
    let options = options_for(&home, true);
    let plan = build_preflight_plan(&options).expect("expected planning to succeed");

    let report = execute_plan(&plan, &options, &home.state_dir(), &allowed_roots(&home))
        .expect("expected dry run to succeed");

    assert_eq!(report.status, "planned");
    assert!(!home.exists("kitty/yaswitch.conf"));
}

#[test]
fn dry_run_diff_matches_what_apply_writes() {
    let home = SandboxHome::with_apps("apply-diff-parity", &["kitty", "waybar"]);
    let options = options_for(&home, true);
    let plan = build_preflight_plan(&options).expect("expected planning to succeed");

    let planned = plan_writes(&plan, &options).expect("expected planned writes");
    assert!(planned.iter().all(|write| write.diff().is_some()));

    let expected: Vec<(String, String)> = planned
        .iter()
        .map(|write| {
            (
                write.path.to_string_lossy().to_string(),
                write.after.clone(),
            )
        })
        .collect();

    let apply_options = options_for(&home, false);
    let apply_plan = build_preflight_plan(&apply_options).expect("expected planning to succeed");
    execute_plan(
        &apply_plan,
        &apply_options,
        &home.state_dir(),
        &allowed_roots(&home),
    )
    .expect("expected apply to succeed");

    for (path, content) in expected {
        assert_eq!(
            fs::read_to_string(&path).expect("expected applied file"),
            content,
            "dry-run preview and apply disagreed for {path}"
        );
    }
}

#[test]
fn apply_is_idempotent() {
    let home = SandboxHome::with_apps("apply-idempotent", &["kitty"]);
    let options = options_for(&home, false);
    let plan = build_preflight_plan(&options).expect("expected planning to succeed");

    execute_plan(&plan, &options, &home.state_dir(), &allowed_roots(&home))
        .expect("expected first apply");
    let first = home.read("kitty/yaswitch.conf");

    let second_writes = plan_writes(&plan, &options).expect("expected second planned writes");
    assert!(
        second_writes.iter().all(|write| write.is_noop()),
        "a second apply of the same theme should change nothing"
    );

    execute_plan(&plan, &options, &home.state_dir(), &allowed_roots(&home))
        .expect("expected second apply");
    assert_eq!(home.read("kitty/yaswitch.conf"), first);
}

#[test]
fn writes_outside_the_sandbox_are_rejected_and_rolled_back() {
    let home = SandboxHome::with_apps("apply-escape", &["kitty"]);
    let options = options_for(&home, false);
    let plan = build_preflight_plan(&options).expect("expected planning to succeed");
    let writes = plan_writes(&plan, &options).expect("expected planned writes");

    // An allow-list that covers nothing the plan wants to write.
    let error = commit_writes(
        &writes,
        &home.state_dir(),
        &[home.root.join("nowhere")],
        &home.root,
    )
    .expect_err("expected the sandbox check to reject the write");

    assert_eq!(error.code(), ReasonCode::PathOutsideAllowedRoot);
    assert!(!home.exists("kitty/yaswitch.conf"));
}

#[test]
fn bootstrap_wires_each_app_up_exactly_once() {
    let home = SandboxHome::with_apps("bootstrap-wire", &["kitty", "waybar", "btop"]);
    let options = options_for(&home, false);

    let writes = plan_bootstrap_writes(&options).expect("expected bootstrap planning");
    commit_writes(
        &writes,
        &home.state_dir(),
        &allowed_roots(&home),
        &home.root,
    )
    .expect("expected bootstrap to commit");

    let kitty = home.read("kitty/kitty.conf");
    assert!(kitty.contains("font_size 12"), "user config must survive");
    assert!(kitty.contains("# yaswitch:begin"));
    assert!(kitty.contains("include yaswitch.conf"));

    // CSS cannot parse `#` comments, so the marker has to be a block comment.
    let waybar = home.read("waybar/style.css");
    assert!(waybar.contains("/* yaswitch:begin */"));
    assert!(waybar.contains("@import \"yaswitch.css\";"));

    let btop = home.read("btop/btop.conf");
    assert!(btop.contains("themes/yaswitch.theme"));

    // The include must resolve immediately; GTK treats a missing @import as a
    // parse error, which would break the app until the first apply.
    assert!(home.exists("kitty/yaswitch.conf"));
    assert!(home.exists("waybar/yaswitch.css"));
    assert!(home.exists("btop/themes/yaswitch.theme"));

    let second = plan_bootstrap_writes(&options).expect("expected second bootstrap planning");
    assert!(
        second.iter().all(|write| write.is_noop()),
        "bootstrap must be idempotent"
    );
}

#[test]
fn sway_ipc_directives_carry_literal_colours_only() {
    let home = SandboxHome::with_apps("sway-ipc", &["sway"]);
    let options = options_for(&home, false);
    let plan = build_preflight_plan(&options).expect("expected planning to succeed");

    execute_plan(&plan, &options, &home.state_dir(), &allowed_roots(&home))
        .expect("expected apply to succeed");

    let payload = home.read("sway/yaswitch.conf");
    let directives = yaswitch::core::executor::sway_ipc_directives(&payload);

    assert!(
        directives.iter().any(|line| line.starts_with("client.")),
        "expected colour directives"
    );
    assert!(
        directives.iter().any(|line| line.starts_with("output ")),
        "expected a wallpaper directive"
    );

    // sway resolves `$var` against its loaded config, which still holds the
    // previous theme, so replaying a variable would apply stale colours.
    for directive in &directives {
        assert!(
            !directive.contains('$'),
            "directive replayed over IPC must not reference a config variable: {directive}"
        );
    }

    // `set $...` lines stay in the file for readability but are never replayed.
    assert!(payload.contains("set $ya_base00"));
    assert!(!directives.iter().any(|line| line.starts_with("set ")));
}

#[test]
fn bootstrap_status_is_reported_per_app() {
    let home = SandboxHome::with_apps("bootstrap-status", &["kitty"]);
    let kitty = yaswitch::apps::registry::find("kitty").expect("expected kitty in the registry");

    assert!(!kitty.bootstrap_is_wired(&home.config_root()));

    let options = options_for(&home, false);
    let writes = plan_bootstrap_writes(&options).expect("expected bootstrap planning");
    commit_writes(
        &writes,
        &home.state_dir(),
        &allowed_roots(&home),
        &home.root,
    )
    .expect("expected bootstrap to commit");

    assert!(kitty.bootstrap_is_wired(&home.config_root()));
}

/// Both expected strings were checked against a real sway: they are the forms
/// that reach swaybg as the original path.
#[test]
fn a_wallpaper_path_with_special_characters_is_quoted_for_sway() {
    let home = SandboxHome::with_apps("sway-quoting", &["sway"]);
    let theme = home.root.join("a b;c,$(x)'\"\\");
    sandbox::write_theme(&theme, "Odd", "#123456");
    let options = PlannerOptions {
        theme_dir: theme.to_string_lossy().to_string(),
        ..options_for(&home, false)
    };
    let plan = build_preflight_plan(&options).expect("expected planning to succeed");
    execute_plan(&plan, &options, &home.state_dir(), &allowed_roots(&home))
        .expect("expected apply to succeed");

    let payload = home.read("sway/yaswitch.conf");
    let in_file = r#"a\\ b\\;c\\,\\$''\\(x\\)\\'\\\"\\\\/wallpaper.png" fill"#;
    assert!(payload.contains(in_file), "{payload}");

    let over_ipc = r#"a\ b\;c\,\$''\(x\)\'\"\\/wallpaper.png" fill"#;
    let directives = yaswitch::core::executor::sway_ipc_directives(&payload);
    assert!(
        directives.iter().any(|line| line.contains(over_ipc)),
        "{directives:?}"
    );
}
