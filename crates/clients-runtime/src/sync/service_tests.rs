//! End-to-end runtime tests for the sync flow against a scripted HTTP server.

use std::sync::Mutex;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use clients_platform::{KeyProtectionError, KeyProtector};
use core_crypto::DeviceAgreementKey;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::ledger::{CreateLedgerRequest, DefaultContent, LedgerService};
use crate::sync::config::{LedgerSyncState, SyncPaths};
use crate::sync::error::SyncError;
use crate::sync::service::{self, BackgroundSyncSummary, ConflictResolution};
use crate::sync::transport::{HttpRequest, HttpResponse, HttpTransport};

#[derive(Default)]
struct ServerState {
    device: Option<Value>,
    extra_devices: Vec<Value>,
    ledger_registered: bool,
    latest_seq: u64,
    ops: u64,
    key_versions: Vec<u32>,
    envelope_updates: u32,
    refresh_calls: u32,
    reject_first_push: bool,
    magic_links: u32,
}

struct FakeServer {
    state: Mutex<ServerState>,
}

impl FakeServer {
    fn new() -> Self {
        Self {
            state: Mutex::new(ServerState::default()),
        }
    }

    fn with_rejected_push() -> Self {
        let server = Self::new();
        server.state.lock().unwrap().reject_first_push = true;
        server
    }

    fn ops(&self) -> u64 {
        self.state.lock().unwrap().ops
    }
}

fn json_response(status: u16, body: Value) -> HttpResponse {
    HttpResponse {
        status,
        body: serde_json::to_vec(&body).unwrap(),
    }
}

fn empty_response(status: u16) -> HttpResponse {
    HttpResponse {
        status,
        body: Vec::new(),
    }
}

fn session_response(access: &str, refresh: &str) -> HttpResponse {
    json_response(
        200,
        json!({
            "access_token": access,
            "refresh_token": refresh,
            "expires_in": 900,
            "account": {
                "account_id": Uuid::now_v7().to_string(),
                "email": "owner@example.invalid",
            },
        }),
    )
}

impl HttpTransport for FakeServer {
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, SyncError> {
        let path = request
            .url
            .split_once("://")
            .and_then(|(_, rest)| rest.split_once('/'))
            .map(|(_, path)| format!("/{path}"))
            .unwrap_or_default();
        let mut state = self.state.lock().unwrap();
        match (request.method, path.as_str()) {
            ("POST", "/v1/auth/magic-link") => {
                state.magic_links += 1;
                Ok(empty_response(202))
            }
            ("POST", "/v1/auth/verify") => Ok(session_response("access-1", "refresh-1")),
            ("POST", "/v1/auth/refresh") => {
                state.refresh_calls += 1;
                Ok(session_response("access-2", "refresh-2"))
            }
            ("POST", "/v1/auth/logout") => Ok(empty_response(204)),
            ("POST", "/v1/devices") => {
                let body: Value =
                    serde_json::from_slice(request.body.as_deref().unwrap_or_default()).unwrap();
                let device = json!({
                    "device_id": body["device_id"],
                    "name": body["name"],
                    "platform": body["platform"],
                    "signing_public_key": body["signing_public_key"],
                    "agreement_public_key": body["agreement_public_key"],
                    "status": "active",
                    "registered_at": "2026-12-01T00:00:00Z",
                    "revoked_at": null,
                });
                state.device = Some(device.clone());
                Ok(json_response(201, device))
            }
            ("GET", "/v1/devices") => {
                let mut devices = Vec::new();
                if let Some(device) = &state.device {
                    devices.push(device.clone());
                }
                devices.extend(state.extra_devices.iter().cloned());
                Ok(json_response(200, json!({ "devices": devices })))
            }
            ("DELETE", path) if path.starts_with("/v1/devices/") => Ok(empty_response(204)),
            ("GET", "/v1/ledgers") => {
                if state.ledger_registered {
                    Ok(json_response(
                        200,
                        json!({ "ledgers": [{
                            "ledger_id": Uuid::nil().to_string(),
                            "latest_key_version": *state.key_versions.last().unwrap_or(&1),
                            "latest_seq": state.latest_seq,
                        }] }),
                    ))
                } else {
                    Ok(json_response(200, json!({ "ledgers": [] })))
                }
            }
            ("POST", "/v1/ledgers") => {
                state.ledger_registered = true;
                state.key_versions.push(1);
                Ok(json_response(
                    201,
                    json!({
                        "ledger_id": Uuid::now_v7().to_string(),
                        "latest_key_version": 1,
                        "latest_seq": 0,
                    }),
                ))
            }
            ("PUT", path) if path.ends_with("/keys") => {
                state.envelope_updates += 1;
                let body: Value =
                    serde_json::from_slice(request.body.as_deref().unwrap_or_default()).unwrap();
                if let Some(version) = body["key_version"].as_u64() {
                    state.key_versions.push(u32::try_from(version).unwrap());
                }
                Ok(empty_response(204))
            }
            ("POST", path) if path.ends_with("/ops") => {
                if state.reject_first_push {
                    state.reject_first_push = false;
                    return Ok(empty_response(401));
                }
                let body: Value =
                    serde_json::from_slice(request.body.as_deref().unwrap_or_default()).unwrap();
                let ops = body["ops"].as_array().cloned().unwrap_or_default();
                let mut accepted = Vec::new();
                for op in &ops {
                    state.latest_seq += 1;
                    state.ops += 1;
                    accepted.push(json!({ "op_id": op["op_id"], "seq": state.latest_seq }));
                }
                Ok(json_response(
                    200,
                    json!({ "accepted": accepted, "latest_seq": state.latest_seq }),
                ))
            }
            ("GET", path) if path.starts_with("/v1/ledgers/") && path.contains("/ops") => {
                Ok(json_response(
                    200,
                    json!({
                        "ops": [],
                        "latest_seq": state.latest_seq,
                        "has_more": false,
                    }),
                ))
            }
            ("POST", path) if path.ends_with("/ack") => Ok(empty_response(204)),
            _ => Ok(empty_response(404)),
        }
    }
}

