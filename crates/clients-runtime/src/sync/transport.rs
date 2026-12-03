//! HTTP transport for the sync API, with bearer tokens and refresh rotation.

use std::sync::Mutex;
use std::time::Duration;

use clients_platform::KeyProtector;
use core_sync::{
    AckRequest, AuthSession, Device, DeviceList, DeviceRegistrationRequest, LedgerKeyUpdateRequest,
    LedgerKeys, LedgerList, LedgerRegistrationRequest, LedgerSummary, MagicLinkRequest,
    PullResponse, PushRequest, PushResponse, RefreshRequest, SyncTransport, SyncTransportError,
    VerifyRequest,
};
use serde::de::DeserializeOwned;
use uuid::Uuid;

use super::error::SyncError;
use crate::sync::config::{self, SyncPaths, Tokens};

/// A minimal HTTP request the sync client sends.
#[derive(Debug, Clone)]
pub struct HttpRequest {
    /// The method, such as `GET`, `POST`, `PUT`, or `DELETE`.
    pub method: &'static str,
    /// The absolute URL.
    pub url: String,
    /// The bearer token, when the endpoint is authenticated.
    pub bearer: Option<String>,
    /// The JSON body, when present.
    pub body: Option<Vec<u8>>,
}

/// A minimal HTTP response.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    /// The status code.
    pub status: u16,
    /// The response body.
    pub body: Vec<u8>,
}

/// Performs HTTP requests; tests implement this to avoid the network.
pub trait HttpTransport: Send + Sync {
    /// Sends a request.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Network`] for connection or protocol failures.
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, SyncError>;
}

/// The production transport, backed by `ureq` and the bundled roots.
#[derive(Debug, Clone)]
pub struct UreqTransport {
    agent: ureq::Agent,
}

impl UreqTransport {
    /// Creates a transport with a global timeout.
    #[must_use]
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
        }
    }
}

impl Default for UreqTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpTransport for UreqTransport {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, SyncError> {
        fn authorized<B>(
            mut builder: ureq::RequestBuilder<B>,
            bearer: Option<&String>,
        ) -> ureq::RequestBuilder<B> {
            if let Some(token) = bearer {
                builder = builder.header("Authorization", format!("Bearer {token}"));
            }
            builder
        }

        let url = request.url.as_str();
        let sent = match request.method {
            "GET" => authorized(self.agent.get(url), request.bearer.as_ref()).call(),
            "DELETE" => authorized(self.agent.delete(url), request.bearer.as_ref()).call(),
            "POST" | "PUT" => {
                let builder = if request.method == "POST" {
                    authorized(self.agent.post(url), request.bearer.as_ref())
                } else {
                    authorized(self.agent.put(url), request.bearer.as_ref())
                };
                match &request.body {
                    Some(body) => builder
                        .header("Content-Type", "application/json")
                        .send(body.as_slice()),
                    None => builder.send_empty(),
                }
            }
            _ => return Err(SyncError::Internal),
        };
        let mut response = sent.map_err(|_| SyncError::Network)?;
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_vec()
            .map_err(|_| SyncError::Network)?;
        Ok(HttpResponse { status, body })
    }
}

fn status_error(status: u16) -> SyncError {
    match status {
        401 => SyncError::AuthExpired,
        408 | 425 | 429 | 500..=599 => SyncError::Network,
        _ => SyncError::ServerRejected,
    }
}

/// The version 1 sync API client.
pub struct SyncApi<'a> {
    transport: &'a dyn HttpTransport,
    base: String,
}

impl<'a> SyncApi<'a> {
    /// Creates a client for a normalized server address.
    #[must_use]
    pub fn new(transport: &'a dyn HttpTransport, base: &str) -> Self {
        Self {
            transport,
            base: base.trim_end_matches('/').to_string(),
        }
    }

