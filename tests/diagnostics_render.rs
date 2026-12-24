#[path = "support/sandbox.rs"]
mod sandbox;

use sandbox::{SandboxHome, theme_fixture};
use yaswitch::core::planner::{PlannerOptions, build_preflight_plan};
use yaswitch::core::report::build_report_from_plan;
use yaswitch::ui::diagnostics::render_diagnostics_text;

#[test]
fn diagnostics_render_contains_reason_codes() {
    let home = SandboxHome::with_apps("diagnostics", &["kitty", "rofi"]);
    let options = PlannerOptions {
        theme_dir: theme_fixture("valid-minimal").to_string_lossy().to_string(),
        config_root: home.config_root(),
        only: None,
        dry_run: true,
        no_reload: false,
        home: home.root.clone(),
    };

    let plan = build_preflight_plan(&options).expect("expected planner success");
    let report = build_report_from_plan(&plan, "planned");
    let rendered = render_diagnostics_text(&report);

    assert!(rendered.contains("reason_codes:"));
    assert!(rendered.contains("SKIP_RELOAD_UNSUPPORTED"));
    assert!(rendered.contains("SKIP_TARGET_OPTIONAL"));
    assert!(rendered.contains("remediation_note="));
    assert!(rendered.contains("remediation_command="));
}
