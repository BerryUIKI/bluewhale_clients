//! Sync for the desktop client: device identity, sign-in, ledger registration,
//! local change queueing, runs, conflicts, and device management.
//!
//! Sync is optional. A ledger that has not enabled it never loads sync keys and
//! never writes to the outbox, so every local feature keeps working offline.

pub mod auth;
pub mod config;
pub mod error;
pub mod identity;
pub mod queue;
pub mod restore;
pub mod runner;
pub mod service;
pub mod transport;

#[cfg(test)]
#[path = "service_tests.rs"]
mod service_tests;

pub use error::SyncError;
pub use queue::ChangeQueue;
pub use restore::{RemoteLedger, remote_ledgers, restore};
pub use service::{
    BackgroundSyncSummary, ConflictResolution, ConflictSummary, DeviceSummary, SyncOutcomeSummary,
    SyncStatus,
};
pub use transport::{HttpRequest, HttpResponse, HttpTransport, UreqTransport};