    fn send(
        &self,
        method: &'static str,
        path: &str,
        bearer: Option<&str>,
        body: Option<Vec<u8>>,
    ) -> Result<HttpResponse, SyncError> {
        self.transport.send(&HttpRequest {
            method,
            url: format!("{}{}", self.base, path),
            bearer: bearer.map(ToString::to_string),
            body,
        })
    }

    fn body<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, SyncError> {
        serde_json::to_vec(value).map_err(|_| SyncError::Internal)
    }

    fn json<T: DeserializeOwned>(&self, response: HttpResponse) -> Result<T, SyncError> {
        if !(200..300).contains(&response.status) {
            return Err(status_error(response.status));
        }
        serde_json::from_slice(&response.body).map_err(|_| SyncError::ServerRejected)
    }

    fn empty(&self, response: HttpResponse) -> Result<(), SyncError> {
        if (200..300).contains(&response.status) {
            Ok(())
        } else {
            Err(status_error(response.status))
        }
    }

    /// Requests a magic link for an email address.
    ///
    /// # Errors
    ///
    /// Returns a [`SyncError`] for a network or server failure. The server
    /// answers the same way for known and unknown addresses.
    pub fn request_magic_link(&self, email: &str) -> Result<(), SyncError> {
        let body = Self::body(&MagicLinkRequest {
            email: email.to_string(),
        })?;
        let response = self.send("POST", "/v1/auth/magic-link", None, Some(body))?;
        self.empty(response)
    }

    /// Exchanges a magic-link token for a session.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::AuthExpired`] for a rejected or expired token.
    pub fn verify(&self, token: &str) -> Result<AuthSession, SyncError> {
        let body = Self::body(&VerifyRequest {
            token: token.to_string(),
        })?;
        let response = self.send("POST", "/v1/auth/verify", None, Some(body))?;
        self.json(response)
    }

    /// Rotates the session tokens.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::AuthExpired`] when the refresh token was rejected.
    pub fn refresh(&self, refresh_token: &str) -> Result<AuthSession, SyncError> {
        let body = Self::body(&RefreshRequest {
            refresh_token: refresh_token.to_string(),
        })?;
        let response = self.send("POST", "/v1/auth/refresh", None, Some(body))?;
        self.json(response)
    }

    /// Ends the current session.
    ///
    /// # Errors
    ///
    /// Returns a [`SyncError`] for a network or server failure.
    pub fn logout(&self, access: &str) -> Result<(), SyncError> {
        let response = self.send("POST", "/v1/auth/logout", Some(access), None)?;
        self.empty(response)
    }

    /// Registers this device and binds the session to it.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::ServerRejected`] when the session is already bound
    /// or the device limit is reached.
    pub fn register_device(
        &self,
        access: &str,
        request: &DeviceRegistrationRequest,
    ) -> Result<Device, SyncError> {
        let body = Self::body(request)?;
        let response = self.send("POST", "/v1/devices", Some(access), Some(body))?;
        self.json(response)
    }

    /// Lists the account's devices, including revoked ones.
    ///
    /// # Errors
    ///
    /// Returns a [`SyncError`] for a network or server failure.
    pub fn devices(&self, access: &str) -> Result<Vec<Device>, SyncError> {
        let response = self.send("GET", "/v1/devices", Some(access), None)?;
        let list: DeviceList = self.json(response)?;
        Ok(list.devices)
    }

    /// Revokes a device.
    ///
    /// # Errors
    ///
    /// Returns a [`SyncError`] for a network or server failure.
    pub fn revoke_device(&self, access: &str, device_id: &str) -> Result<(), SyncError> {
        let response = self.send(
            "DELETE",
            &format!("/v1/devices/{device_id}"),
            Some(access),
            None,
        )?;
        self.empty(response)
    }

    /// Lists the account's ledgers.
    ///
    /// # Errors
    ///
    /// Returns a [`SyncError`] for a network or server failure.
    pub fn ledgers(&self, access: &str) -> Result<Vec<LedgerSummary>, SyncError> {
        let response = self.send("GET", "/v1/ledgers", Some(access), None)?;
        let list: LedgerList = self.json(response)?;
        Ok(list.ledgers)
    }

