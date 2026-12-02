//! Sign-in with an email magic link and device registration.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use clients_platform::KeyProtector;
use core_sync::{DeviceRegistrationRequest, Platform};
use uuid::Uuid;

use super::error::SyncError;
use crate::sync::config::{
    self, AccountConfig, ServerConfig, SyncPaths, Tokens, normalize_server_url,
    parse_sign_in_input, validate_email,
};
use crate::sync::identity::{self, DeviceIdentity};
use crate::sync::transport::{HttpTransport, SyncApi, TokenSession};

/// Returns the user-visible name of this device.
#[must_use]
pub fn device_name() -> String {
    #[cfg(windows)]
    {
        std::env::var("COMPUTERNAME")
            .ok()
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Windows device".to_string())
    }
    #[cfg(target_os = "android")]
    {
        "Android device".to_string()
    }
    #[cfg(not(any(windows, target_os = "android")))]
    {
        "Windows device".to_string()
    }
}

fn platform() -> Platform {
    #[cfg(target_os = "android")]
    {
        Platform::Android
    }
    #[cfg(not(target_os = "android"))]
    {
        Platform::Windows
    }
}

fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// Requests a magic link for the configured server.
///
/// # Errors
///
/// Returns [`SyncError::NotConfigured`] without a server, a validation error for
/// the email, and a network error when the request fails.
pub fn request_magic_link(
    transport: &dyn HttpTransport,
    paths: &SyncPaths,
    email: &str,
) -> Result<(), SyncError> {
    let server = ServerConfig::load(&paths.config())?.ok_or(SyncError::NotConfigured)?;
    let email = validate_email(email)?;
    let api = SyncApi::new(transport, &server.server_url);
    api.request_magic_link(&email)
}

/// The result of a completed sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedIn {
    /// The account configuration.
    pub account: AccountConfig,
    /// The session tokens.
    pub tokens: Tokens,
}

/// Completes sign-in: verifies the token, creates this device's identity,
/// registers it, and stores the session.
///
/// # Errors
///
/// Returns [`SyncError::NotConfigured`] without a server,
/// [`SyncError::InvalidSignInLink`] for unusable input, and a network or server
/// error when the request fails.
pub fn complete_sign_in(
    transport: &dyn HttpTransport,
    paths: &SyncPaths,
    protector: &dyn KeyProtector,
    input: &str,
) -> Result<SignedIn, SyncError> {
    let server = ServerConfig::load(&paths.config())?.ok_or(SyncError::NotConfigured)?;
    let token = parse_sign_in_input(input)?;
    let api = SyncApi::new(transport, &server.server_url);
    let session = api.verify(&token)?;

    let device_id = Uuid::now_v7().to_string();
    let identity = DeviceIdentity::generate()?;
    identity::save_device(paths, protector, &device_id, &identity)?;

    let device_uuid = Uuid::parse_str(&device_id).map_err(|_| SyncError::Internal)?;
    let registration = DeviceRegistrationRequest {
        device_id: device_uuid,
        name: device_name(),
        platform: platform(),
        signing_public_key: URL_SAFE_NO_PAD.encode(identity.verifying_key().to_bytes()),
        agreement_public_key: URL_SAFE_NO_PAD.encode(identity.agreement().public_key().to_bytes()),
    };
    let device = api.register_device(&session.access_token, &registration)?;

    let tokens = Tokens {
        access: session.access_token,
        refresh: session.refresh_token,
        expires_at: now_ms() + i64::from(session.expires_in) * 1_000,
    };
    config::save_tokens(paths, protector, &device_id, &tokens)?;

    let account = AccountConfig {
        server_url: server.server_url,
        email: session.account.email,
        device_id,
        device_name: device.name,
    };
    account.save(&paths.account())?;
    Ok(SignedIn { account, tokens })
}

/// Signs out: ends the session on the server when possible, then removes the
/// stored tokens. Local data and device secrets are kept.
///
/// # Errors
///
/// Returns [`SyncError::Internal`] when the token file cannot be removed.
pub fn sign_out(
    transport: &dyn HttpTransport,
    paths: &SyncPaths,
    protector: &dyn KeyProtector,
) -> Result<(), SyncError> {
    if let Some(account) = AccountConfig::load(&paths.account())?
        && let Ok(session) = TokenSession::load(paths, protector, &account.device_id)
    {
        let api = SyncApi::new(transport, &account.server_url);
        // A failed server logout must not keep the user signed in locally.
        if let Ok(access) = session.access(&api) {
            let _ = api.logout(&access);
        }
    }
    config::delete_tokens(paths)
}

/// Returns the normalized server address, validating it.
///
/// # Errors
///
/// Returns [`SyncError::InvalidServerUrl`] for an insecure or malformed URL.
pub fn normalize_url(server_url: &str) -> Result<String, SyncError> {
    normalize_server_url(server_url)
}
