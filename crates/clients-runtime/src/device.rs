//! Device preferences stored beside the ledger catalog.
//!
//! These settings belong to the device rather than to one ledger: whether a
//! sync failure produces a notification, whether the application lock is
//! enabled, and how long the lock waits after the application leaves the
//! foreground. They never contain financial data.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const SETTINGS_FILE: &str = "device.json";

/// The longest accepted grace period, in seconds.
pub const MAXIMUM_LOCK_GRACE_SECONDS: u32 = 3600;

/// Device-level preferences.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeviceSettings {
    /// Whether a failed background sync produces a notification.
    pub notify_sync_failures: bool,
    /// Whether the application lock is enabled.
    pub app_lock_enabled: bool,
    /// How long the lock waits after the application leaves the foreground.
    ///
    /// Zero locks on returning from any background trip. The ledger is closed
    /// as soon as the application leaves the foreground either way; only the
    /// authentication prompt is deferred.
    pub app_lock_grace_seconds: u32,
}

/// A failure from the device settings file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceSettingsError {
    /// The file exists but cannot be read or parsed.
    Unreadable,
    /// The file cannot be written.
    WriteFailed,
}

impl DeviceSettingsError {
    /// Returns the stable message key the interface localizes.
    #[must_use]
    pub const fn message_key(&self) -> &'static str {
        match self {
            Self::Unreadable => "errors.device_settings_unreadable",
            Self::WriteFailed => "errors.device_settings_write",
        }
    }
}

impl DeviceSettings {
    /// Returns the settings file for a data directory.
    #[must_use]
    pub fn path(data_dir: &Path) -> PathBuf {
        data_dir.join(SETTINGS_FILE)
    }

    /// Loads the settings, falling back to the defaults for a new device.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceSettingsError::Unreadable`] when the file exists but
    /// cannot be read or parsed.
    pub fn load(data_dir: &Path) -> Result<Self, DeviceSettingsError> {
        match fs::read(Self::path(data_dir)) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|_| DeviceSettingsError::Unreadable)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(_) => Err(DeviceSettingsError::Unreadable),
        }
    }

    /// Returns the stored settings, or the defaults when the file is unusable.
    #[must_use]
    pub fn load_or_default(data_dir: &Path) -> Self {
        Self::load(data_dir).unwrap_or_default()
    }

    /// Returns the grace period as a duration, capped at the accepted maximum.
    #[must_use]
    pub fn lock_grace(&self) -> std::time::Duration {
        std::time::Duration::from_secs(u64::from(
            self.app_lock_grace_seconds.min(MAXIMUM_LOCK_GRACE_SECONDS),
        ))
    }

    /// Saves the settings atomically, capping the grace period.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceSettingsError::WriteFailed`] when the file cannot be
    /// written.
    pub fn save(&self, data_dir: &Path) -> Result<(), DeviceSettingsError> {
        let path = Self::path(data_dir);
        let normalized = Self {
            app_lock_grace_seconds: self.app_lock_grace_seconds.min(MAXIMUM_LOCK_GRACE_SECONDS),
            ..*self
        };
        let bytes =
            serde_json::to_vec_pretty(&normalized).map_err(|_| DeviceSettingsError::WriteFailed)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|_| DeviceSettingsError::WriteFailed)?;
        }
        let temporary = path.with_extension("json.tmp");
        fs::write(&temporary, &bytes).map_err(|_| DeviceSettingsError::WriteFailed)?;
        fs::rename(&temporary, &path).map_err(|_| {
            let _ = fs::remove_file(&temporary);
            DeviceSettingsError::WriteFailed
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_apply_when_the_file_is_missing() {
        let directory = tempfile::tempdir().unwrap();
        let settings = DeviceSettings::load(directory.path()).unwrap();
        assert!(!settings.notify_sync_failures);
        assert!(!settings.app_lock_enabled);
        assert_eq!(settings.app_lock_grace_seconds, 0);
        assert_eq!(settings.lock_grace(), std::time::Duration::ZERO);
    }

    #[test]
    fn settings_round_trip() {
        let directory = tempfile::tempdir().unwrap();
        let settings = DeviceSettings {
            notify_sync_failures: true,
            app_lock_enabled: true,
            app_lock_grace_seconds: 30,
        };
        settings.save(directory.path()).unwrap();
        assert_eq!(DeviceSettings::load(directory.path()).unwrap(), settings);
    }

    #[test]
    fn the_grace_period_is_capped_when_saved() {
        let directory = tempfile::tempdir().unwrap();
        let settings = DeviceSettings {
            notify_sync_failures: false,
            app_lock_enabled: true,
            app_lock_grace_seconds: MAXIMUM_LOCK_GRACE_SECONDS + 600,
        };
        settings.save(directory.path()).unwrap();
        let stored = DeviceSettings::load(directory.path()).unwrap();
        assert_eq!(stored.app_lock_grace_seconds, MAXIMUM_LOCK_GRACE_SECONDS);
        assert_eq!(
            stored.lock_grace(),
            std::time::Duration::from_secs(u64::from(MAXIMUM_LOCK_GRACE_SECONDS))
        );
    }

    #[test]
    fn partial_files_keep_the_defaults() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(
            DeviceSettings::path(directory.path()),
            r#"{"appLockEnabled":true}"#,
        )
        .unwrap();
        let settings = DeviceSettings::load(directory.path()).unwrap();
        assert!(settings.app_lock_enabled);
        assert!(!settings.notify_sync_failures);
        assert_eq!(settings.app_lock_grace_seconds, 0);
    }

    #[test]
    fn corrupt_files_report_an_error() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(DeviceSettings::path(directory.path()), "not json").unwrap();
        assert_eq!(
            DeviceSettings::load(directory.path()),
            Err(DeviceSettingsError::Unreadable)
        );
        assert_eq!(
            DeviceSettings::load_or_default(directory.path()),
            DeviceSettings::default()
        );
    }
}
