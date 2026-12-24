use yaswitch::core::compositor::{
    CompositorEnv, is_sway_session, looks_like_sway, require_sway_session,
};
use yaswitch::core::result::ReasonCode;

#[test]
fn detects_sway_from_socket_env() {
    let env = CompositorEnv {
        sway_socket: Some("/run/user/1000/sway-ipc.sock".to_string()),
        ..Default::default()
    };

    assert!(is_sway_session(&env));
    assert!(require_sway_session(&env).is_ok());
}

#[test]
fn an_empty_socket_is_not_a_session() {
    let env = CompositorEnv {
        sway_socket: Some(String::new()),
        ..Default::default()
    };

    assert!(!is_sway_session(&env));
}

#[test]
fn desktop_strings_alone_are_not_a_reachable_session() {
    let env = CompositorEnv {
        xdg_current_desktop: Some("sway".to_string()),
        ..Default::default()
    };

    assert!(looks_like_sway(&env));
    assert!(
        !is_sway_session(&env),
        "without a socket there is nothing to reload against"
    );
}

#[test]
fn a_non_sway_session_is_rejected() {
    let env = CompositorEnv {
        xdg_current_desktop: Some("Hyprland".to_string()),
        ..Default::default()
    };

    assert!(!looks_like_sway(&env));

    let error = require_sway_session(&env).expect_err("expected a non-sway session to be rejected");
    assert_eq!(error.code(), ReasonCode::CompositorSocketUnavailable);
}
