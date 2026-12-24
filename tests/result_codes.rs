use yaswitch::core::result::{ReasonCode, YaswitchError};

#[test]
fn disallow_untyped_error_boundary() {
    fn accepts_typed_result(input: Result<(), YaswitchError>) -> Result<(), YaswitchError> {
        input
    }

    let typed_ok = accepts_typed_result(Ok(()));
    assert!(typed_ok.is_ok());

    let typed_err = accepts_typed_result(Err(YaswitchError::new(
        ReasonCode::PathOutsideAllowedRoot,
        "escape attempt",
    )));
    assert_eq!(
        typed_err.expect_err("expected typed error").code().as_str(),
        "PATH_OUTSIDE_ALLOWED_ROOT"
    );
}

#[test]
fn new_cycle_and_shortcut_reason_codes_are_stable() {
    assert_eq!(
        ReasonCode::ThemeCycleNoThemes.as_str(),
        "THEME_CYCLE_NO_THEMES"
    );
    assert_eq!(
        ReasonCode::ThemeCycleStateIoFailed.as_str(),
        "THEME_CYCLE_STATE_IO_FAILED"
    );
    assert_eq!(
        ReasonCode::ShortcutInstallFailed.as_str(),
        "SHORTCUT_INSTALL_FAILED"
    );
    assert_eq!(
        ReasonCode::TransactionLockBusy.as_str(),
        "TRANSACTION_LOCK_BUSY"
    );
}
