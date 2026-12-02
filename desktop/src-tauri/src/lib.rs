//! Desktop and mobile application entry point.

use std::path::PathBuf;

use clients_platform::KeyProtector;
use clients_runtime::{DeviceSettings, LedgerService};
use tauri::Manager;

#[cfg(target_os = "android")]
mod android_sync;
#[cfg(target_os = "android")]
mod lock_bridge;
#[cfg(target_os = "android")]
mod platform;

/// Runs the Tauri application.
///
/// # Panics
///
/// Panics when the application cannot start; a failure here has no recovery
/// path and is reported by the platform.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default();

    // One application instance is a desktop concern; Android runs one activity
    // per task and has no second-process launch to fold back into the first.
    #[cfg(not(target_os = "android"))]
    {
        builder = builder
            .plugin(tauri_plugin_single_instance::init(
                |app, _arguments, _directory| {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.set_focus();
                    }
                },
            ))
            .plugin(tauri_plugin_dialog::init());
    }

    // Android installs the bridge the platform commands use for biometrics,
    // the document picker, and notification permission.
    #[cfg(target_os = "android")]
    {
        builder = builder.plugin(platform::plugin());
    }

    builder
        .setup(|app| {
            let data_directory = data_directory(app)?;
            let settings = DeviceSettings::load_or_default(&data_directory);
            // With the lock enabled the ledger is never opened at startup: the
            // lock screen unlocks it, so no key material exists before then.
            let service = if settings.app_lock_enabled {
                LedgerService::new_closed(data_directory, key_protector()?)
            } else {
                LedgerService::new(data_directory, key_protector()?)
            }?;
            if app.try_state::<clients_ipc::PlatformState>().is_none() {
                app.manage(clients_ipc::PlatformState::unsupported());
            }
            app.manage(clients_ipc::AppState::with_lock(
                service,
                settings.app_lock_enabled,
            ));
            #[cfg(target_os = "android")]
            lock_bridge::install(app.handle().clone());
            Ok(())
        })
        .invoke_handler(clients_ipc::builder().invoke_handler())
        .run(tauri::generate_context!())
        .expect("Bluewhale failed to start");
}

fn data_directory(app: &tauri::App) -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Some(path) = std::env::var_os("BLUEWHALE_DATA_DIR") {
        return Ok(PathBuf::from(path));
    }
    Ok(app.path().app_data_dir()?)
}

#[cfg(windows)]
fn key_protector() -> Result<Box<dyn KeyProtector>, Box<dyn std::error::Error>> {
    Ok(Box::new(clients_platform::WindowsKeyProtector))
}

#[cfg(target_os = "android")]
fn key_protector() -> Result<Box<dyn KeyProtector>, Box<dyn std::error::Error>> {
    Ok(Box::new(clients_platform::AndroidKeyProtector::new()?))
}

#[cfg(not(any(windows, target_os = "android")))]
fn key_protector() -> Result<Box<dyn KeyProtector>, Box<dyn std::error::Error>> {
    Err("the client currently runs on Windows and Android".into())
}
