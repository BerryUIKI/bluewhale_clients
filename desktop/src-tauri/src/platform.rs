//! Android platform bridge: biometrics, the document picker, and notifications.
//!
//! The Kotlin side is `gen/android/app/src/main/java/com/berryui/bluewhale/PlatformPlugin.kt`.
//! Each command blocks until the user finishes with the system prompt, so the
//! Tauri commands call the bridge from a blocking thread.

use clients_ipc::platform::{ExportResultDto, PlatformBridge, PlatformState, UnlockResultDto};
use clients_ipc::{CommandError, ErrorCode};
use serde_json::{Value, json};
use tauri::plugin::{Builder, PluginApi, PluginHandle, TauriPlugin};
use tauri::{Manager, Wry};

const PLUGIN_NAME: &str = "bluewhale-platform";
const PLUGIN_IDENTIFIER: &str = "com.berryui.bluewhale";
const PLUGIN_CLASS: &str = "PlatformPlugin";

struct AndroidPlatformBridge {
    handle: PluginHandle<Wry>,
}

impl AndroidPlatformBridge {
    fn call(&self, command: &str, payload: Value) -> Result<Value, CommandError> {
        self.handle
            .run_mobile_plugin(command, payload)
            .map_err(|_| CommandError::new(ErrorCode::Unavailable, "errors.platform_unavailable"))
    }
}

impl PlatformBridge for AndroidPlatformBridge {
    fn authenticate(&self, title: &str, subtitle: &str) -> Result<UnlockResultDto, CommandError> {
        let response = self.call(
            "authenticate",
            json!({ "title": title, "subtitle": subtitle }),
        )?;
        Ok(UnlockResultDto {
            authenticated: response["authenticated"].as_bool().unwrap_or(false),
            reason: response["reason"].as_str().map(str::to_owned),
        })
    }

    fn save_export(&self, file_name: &str, content: &str) -> Result<ExportResultDto, CommandError> {
        let response = self.call(
            "saveExport",
            json!({ "fileName": file_name, "content": content }),
        )?;
        Ok(ExportResultDto {
            saved: response["saved"].as_bool().unwrap_or(false),
            file_name: file_name.to_string(),
            location: response["location"].as_str().map(str::to_owned),
        })
    }

    fn request_notification_permission(&self) -> Result<bool, CommandError> {
        let response = self.call("requestNotificationPermission", json!({}))?;
        Ok(response["granted"].as_bool().unwrap_or(false))
    }

    fn notifications_granted(&self) -> Result<bool, CommandError> {
        let response = self.call("notificationsEnabled", json!({}))?;
        Ok(response["granted"].as_bool().unwrap_or(false))
    }

    fn biometric_available(&self) -> Result<bool, CommandError> {
        let response = self.call("status", json!({}))?;
        Ok(response["available"].as_bool().unwrap_or(false))
    }
}

/// Returns the Tauri plugin that registers the Kotlin platform plugin.
pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new(PLUGIN_NAME)
        .setup(|app, api: PluginApi<Wry, ()>| {
            let handle = api.register_android_plugin(PLUGIN_IDENTIFIER, PLUGIN_CLASS)?;
            app.manage(PlatformState::installed(AndroidPlatformBridge { handle }));
            Ok(())
        })
        .build()
}
