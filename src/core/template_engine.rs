use std::collections::HashMap;

use crate::core::result::{ReasonCode, YaswitchError};

const BEGIN_MARKER: &str = "yaswitch:begin";
const END_MARKER: &str = "yaswitch:end";

/// Comment syntax of the file a managed block is injected into. CSS and rasi
/// files reject `#` comments, so the marker has to match the host language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentStyle {
    /// `# yaswitch:begin` — kitty, sway, btop, ghostty, fuzzel.
    Hash,
    /// `/* yaswitch:begin */` — GTK CSS, waybar CSS, rofi rasi.
    Block,
    /// `-- yaswitch:begin` — neovim Lua.
    Lua,
}

impl CommentStyle {
    #[must_use]
    fn wrap(self, marker: &str) -> String {
        match self {
            Self::Hash => format!("# {marker}"),
            Self::Block => format!("/* {marker} */"),
            Self::Lua => format!("-- {marker}"),
        }
    }
}

pub fn render_template(
    template: &str,
    context: &HashMap<String, String>,
) -> Result<String, YaswitchError> {
    let mut rendered = template.to_owned();

    for (key, value) in context {
        let placeholder = format!("{{{{{key}}}}}");
        rendered = rendered.replace(&placeholder, value);
    }

    let mut unresolved_keys = Vec::new();
    let mut current = rendered.as_str();
    while let Some(open_idx) = current.find("{{") {
        let after_open = &current[open_idx + 2..];
        if let Some(close_idx) = after_open.find("}}") {
            let key = after_open[..close_idx].trim();
            if !key.is_empty() {
                unresolved_keys.push(key.to_string());
            }
            current = &after_open[close_idx + 2..];
        } else {
            break;
        }
    }

    if !unresolved_keys.is_empty() {
        unresolved_keys.sort();
        unresolved_keys.dedup();
        return Err(YaswitchError::new(
            ReasonCode::TemplateKeyMissing,
            format!("missing template keys: {}", unresolved_keys.join(", ")),
        ));
    }

    Ok(rendered)
}

pub fn inject_managed_block(
    original: &str,
    managed_content: &str,
    allow_append: bool,
    comment: CommentStyle,
) -> Result<String, YaswitchError> {
    let begin = comment.wrap(BEGIN_MARKER);
    let end = comment.wrap(END_MARKER);
    let replacement = format!("{begin}\n{}\n{end}", managed_content.trim_end());

    if let Some(begin_idx) = original.find(&begin) {
        let remainder = &original[begin_idx + begin.len()..];
        if let Some(end_rel_idx) = remainder.find(&end) {
            let end_idx = begin_idx + begin.len() + end_rel_idx + end.len();
            let mut output = String::new();
            output.push_str(&original[..begin_idx]);
            output.push_str(&replacement);
            output.push_str(&original[end_idx..]);
            return Ok(output);
        }
    }

    if allow_append {
        if original.trim().is_empty() {
            Ok(format!("{replacement}\n"))
        } else {
            Ok(format!("{}\n\n{replacement}\n", original.trim_end()))
        }
    } else {
        Err(YaswitchError::new(
            ReasonCode::MarkerNotFoundAppendDisabled,
            "managed marker block not found and append is disabled",
        ))
    }
}

/// Whether a file already carries a yaswitch managed block.
#[must_use]
pub fn has_managed_block(content: &str, comment: CommentStyle) -> bool {
    content.contains(&comment.wrap(BEGIN_MARKER))
}

/// Read back the value of a `key = value` line, if present and uncommented.
#[must_use]
pub fn read_config_key(content: &str, key: &str) -> Option<String> {
    content.lines().find_map(|line| {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            return None;
        }
        let rest = trimmed.strip_prefix(key)?;
        let value = rest.trim_start().strip_prefix('=')?;
        Some(value.trim().to_string())
    })
}

/// Rewrite a `key = value` line in place, preserving everything around it.
/// Used for settings that have no include mechanism (btop's `color_theme`).
pub fn set_config_key(original: &str, key: &str, value: &str) -> Result<String, YaswitchError> {
    let mut lines: Vec<String> = original.lines().map(str::to_string).collect();
    let mut replaced = false;

    for line in &mut lines {
        let trimmed = line.trim_start();
        let is_key = trimmed
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='));
        if is_key && !trimmed.starts_with('#') {
            *line = format!("{key} = {value}");
            replaced = true;
            break;
        }
    }

    if !replaced {
        return Err(YaswitchError::new(
            ReasonCode::MarkerNotFoundAppendDisabled,
            format!("config key '{key}' not found; cannot set it safely"),
        ));
    }

    let mut output = lines.join("\n");
    if original.ends_with('\n') {
        output.push('\n');
    }
    Ok(output)
}