struct FakeProtector;

impl KeyProtector for FakeProtector {
    fn protect(&self, context: &str, key: &[u8; 32]) -> Result<Vec<u8>, KeyProtectionError> {
        self.protect_bytes(context, key)
    }

    fn unprotect(&self, context: &str, protected: &[u8]) -> Result<[u8; 32], KeyProtectionError> {
        self.unprotect_bytes(context, protected)?
            .try_into()
            .map_err(|_| KeyProtectionError::Failed)
    }

    fn protect_bytes(&self, context: &str, bytes: &[u8]) -> Result<Vec<u8>, KeyProtectionError> {
        let mut protected = format!("v1:{context}:").into_bytes();
        protected.extend_from_slice(bytes);
        Ok(protected)
    }

    fn unprotect_bytes(
        &self,
        context: &str,
        protected: &[u8],
    ) -> Result<Vec<u8>, KeyProtectionError> {
        let prefix = format!("v1:{context}:").into_bytes();
        protected
            .strip_prefix(prefix.as_slice())
            .map(<[u8]>::to_vec)
            .ok_or(KeyProtectionError::Failed)
    }
}

fn service(directory: &tempfile::TempDir) -> LedgerService {
    let mut service =
        LedgerService::new(directory.path().to_path_buf(), Box::new(FakeProtector)).unwrap();
    service
        .create(CreateLedgerRequest {
            name: "Household".to_string(),
            emoji: "🐳".to_string(),
            currency_code: "CNY".to_string(),
            time_zone_identifier: "Asia/Shanghai".to_string(),
            default_content: DefaultContent {
                cash_account_name: "Cash".to_string(),
                expense_category_names: vec!["Food".to_string()],
                income_category_names: vec!["Salary".to_string()],
            },
        })
        .unwrap();
    service
}

fn sign_in(service: &LedgerService, server: &FakeServer) {
    service::configure(service, "http://127.0.0.1:18080").unwrap();
    service::request_magic_link(service, server, "owner@example.invalid").unwrap();
    service::verify(service, server, "bluewhale://auth/verify?token=abc").unwrap();
}

