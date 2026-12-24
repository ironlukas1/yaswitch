use serde::Serialize;
use std::path::{Path, PathBuf};

use crate::apps::registry::{self, AppSpec, Reload};
use crate::core::result::{ReasonCode, YaswitchError};
use crate::core::theme_spec::load_theme_spec_from_dir;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanStatus {
    Planned,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionType {
    RenderTemplate,
    ApplyTarget,
    Reload,
    SafeSkip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionStatus {
    Planned,
    Applied,
    Skipped,
    Failed,
    RolledBack,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanAction {
    pub id: String,
    pub target: String,
    pub action_type: ActionType,
    pub risk_level: RiskLevel,
    pub expected_outcome: String,
    pub reason_code: Option<String>,
    pub action_status: ActionStatus,
    pub remediation_note: Option<String>,
    pub remediation_command: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreflightPlan {
    pub status: PlanStatus,
    pub dry_run: bool,
    pub reason_code: String,
    pub actions: Vec<PlanAction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannerOptions {
    pub theme_dir: String,
    /// Base config directory the plan writes under (`~/.config`, or the sandbox).
    pub config_root: PathBuf,
    /// Restrict the plan to a single registry app id. `None` means every app.
    pub only: Option<String>,
    pub dry_run: bool,
    /// Skip the reload step; useful when driving a session you do not own.
    pub no_reload: bool,
    /// Home directory this run belongs to. Reload signals are restricted to
    /// processes with this `$HOME`, so a sandboxed run cannot reach the real
    /// session's apps.
    pub home: PathBuf,
}

/// Apps this plan will actually write, in registry order.
pub fn selected_apps(options: &PlannerOptions) -> Result<Vec<&'static AppSpec>, YaswitchError> {
    if let Some(only) = &options.only {
        let app = registry::find(only).ok_or_else(|| {
            YaswitchError::new(
                ReasonCode::PlannerInvalidTarget,
                format!(
                    "unknown app '{only}'; known apps: {}",
                    registry::ids().join(", ")
                ),
            )
        })?;
        return Ok(vec![app]);
    }

    Ok(registry::APPS.iter().collect())
}

pub fn build_preflight_plan(options: &PlannerOptions) -> Result<PreflightPlan, YaswitchError> {
    // Loading validates the theme even though the plan only needs its presence.
    let _spec = load_theme_spec_from_dir(Path::new(&options.theme_dir))?;

    let apps = selected_apps(options)?;
    let config_root = options.config_root.as_path();
    let mut actions = Vec::new();

    for app in &apps {
        if !app.is_present(config_root) {
            actions.push(PlanAction {
                id: format!("skip-{}", app.id),
                target: app.id.to_string(),
                action_type: ActionType::SafeSkip,
                risk_level: RiskLevel::Low,
                expected_outcome: format!("{} is not installed here", app.id),
                reason_code: Some(ReasonCode::SkipTargetOptional.as_str().to_string()),
                action_status: ActionStatus::Skipped,
                remediation_note: Some(format!(
                    "No config directory at {}; nothing to theme.",
                    app.config_dir(config_root).display()
                )),
                remediation_command: None,
            });
            continue;
        }

        actions.push(PlanAction {
            id: format!("render-{}", app.id),
            target: app.id.to_string(),
            action_type: ActionType::RenderTemplate,
            risk_level: RiskLevel::Low,
            expected_outcome: format!("render {} palette", app.id),
            reason_code: None,
            action_status: ActionStatus::Planned,
            remediation_note: None,
            remediation_command: None,
        });

        let bootstrapped = app.bootstrap_is_wired(config_root);

        actions.push(PlanAction {
            id: format!("apply-{}", app.id),
            target: app.id.to_string(),
            action_type: ActionType::ApplyTarget,
            // yaswitch owns the payload file outright, so rewriting it can
            // never destroy user content.
            risk_level: RiskLevel::Low,
            expected_outcome: format!("write {}", app.payload_path(config_root).display()),
            reason_code: None,
            action_status: ActionStatus::Planned,
            remediation_note: if bootstrapped {
                None
            } else {
                Some(format!(
                    "{} is not wired up yet; the file is written but {} will not read it.",
                    app.id, app.id
                ))
            },
            remediation_command: if bootstrapped {
                None
            } else {
                Some("yaswitch bootstrap".to_string())
            },
        });
    }

    if actions
        .iter()
        .all(|action| action.action_type == ActionType::SafeSkip)
    {
        return Err(YaswitchError::new(
            ReasonCode::PlannerNoActions,
            format!(
                "no supported app configs found under {}",
                config_root.display()
            ),
        ));
    }

    if !options.no_reload {
        for app in &apps {
            if !app.is_present(config_root) {
                continue;
            }

            match app.reload {
                Reload::Manual(note) => actions.push(PlanAction {
                    id: format!("reload-{}", app.id),
                    target: app.id.to_string(),
                    action_type: ActionType::SafeSkip,
                    risk_level: RiskLevel::Low,
                    expected_outcome: format!("{} cannot reload in place", app.id),
                    reason_code: Some(ReasonCode::SkipReloadUnsupported.as_str().to_string()),
                    action_status: ActionStatus::Skipped,
                    remediation_note: Some(note.to_string()),
                    remediation_command: None,
                }),
                Reload::Signal { process, signal } => actions.push(PlanAction {
                    id: format!("reload-{}", app.id),
                    target: app.id.to_string(),
                    action_type: ActionType::Reload,
                    risk_level: RiskLevel::Low,
                    expected_outcome: format!("signal {signal} to running {process}"),
                    reason_code: None,
                    action_status: ActionStatus::Planned,
                    remediation_note: None,
                    remediation_command: None,
                }),
                Reload::Command(argv) => actions.push(PlanAction {
                    id: format!("reload-{}", app.id),
                    target: app.id.to_string(),
                    action_type: ActionType::Reload,
                    risk_level: RiskLevel::Medium,
                    expected_outcome: format!("run {}", argv.join(" ")),
                    reason_code: None,
                    action_status: ActionStatus::Planned,
                    remediation_note: None,
                    remediation_command: None,
                }),
                Reload::ColorScheme => {
                    let live = registry::is_login_home(&options.home);
                    actions.push(PlanAction {
                        id: format!("reload-{}", app.id),
                        target: app.id.to_string(),
                        action_type: if live {
                            ActionType::Reload
                        } else {
                            ActionType::SafeSkip
                        },
                        risk_level: RiskLevel::Low,
                        expected_outcome: "set the desktop light/dark preference".to_string(),
                        reason_code: (!live)
                            .then(|| ReasonCode::SkipReloadUnsupported.as_str().to_string()),
                        action_status: if live {
                            ActionStatus::Planned
                        } else {
                            ActionStatus::Skipped
                        },
                        remediation_note: Some(if live {
                            "Restart GTK 4 apps to see the new colors.".to_string()
                        } else {
                            "The preference is desktop-wide, so a sandboxed run leaves it alone."
                                .to_string()
                        }),
                        remediation_command: None,
                    });
                }
                Reload::SwayIpc => actions.push(PlanAction {
                    id: format!("reload-{}", app.id),
                    target: app.id.to_string(),
                    action_type: ActionType::Reload,
                    // No config reload, so nothing the user configured is re-run.
                    risk_level: RiskLevel::Low,
                    expected_outcome: "send colours and wallpaper over the sway IPC socket"
                        .to_string(),
                    reason_code: None,
                    action_status: ActionStatus::Planned,
                    remediation_note: None,
                    remediation_command: None,
                }),
            }
        }
    }

    Ok(PreflightPlan {
        status: PlanStatus::Planned,
        dry_run: options.dry_run,
        reason_code: if options.dry_run {
            ReasonCode::PlannerDryRun.as_str().to_string()
        } else {
            ReasonCode::PlannerReady.as_str().to_string()
        },
        actions,
    })
}
