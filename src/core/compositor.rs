//! Sway session detection.
//!
//! yaswitch targets Sway (and swayfx) only. Everything here answers one
//! question: is there a Sway session we can talk to right now?

use std::env;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompositorEnv {
    pub sway_socket: Option<String>,
}

impl CompositorEnv {
    #[must_use]
    pub fn from_process() -> Self {
        Self {
            sway_socket: env::var("SWAYSOCK").ok(),
        }
    }
}

/// A live Sway session is one with a usable `$SWAYSOCK`.
#[must_use]
pub fn is_sway_session(env: &CompositorEnv) -> bool {
    env.sway_socket
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
}

#[must_use]
pub fn detect_current_session() -> CompositorEnv {
    CompositorEnv::from_process()
}
