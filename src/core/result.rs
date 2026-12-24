use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasonCode {
    ThemeSchemaInvalid,
    SkipReloadUnsupported,
    SkipTargetOptional,
    TransactionIoFailed,
    TemplateKeyMissing,
    MarkerNotFoundAppendDisabled,
    AdapterCapabilityMissing,
    PlannerDryRun,
    PlannerNoActions,
    PlannerInvalidTarget,
    ReportSerializationFailed,
    PlannerReady,
    WallpaperPathMissing,
    WallpaperUnsupportedFormat,
    WallpaperDecodeFailed,
    PaletteCacheIoFailed,
    CompositorSocketUnavailable,
    PathOutsideAllowedRoot,
    PathNotAbsolute,
    HomeDirectoryMissing,
    EvidenceWriteFailed,
    DoctorOutputFailed,
    ThemeCycleNoThemes,
    ThemeCycleStateIoFailed,
    ShortcutInstallFailed,
    TransactionLockBusy,
    ReloadFailed,
}

impl ReasonCode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ThemeSchemaInvalid => "THEME_SCHEMA_INVALID",
            Self::SkipReloadUnsupported => "SKIP_RELOAD_UNSUPPORTED",
            Self::SkipTargetOptional => "SKIP_TARGET_OPTIONAL",
            Self::TransactionIoFailed => "TRANSACTION_IO_FAILED",
            Self::TemplateKeyMissing => "TEMPLATE_KEY_MISSING",
            Self::MarkerNotFoundAppendDisabled => "MARKER_NOT_FOUND_APPEND_DISABLED",
            Self::AdapterCapabilityMissing => "ADAPTER_CAPABILITY_MISSING",
            Self::PlannerDryRun => "PLANNER_DRY_RUN",
            Self::PlannerNoActions => "PLANNER_NO_ACTIONS",
            Self::PlannerInvalidTarget => "PLANNER_INVALID_TARGET",
            Self::ReportSerializationFailed => "REPORT_SERIALIZATION_FAILED",
            Self::PlannerReady => "PLANNER_READY",
            Self::WallpaperPathMissing => "WALLPAPER_PATH_MISSING",
            Self::WallpaperUnsupportedFormat => "WALLPAPER_UNSUPPORTED_FORMAT",
            Self::WallpaperDecodeFailed => "WALLPAPER_DECODE_FAILED",
            Self::PaletteCacheIoFailed => "PALETTE_CACHE_IO_FAILED",
            Self::CompositorSocketUnavailable => "COMPOSITOR_SOCKET_UNAVAILABLE",
            Self::PathOutsideAllowedRoot => "PATH_OUTSIDE_ALLOWED_ROOT",
            Self::PathNotAbsolute => "PATH_NOT_ABSOLUTE",
            Self::HomeDirectoryMissing => "HOME_DIRECTORY_MISSING",
            Self::EvidenceWriteFailed => "EVIDENCE_WRITE_FAILED",
            Self::DoctorOutputFailed => "DOCTOR_OUTPUT_FAILED",
            Self::ThemeCycleNoThemes => "THEME_CYCLE_NO_THEMES",
            Self::ThemeCycleStateIoFailed => "THEME_CYCLE_STATE_IO_FAILED",
            Self::ShortcutInstallFailed => "SHORTCUT_INSTALL_FAILED",
            Self::TransactionLockBusy => "TRANSACTION_LOCK_BUSY",
            Self::ReloadFailed => "RELOAD_FAILED",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YaswitchError {
    code: ReasonCode,
    message: String,
}

impl YaswitchError {
    #[must_use]
    pub fn new(code: ReasonCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    #[must_use]
    pub fn code(&self) -> ReasonCode {
        self.code
    }

    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for YaswitchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for YaswitchError {}
