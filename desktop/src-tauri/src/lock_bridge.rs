//! Native hooks for the Android application lock.
//!
//! `MainActivity.onUserLeaveHint` calls [`Java_com_berryui_bluewhale_LockBridge_nativeLock`]
//! when the user leaves the task. The lock closes the open ledger and emits an
//! event the interface listens for, so the lock screen appears without relying
//! on WebView visibility events, which do not fire when the activity is
//! backgrounded on Android.

use std::sync::OnceLock;

use tauri::{AppHandle, Emitter, Manager, Wry};

static APP: OnceLock<AppHandle<Wry>> = OnceLock::new();

/// Records the application handle for the native lock hook.
pub fn install(handle: AppHandle<Wry>) {
    let _ = APP.set(handle);
}

fn lock_now(app: &AppHandle<Wry>) {
    let state = app.state::<clients_ipc::AppState>();
    let enabled = match state.lock() {
        Ok(service) => {
            clients_runtime::DeviceSettings::load_or_default(service.data_dir()).app_lock_enabled
        }
        Err(_) => return,
    };
    if enabled && state.lock_and_close().is_ok() {
        let _ = app.emit("app-locked", ());
    }
}

/// Locks the application when the user leaves the task.
// `no_mangle` is the only unsafe-adjacent item: the body does not use unsafe.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_berryui_bluewhale_LockBridge_nativeLock(
    _env: jni::JNIEnv<'_>,
    _class: jni::objects::JClass<'_>,
) {
    if let Some(app) = APP.get() {
        lock_now(app);
    }
}
