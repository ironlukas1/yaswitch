use yaswitch::core::compositor::{CompositorEnv, is_sway_session};

#[test]
fn detects_sway_from_socket_env() {
    let env = CompositorEnv {
        sway_socket: Some("/run/user/1000/sway-ipc.sock".to_string()),
    };

    assert!(is_sway_session(&env));
}

#[test]
fn an_empty_socket_is_not_a_session() {
    let env = CompositorEnv {
        sway_socket: Some(String::new()),
    };

    assert!(!is_sway_session(&env));
}
