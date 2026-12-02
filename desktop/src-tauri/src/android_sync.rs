//! Background sync entry point for the WorkManager worker.
//!
//! The worker runs without an activity, so the Tauri runtime has not installed
//! the Android context. This entry point installs the JavaVM it receives from
//! JNI into the key protector, builds the ledger service and the HTTP
//! transport, and runs one sync pass over every enabled ledger. The JSON
//! result tells the Kotlin worker whether to post a failure notification.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use clients_platform::{AndroidKeyProtector, install_java_vm};
use clients_runtime::sync::UreqTransport;
use clients_runtime::sync::service::sync_enabled_ledgers;
use clients_runtime::{DeviceSettings, LedgerService};
use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use serde_json::{Value, json};

const INTERNAL_ERROR: &str = "errors.sync_internal";

/// Runs one background sync pass and returns its JSON outcome to Kotlin.
///
/// The response is `{"status": "skipped" | "ok" | "failed"}` with
/// `"messageKey"` on failure and `"notify"` telling the worker whether the
/// user opted into failure notifications.
// `no_mangle` is the only unsafe-adjacent item: the body does not use unsafe.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_berryui_bluewhale_BackgroundSync_nativeSync(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    data_dir: JString<'_>,
) -> jstring {
    let outcome = catch_unwind(AssertUnwindSafe(|| run(&mut env, &data_dir)))
        .unwrap_or_else(|_| Err(INTERNAL_ERROR.to_string()));
    let response = match outcome {
        Ok(value) => value,
        Err(message_key) => json!({
            "status": "failed",
            "messageKey": message_key,
            "notify": false,
        }),
    };
    match env.new_string(response.to_string()) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn run(env: &mut JNIEnv<'_>, data_dir: &JString<'_>) -> Result<Value, String> {
    let vm = env.get_java_vm().map_err(|_| INTERNAL_ERROR.to_string())?;
    install_java_vm(&vm);
    let path = java_string(env, data_dir)?;
    let data_dir = PathBuf::from(path);
    let settings = DeviceSettings::load_or_default(&data_dir);
    let ledgers = LedgerService::new(&data_dir, Box::new(AndroidKeyProtector))
        .map_err(|error| error.message_key().to_string())?;
    let transport = UreqTransport::new();
    let summary = sync_enabled_ledgers(&ledgers, &transport)
        .map_err(|error| error.message_key().to_string())?;
    if summary.attempted == 0 {
        return Ok(json!({ "status": "skipped", "notify": false }));
    }
    if summary.failed > 0 {
        return Ok(json!({
            "status": "failed",
            "messageKey": summary.first_error.unwrap_or(INTERNAL_ERROR),
            "notify": settings.notify_sync_failures,
        }));
    }
    Ok(json!({ "status": "ok", "notify": false }))
}

fn java_string(env: &mut JNIEnv<'_>, value: &JString<'_>) -> Result<String, String> {
    env.get_string(value)
        .map(String::from)
        .map_err(|_| INTERNAL_ERROR.to_string())
}
