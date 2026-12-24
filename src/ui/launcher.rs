use std::io::Write;
use std::process::{Command, Stdio};

use crate::core::result::{ReasonCode, YaswitchError};

pub fn pick_theme(names: &[(String, Option<String>)], launcher: &str) -> Result<Option<String>, YaswitchError> {
    let mut child = Command::new(launcher)
        .args(["--dmenu", "--prompt", "Theme: "])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().map_err(|error| YaswitchError::new(ReasonCode::PlannerInvalidTarget,
            format!("failed to start {launcher}: {error}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        for (name, icon) in names { let entry = if let Some(icon) = icon { format!("{name}\0icon\x1f{icon}") } else { name.clone() }; writeln!(stdin, "{entry}").map_err(|error| YaswitchError::new(
            ReasonCode::PlannerInvalidTarget, format!("failed to feed launcher: {error}")))?; }
    }
    let output = child.wait_with_output().map_err(|error| YaswitchError::new(
        ReasonCode::PlannerInvalidTarget, format!("launcher failed: {error}")))?;
    if !output.status.success() { return Ok(None); }
    Ok(String::from_utf8_lossy(&output.stdout).lines().next().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned))
}
