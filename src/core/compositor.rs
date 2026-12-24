//! Sway session detection.
//!
//! yaswitch targets Sway (and swayfx) only. Everything here answers one
//! question: is there a Sway session we can talk to right now?

use std::env;

use crate::core::result::{ReasonCode, YaswitchError};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompositorEnv {
    pub sway_socket: Option<String>,
    pub xdg_current_desktop: Option<String>,
    pub xdg_session_desktop: Option<String>,
}

impl CompositorEnv {
    #[must_use]
    pub fn from_process() -> Self {
        Self {
            sway_socket: env::var("SWAYSOCK").ok(),
            xdg_current_desktop: env::var("XDG_CURRENT_DESKTOP").ok(),
            xdg_session_desktop: env::var("XDG_SESSION_DESKTOP").ok(),
        }
    }
}

/// A live Sway session is one with a usable `$SWAYSOCK`. The desktop strings
/// alone only tell us a session was started, not that it is reachable.
#[must_use]
pub fn is_sway_session(env: &CompositorEnv) -> bool {
    env.sway_socket
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
}

/// Whether the environment looks like Sway at all, socket or not.
#[must_use]
pub fn looks_like_sway(env: &CompositorEnv) -> bool {
    if is_sway_session(env) {
        return true;
    }

    [
        env.xdg_current_desktop.as_deref(),
        env.xdg_session_desktop.as_deref(),
    ]
    .into_iter()
    .flatten()
    .any(|value| value.to_ascii_lowercase().contains("sway"))
}

#[must_use]
pub fn detect_current_session() -> CompositorEnv {
    CompositorEnv::from_process()
}

/// Fail when there is no Sway socket to reload against.
pub fn require_sway_session(env: &CompositorEnv) -> Result<(), YaswitchError> {
    if is_sway_session(env) {
        return Ok(());
    }

    Err(YaswitchError::new(
        ReasonCode::CompositorSocketUnavailable,
        "no SWAYSOCK in the environment; yaswitch targets Sway sessions only",
    ))
}
