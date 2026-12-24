#[path = "support/sandbox.rs"]
mod sandbox;

use sandbox::{SandboxHome, theme_fixture};
use yaswitch::core::planner::{ActionType, PlanStatus, PlannerOptions, build_preflight_plan};
use yaswitch::core::result::ReasonCode;

fn options_for(home: &SandboxHome) -> PlannerOptions {
    PlannerOptions {
        theme_dir: theme_fixture("valid-minimal").to_string_lossy().to_string(),
        config_root: home.config_root(),
        only: None,
        dry_run: true,
        no_reload: false,
        home: home.root.clone(),
    }
}

#[test]
fn planner_plans_every_detected_app_without_the_theme_naming_them() {
    let home = SandboxHome::with_apps("planner-detected", &["kitty", "waybar", "sway"]);
    let plan =
        build_preflight_plan(&options_for(&home)).expect("expected preflight planning to succeed");

    assert_eq!(plan.status, PlanStatus::Planned);
    assert!(plan.dry_run);

    let applied: Vec<&str> = plan
        .actions
        .iter()
        .filter(|action| action.action_type == ActionType::ApplyTarget)
        .map(|action| action.target.as_str())
        .collect();

    assert_eq!(applied, vec!["kitty", "waybar", "sway"]);
}

#[test]
fn planner_safe_skips_apps_that_are_not_installed() {
    let home = SandboxHome::with_apps("planner-partial", &["kitty"]);
    let plan = build_preflight_plan(&options_for(&home)).expect("expected planning to succeed");

    let skipped = plan
        .actions
        .iter()
        .find(|action| action.target == "rofi")
        .expect("expected an action for the absent rofi");

    assert_eq!(skipped.action_type, ActionType::SafeSkip);
    assert_eq!(
        skipped.reason_code.as_deref(),
        Some(ReasonCode::SkipTargetOptional.as_str())
    );
}

#[test]
fn planner_marks_apps_without_live_reload_as_safe_skip() {
    let home = SandboxHome::with_apps("planner-reload", &["kitty", "btop"]);
    let plan = build_preflight_plan(&options_for(&home)).expect("expected planning to succeed");

    let btop_reload = plan
        .actions
        .iter()
        .find(|action| action.id == "reload-btop")
        .expect("expected a reload action for btop");

    assert_eq!(btop_reload.action_type, ActionType::SafeSkip);
    assert_eq!(
        btop_reload.reason_code.as_deref(),
        Some(ReasonCode::SkipReloadUnsupported.as_str())
    );

    let kitty_reload = plan
        .actions
        .iter()
        .find(|action| action.id == "reload-kitty")
        .expect("expected a reload action for kitty");
    assert_eq!(kitty_reload.action_type, ActionType::Reload);
}

#[test]
fn sway_reloads_over_ipc_rather_than_reloading_its_config() {
    // A `swaymsg reload` resets input state, which breaks holding a modifier
    // while tapping the cycle key, and makes every bar re-layout.
    let home = SandboxHome::with_apps("planner-sway-ipc", &["sway"]);
    let plan = build_preflight_plan(&options_for(&home)).expect("expected planning to succeed");

    let reload = plan
        .actions
        .iter()
        .find(|action| action.id == "reload-sway")
        .expect("expected a sway reload action");

    assert_eq!(reload.action_type, ActionType::Reload);
    assert!(
        reload.expected_outcome.contains("IPC"),
        "expected an IPC reload, got: {}",
        reload.expected_outcome
    );
    assert!(!reload.expected_outcome.contains("reload"));
}

#[test]
fn a_sandboxed_run_still_plans_reloads() {
    // Sandboxed runs used to safe-skip signal reloads, which meant waybar and
    // kitty never recoloured in a nested session. They are planned now, and the
    // executor restricts the signal to processes with this run's $HOME.
    let home = SandboxHome::with_apps("planner-sandboxed", &["kitty", "sway"]);
    let plan = build_preflight_plan(&options_for(&home)).expect("expected planning to succeed");

    for id in ["reload-kitty", "reload-sway"] {
        let action = plan
            .actions
            .iter()
            .find(|action| action.id == id)
            .unwrap_or_else(|| panic!("expected a {id} action"));
        assert_eq!(action.action_type, ActionType::Reload, "{id}");
    }
}

#[test]
fn planner_omits_reload_actions_when_disabled() {
    let home = SandboxHome::with_apps("planner-no-reload", &["kitty"]);
    let mut options = options_for(&home);
    options.no_reload = true;

    let plan = build_preflight_plan(&options).expect("expected planning to succeed");

    assert!(
        !plan
            .actions
            .iter()
            .any(|action| action.action_type == ActionType::Reload)
    );
}

#[test]
fn planner_flags_apps_that_are_not_wired_up_yet() {
    let home = SandboxHome::with_apps("planner-unwired", &["kitty"]);
    let plan = build_preflight_plan(&options_for(&home)).expect("expected planning to succeed");

    let apply = plan
        .actions
        .iter()
        .find(|action| action.id == "apply-kitty")
        .expect("expected a kitty apply action");

    assert_eq!(
        apply.remediation_command.as_deref(),
        Some("yaswitch bootstrap")
    );
}

#[test]
fn planner_fails_when_no_supported_app_is_installed() {
    let home = SandboxHome::new("planner-empty");
    let error = build_preflight_plan(&options_for(&home))
        .expect_err("expected planning to fail with no apps present");

    assert_eq!(error.code(), ReasonCode::PlannerNoActions);
}

#[test]
fn planner_rejects_an_unknown_app_filter() {
    let home = SandboxHome::with_apps("planner-unknown-app", &["kitty"]);
    let mut options = options_for(&home);
    options.only = Some("does-not-exist".to_string());

    let error =
        build_preflight_plan(&options).expect_err("expected an unknown --only value to fail");

    assert_eq!(error.code(), ReasonCode::PlannerInvalidTarget);
}

#[test]
fn planner_limits_the_plan_to_a_single_app() {
    let home = SandboxHome::with_apps("planner-only", &["kitty", "waybar"]);
    let mut options = options_for(&home);
    options.only = Some("kitty".to_string());

    let plan = build_preflight_plan(&options).expect("expected planning to succeed");

    assert!(plan.actions.iter().all(|action| action.target == "kitty"));
}