    /// Registers a ledger with its initial key envelopes.
    ///
    /// # Errors
    ///
    /// Returns a [`SyncError`] for a network or server failure.
    pub fn register_ledger(
        &self,
        access: &str,
        request: &LedgerRegistrationRequest,
    ) -> Result<(), SyncError> {
        let body = Self::body(request)?;
        let response = self.send("POST", "/v1/ledgers", Some(access), Some(body))?;
        self.empty(response)
    }

    /// Replaces the envelope set of a key version.
    ///
    /// # Errors
    ///
    /// Returns a [`SyncError`] for a network or server failure.
    pub fn update_ledger_keys(
        &self,
        access: &str,
        ledger_id: Uuid,
        request: &LedgerKeyUpdateRequest,
    ) -> Result<(), SyncError> {
        let body = Self::body(request)?;
        let response = self.send(
            "PUT",
            &format!("/v1/ledgers/{ledger_id}/keys"),
            Some(access),
            Some(body),
        )?;
        self.empty(response)
    }

    /// Reads the key envelopes the server holds for this device.
    ///
    /// # Errors
    ///
    /// Returns a [`SyncError`] for a network or server failure.
    pub fn ledger_keys(&self, access: &str, ledger_id: Uuid) -> Result<LedgerKeys, SyncError> {
        let response = self.send(
            "GET",
            &format!("/v1/ledgers/{ledger_id}/keys"),
            Some(access),
            None,
        )?;
        self.json(response)
    }

    /// Pushes a batch of operations.
    ///
    /// # Errors
    ///
    /// Returns a [`SyncError`] for a network or server failure.
    pub fn push(
        &self,
        access: &str,
        ledger_id: Uuid,
        request: &PushRequest,
    ) -> Result<PushResponse, SyncError> {
        let body = Self::body(request)?;
        let response = self.send(
            "POST",
            &format!("/v1/ledgers/{ledger_id}/ops"),
            Some(access),
            Some(body),
        )?;
        self.json(response)
    }

    /// Pulls operations after a sequence.
    ///
    /// # Errors
    ///
    /// Returns a [`SyncError`] for a network or server failure.
    pub fn pull(
        &self,
        access: &str,
        ledger_id: Uuid,
        after_seq: u64,
        limit: u32,
    ) -> Result<PullResponse, SyncError> {
        let response = self.send(
            "GET",
            &format!("/v1/ledgers/{ledger_id}/ops?after_seq={after_seq}&limit={limit}"),
            Some(access),
            None,
        )?;
        self.json(response)
    }

    /// Stores the device cursor.
    ///
    /// # Errors
    ///
    /// Returns a [`SyncError`] for a network or server failure.
    pub fn acknowledge(&self, access: &str, ledger_id: Uuid, seq: u64) -> Result<(), SyncError> {
        let body = Self::body(&AckRequest { seq })?;
        let response = self.send(
            "POST",
            &format!("/v1/ledgers/{ledger_id}/ack"),
            Some(access),
            Some(body),
        )?;
        self.empty(response)
    }
}

fn now_ms() -> i64 {
    jiff::Timestamp::now().as_millisecond()
}

/// The stored session tokens with automatic refresh.
pub struct TokenSession<'a> {
    paths: &'a SyncPaths,
    protector: &'a dyn KeyProtector,
    device_id: &'a str,
    tokens: Mutex<Tokens>,
}

impl<'a> TokenSession<'a> {
    /// Loads the stored session.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::NotSignedIn`] when no session is stored.
    pub fn load(
        paths: &'a SyncPaths,
        protector: &'a dyn KeyProtector,
        device_id: &'a str,
    ) -> Result<Self, SyncError> {
        let tokens =
            config::load_tokens(paths, protector, device_id)?.ok_or(SyncError::NotSignedIn)?;
        Ok(Self {
            paths,
            protector,
            device_id,
            tokens: Mutex::new(tokens),
        })
    }

