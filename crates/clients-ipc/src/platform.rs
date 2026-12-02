//! Platform capabilities, the application lock, and the save dialogs.
//!
//! The runtime and the command boundary are platform-independent. Android
//! actions that need an activity (the biometric prompt, the Storage Access
//! Framework picker, the notification permission dialog) go through a
//! [`PlatformBridge`] the application installs; the desktop has no bridge and
//! uses the native save dialog directly.

use serde::{Deserialize, Serialize};

use crate::{CommandError, ErrorCode};

/// Features the running platform provides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct PlatformCapabilitiesDto {
    /// Whether the ledger can be exported.
    pub export: bool,
    /// Whether export uses the Android Storage Access Framework.
    pub saf_export: bool,
    /// Whether sync-failure notifications are available.
    pub notifications: bool,
    /// Whether the application lock can prompt for biometrics or the device
    /// credential.
    pub biometric: bool,
    /// Whether periodic background sync is scheduled.
    pub background_sync: bool,
}

impl PlatformCapabilitiesDto {
    /// Returns the capabilities of the running platform.
    #[must_use]
    pub fn current() -> Self {
        Self {
            export: true,
            saf_export: cfg!(target_os = "android"),
            notifications: cfg!(target_os = "android"),
            biometric: cfg!(target_os = "android"),
            background_sync: cfg!(target_os = "android"),
        }
    }
}

/// Device preferences stored beside the ledger catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct DeviceSettingsDto {
    /// Whether a failed background sync produces a notification.
    pub notify_sync_failures: bool,
    /// Whether the application lock is enabled.
    pub app_lock_enabled: bool,
    /// How long the lock waits after the application leaves the foreground.
    pub app_lock_grace_seconds: u32,
}

/// The application lock state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct AppLockStatusDto {
    /// Whether the lock is enabled in the device settings.
    pub enabled: bool,
    /// Whether the ledger is currently closed by the lock.
    pub locked: bool,
    /// Whether this device can authenticate with biometrics or a credential.
    pub available: bool,
}

/// The notification preference and permission state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct NotificationStatusDto {
    /// Whether sync-failure notifications are enabled.
    pub enabled: bool,
    /// Whether the platform grants notification permission.
    pub permission_granted: bool,
    /// Whether this platform can post notifications.
    pub available: bool,
}

/// The outcome of the platform save flow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ExportResultDto {
    /// Whether a file was written.
    pub saved: bool,
    /// The suggested file name.
    pub file_name: String,
    /// Where the file was written, when the platform reports it.
    pub location: Option<String>,
}

/// The outcome of a biometric or device-credential prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct UnlockResultDto {
    /// Whether the user authenticated.
    pub authenticated: bool,
    /// Why authentication did not complete, such as `canceled` or `lockout`.
    pub reason: Option<String>,
}

/// Platform actions that need the Android activity.
pub trait PlatformBridge: Send + Sync {
    /// Prompts for biometrics or the device credential.
    ///
    /// # Errors
    ///
    /// Returns a [`CommandError`] when the platform cannot show the prompt.
    fn authenticate(&self, title: &str, subtitle: &str) -> Result<UnlockResultDto, CommandError>;

    /// Writes an export through the Android document picker.
    ///
    /// # Errors
    ///
    /// Returns a [`CommandError`] when the picker cannot be started.
    fn save_export(&self, file_name: &str, content: &str) -> Result<ExportResultDto, CommandError>;

    /// Requests notification permission and reports whether it was granted.
    ///
    /// # Errors
    ///
    /// Returns a [`CommandError`] when the platform cannot show the request.
    fn request_notification_permission(&self) -> Result<bool, CommandError>;

    /// Reports whether notification permission is granted.
    ///
    /// # Errors
    ///
    /// Returns a [`CommandError`] when the state cannot be read.
    fn notifications_granted(&self) -> Result<bool, CommandError>;

    /// Reports whether this device has a usable biometric or credential lock.
    ///
    /// # Errors
    ///
    /// Returns a [`CommandError`] when the state cannot be read.
    fn biometric_available(&self) -> Result<bool, CommandError>;
}

/// The platform bridge managed by the application.
///
/// The desktop manages [`Self::unsupported`]; the Android application installs
/// a bridge backed by its Kotlin plugin during setup.
pub struct PlatformState(Option<Box<dyn PlatformBridge>>);

impl PlatformState {
    /// Creates a state without a bridge.
    #[must_use]
    pub fn unsupported() -> Self {
        Self(None)
    }

    /// Creates a state around an installed bridge.
    #[must_use]
    pub fn installed(bridge: impl PlatformBridge + 'static) -> Self {
        Self(Some(Box::new(bridge)))
    }

    /// Returns the bridge, or a stable error when the platform has none.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::Unavailable`] without a bridge.
    pub fn bridge(&self) -> Result<&dyn PlatformBridge, CommandError> {
        self.0
            .as_deref()
            .ok_or_else(|| CommandError::new(ErrorCode::Unavailable, "errors.platform_unavailable"))
    }

    /// Returns the bridge when one is installed.
    #[must_use]
    pub fn optional(&self) -> Option<&dyn PlatformBridge> {
        self.0.as_deref()
    }
}

impl From<clients_runtime::DeviceSettings> for DeviceSettingsDto {
    fn from(settings: clients_runtime::DeviceSettings) -> Self {
        Self {
            notify_sync_failures: settings.notify_sync_failures,
            app_lock_enabled: settings.app_lock_enabled,
            app_lock_grace_seconds: settings.app_lock_grace_seconds,
        }
    }
}

impl From<DeviceSettingsDto> for clients_runtime::DeviceSettings {
    fn from(settings: DeviceSettingsDto) -> Self {
        Self {
            notify_sync_failures: settings.notify_sync_failures,
            app_lock_enabled: settings.app_lock_enabled,
            app_lock_grace_seconds: settings.app_lock_grace_seconds,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_follow_the_target_platform() {
        let capabilities = PlatformCapabilitiesDto::current();
        assert!(capabilities.export);
        assert_eq!(capabilities.saf_export, cfg!(target_os = "android"));
        assert_eq!(capabilities.notifications, cfg!(target_os = "android"));
        assert_eq!(capabilities.biometric, cfg!(target_os = "android"));
        assert_eq!(capabilities.background_sync, cfg!(target_os = "android"));
    }

    #[test]
    fn device_settings_round_trip_through_the_dto() {
        let dto = DeviceSettingsDto {
            notify_sync_failures: true,
            app_lock_enabled: true,
            app_lock_grace_seconds: 30,
        };
        let settings: clients_runtime::DeviceSettings = dto.into();
        assert_eq!(DeviceSettingsDto::from(settings), dto);
    }

    #[test]
    fn a_missing_bridge_reports_unavailable() {
        let state = PlatformState::unsupported();
        assert!(state.optional().is_none());
        let error = state.bridge().err().expect("the bridge is missing");
        assert_eq!(error.code, ErrorCode::Unavailable);
    }
}