fn other_device(name: &str) -> Value {
    let agreement = DeviceAgreementKey::generate()
        .unwrap()
        .public_key()
        .to_bytes();
    json!({
        "device_id": Uuid::now_v7().to_string(),
        "name": name,
        "platform": "windows",
        "signing_public_key": URL_SAFE_NO_PAD.encode([7_u8; 32]),
        "agreement_public_key": URL_SAFE_NO_PAD.encode(agreement),
        "status": "active",
        "registered_at": "2026-12-01T00:00:00Z",
        "revoked_at": null,
    })
}

#[test]
fn signing_in_registers_the_device_and_stores_the_session() {
    let directory = tempfile::tempdir().unwrap();
    let service = service(&directory);
    let server = FakeServer::new();

    sign_in(&service, &server);

    let status = service::status(&service);
    assert!(status.configured);
    assert!(status.signed_in);
    assert_eq!(status.email.as_deref(), Some("owner@example.invalid"));
    assert_eq!(status.server_url.as_deref(), Some("http://127.0.0.1:18080"));
    assert_eq!(server.state.lock().unwrap().magic_links, 1);

    let device = server.state.lock().unwrap().device.clone().unwrap();
    assert_eq!(device["platform"], "windows");
    let signing = device["signing_public_key"].as_str().unwrap();
    assert_eq!(
        URL_SAFE_NO_PAD.decode(signing).unwrap().len(),
        32,
        "the signing key is a raw 32-byte value"
    );
}

#[test]
fn enabling_a_ledger_registers_it_queues_local_data_and_syncs() {
    let directory = tempfile::tempdir().unwrap();
    let service = service(&directory);
    let server = FakeServer::new();
    sign_in(&service, &server);

    let status = service::enable_ledger(&service, &server).unwrap();

    assert!(status.ledger_enabled);
    assert_eq!(status.pending, 0);
    assert!(status.last_sync_at.is_some());
    let state = server.state.lock().unwrap();
    assert!(state.ledger_registered);
    assert!(state.ops > 0, "bootstrap operations were pushed");
    assert!(state.key_versions.contains(&1));
}

#[test]
fn a_rejected_access_token_is_rotated_once_and_the_push_is_retried() {
    let directory = tempfile::tempdir().unwrap();
    let service = service(&directory);
    let server = FakeServer::with_rejected_push();
    sign_in(&service, &server);

    let status = service::enable_ledger(&service, &server).unwrap();

    assert!(status.ledger_enabled);
    assert_eq!(server.state.lock().unwrap().refresh_calls, 1);
    assert!(server.ops() > 0, "the retried push was accepted");
}

#[test]
fn conflicts_of_a_fresh_ledger_are_empty_and_unknown_ids_are_reported() {
    let directory = tempfile::tempdir().unwrap();
    let service = service(&directory);
    let server = FakeServer::new();
    sign_in(&service, &server);
    service::enable_ledger(&service, &server).unwrap();

    assert!(service::conflicts(&service).unwrap().is_empty());
    assert_eq!(
        service::resolve_conflict(
            &service,
            &Uuid::now_v7().to_string(),
            ConflictResolution::Remote
        )
        .unwrap_err(),
        SyncError::ConflictNotFound
    );
}

#[test]
fn signing_out_keeps_the_device_and_removes_the_session() {
    let directory = tempfile::tempdir().unwrap();
    let service = service(&directory);
    let server = FakeServer::new();
    sign_in(&service, &server);

    service::sign_out(&service, &server).unwrap();

    let status = service::status(&service);
    assert!(!status.signed_in);
    assert!(status.configured);
    assert!(matches!(
        service::sync_now(&service, &server),
        Err(SyncError::NotSignedIn | SyncError::LedgerNotEnabled)
    ));
}

#[test]
fn revoking_another_device_rotates_the_ledger_key() {
    let directory = tempfile::tempdir().unwrap();
    let service = service(&directory);
    let server = FakeServer::new();
    sign_in(&service, &server);
    service::enable_ledger(&service, &server).unwrap();

    let extra = other_device("Laptop");
    let extra_id = extra["device_id"].as_str().unwrap().to_string();
    server.state.lock().unwrap().extra_devices.push(extra);

    service::revoke_device(&service, &server, &extra_id).unwrap();

    let state = server.state.lock().unwrap();
    assert_eq!(
        state.envelope_updates, 1,
        "the new key version was uploaded"
    );
    assert!(state.key_versions.contains(&2));
}