    fn current(&self) -> Result<Tokens, SyncError> {
        self.tokens
            .lock()
            .map(|tokens| tokens.clone())
            .map_err(|_| SyncError::Internal)
    }

    fn store(&self, tokens: &Tokens) -> Result<(), SyncError> {
        config::save_tokens(self.paths, self.protector, self.device_id, tokens)?;
        let mut guard = self.tokens.lock().map_err(|_| SyncError::Internal)?;
        *guard = tokens.clone();
        Ok(())
    }

    fn refreshed(&self, api: &SyncApi<'_>, refresh_token: &str) -> Result<String, SyncError> {
        let session = api.refresh(refresh_token)?;
        let tokens = Tokens {
            access: session.access_token,
            refresh: session.refresh_token,
            expires_at: now_ms() + i64::from(session.expires_in) * 1_000,
        };
        let access = tokens.access.clone();
        self.store(&tokens)?;
        Ok(access)
    }

    /// Returns a valid access token, refreshing it when it is about to expire.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::AuthExpired`] when the refresh token was rejected.
    pub fn access(&self, api: &SyncApi<'_>) -> Result<String, SyncError> {
        let current = self.current()?;
        if current.is_expired(now_ms()) {
            self.refreshed(api, &current.refresh)
        } else {
            Ok(current.access)
        }
    }

    /// Forces one rotation and returns the new access token.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::AuthExpired`] when the refresh token was rejected.
    pub fn rotate(&self, api: &SyncApi<'_>) -> Result<String, SyncError> {
        let current = self.current()?;
        self.refreshed(api, &current.refresh)
    }

    /// Replaces the session after a sign-in.
    ///
    /// # Errors
    ///
    /// Returns a [`SyncError`] when the tokens cannot be stored.
    pub fn replace(&self, tokens: Tokens) -> Result<(), SyncError> {
        self.store(&tokens)
    }
}

fn engine_error(error: SyncError) -> SyncTransportError {
    let retryable = matches!(error, SyncError::Network);
    SyncTransportError::new(error.message_key(), retryable)
}

/// The engine transport: attaches the bearer token and retries once after a
/// rejected access token.
pub struct EngineTransport<'a> {
    api: SyncApi<'a>,
    session: &'a TokenSession<'a>,
}

impl<'a> EngineTransport<'a> {
    /// Creates the transport from an API client and a session.
    #[must_use]
    pub fn new(api: SyncApi<'a>, session: &'a TokenSession<'a>) -> Self {
        Self { api, session }
    }

    fn with_auth<T>(
        &self,
        operation: impl Fn(&str) -> Result<T, SyncError>,
    ) -> Result<T, SyncTransportError> {
        let access = self.session.access(&self.api).map_err(engine_error)?;
        match operation(&access) {
            Err(SyncError::AuthExpired) => {
                let access = self.session.rotate(&self.api).map_err(engine_error)?;
                operation(&access).map_err(engine_error)
            }
            other => other.map_err(engine_error),
        }
    }
}

impl SyncTransport for EngineTransport<'_> {
    fn push(
        &self,
        ledger_id: Uuid,
        request: &PushRequest,
    ) -> Result<PushResponse, SyncTransportError> {
        self.with_auth(|access| self.api.push(access, ledger_id, request))
    }

    fn pull(
        &self,
        ledger_id: Uuid,
        after_seq: u64,
        limit: u32,
    ) -> Result<PullResponse, SyncTransportError> {
        self.with_auth(|access| self.api.pull(access, ledger_id, after_seq, limit))
    }

    fn acknowledge(&self, ledger_id: Uuid, seq: u64) -> Result<(), SyncTransportError> {
        self.with_auth(|access| self.api.acknowledge(access, ledger_id, seq))
    }
}
