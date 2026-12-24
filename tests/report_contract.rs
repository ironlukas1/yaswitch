#[path = "support/sandbox.rs"]
mod sandbox;

use sandbox::{SandboxHome, theme_fixture};
use yaswitch::core::planner::{PlannerOptions, build_preflight_plan};
use yaswitch::core::report::{build_report_from_plan, report_to_json};
use yaswitch::core::result::ReasonCode;

fn plan_for(home: &SandboxHome) -> yaswitch::core::planner::PreflightPlan {
    let options = PlannerOptions {
        theme_dir: theme_fixture("valid-minimal").to_string_lossy().to_string(),
        config_root: home.config_root(),
        only: None,
        dry_run: true,
        no_reload: false,
        home: home.root.clone(),
    };
    build_preflight_plan(&options).expect("expected planner to succeed")
}

#[test]
fn report_schema_contains_required_fields() {
    let home = SandboxHome::with_apps("report-schema", &["kitty", "rofi"]);
    let report = build_report_from_plan(&plan_for(&home), "planned");
    let json = report_to_json(&report).expect("expected report serialization");

    let parsed: serde_json::Value =
        serde_json::from_str(&json).expect("expected valid report json");
    assert_eq!(parsed["status"], "planned");
    assert!(parsed.get("actions").is_some());
    assert!(parsed.get("summary").is_some());
    assert!(parsed.get("reason_codes").is_some());
    assert!(parsed["summary"].get("skipped_actions").is_some());

    let actions = parsed["actions"]
        .as_array()
        .expect("expected report actions to be array");
    assert!(!actions.is_empty());
    for action in actions {
        assert!(action.get("action_status").is_some());
        assert!(action.get("remediation_note").is_some());
        assert!(action.get("remediation_command").is_some());
    }
}

#[test]
fn report_includes_reason_code_for_safe_skip() {
    let home = SandboxHome::with_apps("report-safe-skip", &["kitty", "rofi"]);
    let report = build_report_from_plan(&plan_for(&home), "planned");

    assert!(
        report
            .reason_codes
            .iter()
            .any(|code| code == ReasonCode::SkipReloadUnsupported.as_str())
    );

    let skip_action = report
        .actions
        .iter()
        .find(|action| {
            action.reason_code.as_deref() == Some(ReasonCode::SkipReloadUnsupported.as_str())
        })
        .expect("expected a safe-skip action in report");

    assert!(skip_action.remediation_note.is_some());
}

#[test]
fn a_failed_reload_is_reported_without_failing_the_apply() {
    let home = SandboxHome::with_apps("report-reload-failed", &["kitty"]);
    let mut report = build_report_from_plan(&plan_for(&home), "applied");

    report.mark_reload_failed("reload-kitty", "kitty", "kill failed");

    assert_eq!(report.status, "applied");
    assert!(
        report
            .reason_codes
            .iter()
            .any(|code| code == ReasonCode::ReloadFailed.as_str())
    );

    let action = report
        .actions
        .iter()
        .find(|action| action.id == "reload-kitty")
        .expect("expected the kitty reload action");
    assert!(
        action
            .remediation_note
            .as_deref()
            .is_some_and(|note| note.contains("restart"))
    );
}