#[test]
fn revoking_the_current_device_signs_out() {
    let directory = tempfile::tempdir().unwrap();
    let service = service(&directory);
    let server = FakeServer::new();
    sign_in(&service, &server);
    service::enable_ledger(&service, &server).unwrap();

    let current = server.state.lock().unwrap().device.clone().unwrap();
    let current_id = current["device_id"].as_str().unwrap().to_string();

    service::revoke_device(&service, &server, &current_id).unwrap();

    assert!(!service::status(&service).signed_in);
}

#[test]
fn a_mutation_is_queued_once_sync_is_enabled() {
    let directory = tempfile::tempdir().unwrap();
    let service = service(&directory);
    let server = FakeServer::new();
    sign_in(&service, &server);
    service::enable_ledger(&service, &server).unwrap();

    let queue = service::active_change_queue(&service).expect("sync is enabled");
    let before = service::status(&service).pending;
    let database = service.active_database().unwrap();
    crate::master_data::create_tag(
        database,
        crate::master_data::CreateTagInput {
            name: "Work".to_string(),
            color_hex: "#3366cc".to_string(),
            description: None,
        },
        Some(&queue),
    )
    .unwrap();

    assert_eq!(service::status(&service).pending, before + 1);
}

struct FailingTransport;

impl HttpTransport for FailingTransport {
    fn send(&self, _request: &HttpRequest) -> Result<HttpResponse, SyncError> {
        Err(SyncError::Network)
    }
}

fn second_ledger(service: &mut LedgerService) {
    service
        .create(CreateLedgerRequest {
            name: "Business".to_string(),
            emoji: "📊".to_string(),
            currency_code: "CNY".to_string(),
            time_zone_identifier: "Asia/Shanghai".to_string(),
            default_content: DefaultContent {
                cash_account_name: "Cash".to_string(),
                expense_category_names: vec!["Food".to_string()],
                income_category_names: vec!["Salary".to_string()],
            },
        })
        .unwrap();
}

#[test]
fn a_background_pass_without_an_account_does_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let service = service(&directory);
    let server = FakeServer::new();

    let summary = service::sync_enabled_ledgers(&service, &server).unwrap();

    assert_eq!(summary, BackgroundSyncSummary::default());
    assert_eq!(server.state.lock().unwrap().ops, 0);
}

#[test]
fn a_background_pass_syncs_every_enabled_ledger() {
    let directory = tempfile::tempdir().unwrap();
    let mut service = service(&directory);
    let server = FakeServer::new();
    sign_in(&service, &server);
    service::enable_ledger(&service, &server).unwrap();

    second_ledger(&mut service);
    service::enable_ledger(&service, &server).unwrap();
    let active = service.active_profile().unwrap().id;

    let summary = service::sync_enabled_ledgers(&service, &server).unwrap();

    assert_eq!(summary.attempted, 2);
    assert_eq!(summary.succeeded, 2);
    assert_eq!(summary.failed, 0);
    assert_eq!(summary.first_error, None);
    assert_eq!(service.active_profile().unwrap().id, active);
}

#[test]
fn a_background_failure_is_recorded_on_the_ledger_and_reported() {
    let directory = tempfile::tempdir().unwrap();
    let service = service(&directory);
    let server = FakeServer::new();
    sign_in(&service, &server);
    service::enable_ledger(&service, &server).unwrap();
    let ledger_id = service.active_profile().unwrap().id;

    let summary = service::sync_enabled_ledgers(&service, &FailingTransport).unwrap();

    assert_eq!(summary.attempted, 1);
    assert_eq!(summary.succeeded, 0);
    assert_eq!(summary.failed, 1);
    assert_eq!(summary.first_error, Some("errors.sync_network"));
    let paths = SyncPaths::new(service.data_dir());
    let state = LedgerSyncState::load(&paths.ledger_state(&ledger_id)).unwrap();
    assert_eq!(state.last_error.as_deref(), Some("errors.sync_network"));
}
