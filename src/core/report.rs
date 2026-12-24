use serde::Serialize;

use crate::core::planner::{ActionStatus, ActionType, PreflightPlan, RiskLevel};
use crate::core::result::{ReasonCode, YaswitchError};

impl ApplyReport {
    /// Every file landed; reloads report for themselves.
    pub fn mark_written(&mut self) {
        for action in &mut self.actions {
            if action.action_status == ActionStatus::Planned
                && action.action_type != ActionType::Reload
            {
                action.action_status = ActionStatus::Applied;
            }
        }
    }

    pub fn mark_reloaded(&mut self, action_id: &str) {
        if let Some(action) = self.actions.iter_mut().find(|a| a.id == action_id) {
            action.action_status = ActionStatus::Applied;
        }
    }

    /// Record that an app's files were written but the running process could
    /// not be told to re-read them. The apply itself still succeeded.
    pub fn mark_reload_failed(&mut self, action_id: &str, app_id: &str, detail: &str) {
        self.summary.failed_actions += 1;
        self.explain(
            action_id,
            ActionStatus::Failed,
            ReasonCode::ReloadFailed,
            format!("{detail}; {app_id} config was written, so restart {app_id} to see it."),
        );
    }

    /// Record a reload that was not attempted because the session it would
    /// reach is missing or is not the one this run is for.
    pub fn mark_reload_skipped(&mut self, action_id: &str, detail: &str) {
        self.summary.skipped_actions += 1;
        self.explain(
            action_id,
            ActionStatus::Skipped,
            ReasonCode::CompositorSocketUnavailable,
            detail.to_string(),
        );
    }

    fn explain(&mut self, action_id: &str, status: ActionStatus, code: ReasonCode, note: String) {
        let code = code.as_str().to_string();
        if let Some(action) = self.actions.iter_mut().find(|a| a.id == action_id) {
            action.action_status = status;
            action.reason_code = Some(code.clone());
            action.remediation_note = Some(note);
        }

        if !self.reason_codes.contains(&code) {
            self.reason_codes.push(code);
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ReportSummary {
    pub planned_actions: usize,
    pub high_risk_actions: usize,
    pub skipped_actions: usize,
    pub failed_actions: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApplyReport {
    pub status: String,
    pub reason_codes: Vec<String>,
    pub actions: Vec<super::planner::PlanAction>,
    pub summary: ReportSummary,
}

pub fn build_report_from_plan(plan: &PreflightPlan, status: &str) -> ApplyReport {
    let mut reason_codes = vec![plan.reason_code.clone()];
    for action in &plan.actions {
        if let Some(reason_code) = &action.reason_code
            && !reason_codes.contains(reason_code)
        {
            reason_codes.push(reason_code.clone());
        }
    }

    let high_risk_actions = plan
        .actions
        .iter()
        .filter(|action| action.risk_level == RiskLevel::High)
        .count();

    let skipped_actions = plan
        .actions
        .iter()
        .filter(|action| action.action_status == ActionStatus::Skipped)
        .count();

    ApplyReport {
        status: status.to_string(),
        reason_codes,
        actions: plan.actions.clone(),
        summary: ReportSummary {
            planned_actions: plan.actions.len(),
            high_risk_actions,
            skipped_actions,
            failed_actions: 0,
        },
    }
}

pub fn report_to_json(report: &ApplyReport) -> Result<String, YaswitchError> {
    serde_json::to_string_pretty(report).map_err(|error| {
        YaswitchError::new(
            ReasonCode::ReportSerializationFailed,
            format!("failed to serialize apply report: {error}"),
        )
    })
}
