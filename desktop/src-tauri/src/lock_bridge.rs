//! Native hooks for the Android application lock.
//!
//! `MainActivity` reports when the activity starts and stops. The lock closes
//! the open ledger when the application leaves the foreground; a configured
//! grace period defers the authentication prompt, and the ledger reopens
//! without one when the user returns in time. WebView visibility events are not
//! used: they do not fire when the activity is backgrounded on Android.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use clients_runtime::DeviceSettings;
use tauri::{AppHandle, Emitter, Manager, Wry};

static APP: OnceLock<AppHandle<Wry>> = OnceLock::new();

/// Whether the activity stopped since it last started, so the interface knows
/// to refresh only on a real return to the foreground.
static LEFT_FOREGROUND: AtomicBool = AtomicBool::new(false);

/// Records the application handle for the native lock hooks.
pub fn install(handle: AppHandle<Wry>) {
    let _ = APP.set(handle);
}

fn settings(app: &AppHandle<Wry>) -> Option<DeviceSettings> {
    let state = app.state::<clients_ipc::AppState>();
    let service = state.lock().ok()?;
    Some(DeviceSettings::load_or_default(service.data_dir()))
}

fn background(app: &AppHandle<Wry>) {
    LEFT_FOREGROUND.store(true, Ordering::SeqCst);
    let Some(settings) = settings(app) else {
        return;
    };
    if !settings.app_lock_enabled {
        return;
    }
    let state = app.state::<clients_ipc::AppState>();
    if state
        .background(settings.lock_grace(), Instant::now())
        .unwrap_or(true)
    {
        let _ = app.emit("app-locked", ());
    }
}

fn foreground(app: &AppHandle<Wry>) {
    let returned = LEFT_FOREGROUND.swap(false, Ordering::SeqCst);
    let state = app.state::<clients_ipc::AppState>();
    match state.foreground(Instant::now()) {
        Ok(clients_ipc::ForegroundOutcome::Locked) => {
            let _ = app.emit("app-locked", ());
        }
        Ok(clients_ipc::ForegroundOutcome::Unlocked | clients_ipc::ForegroundOutcome::Reopened)
            if returned =>
        {
            // Background work and pulled operations may have changed data; the
            // interface refreshes when the user comes back.
            let _ = app.emit("app-resumed", ());
        }
        _ => {}
    }
}

// `no_mangle` is the only unsafe-adjacent item: the bodies do not use unsafe.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_berryui_bluewhale_LockBridge_nativeBackground(
    _env: jni::JNIEnv<'_>,
    _class: jni::objects::JClass<'_>,
) {
    if let Some(app) = APP.get() {
        background(app);
    }
}

/// Reports that the activity became visible again.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_berryui_bluewhale_LockBridge_nativeForeground(
    _env: jni::JNIEnv<'_>,
    _class: jni::objects::JClass<'_>,
) {
    if let Some(app) = APP.get() {
        foreground(app);
    }
}
