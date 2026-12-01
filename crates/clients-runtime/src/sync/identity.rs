//! Device identity and ledger key material, protected by the platform key store.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::ErrorKind;

use clients_platform::KeyProtector;
use core_crypto::{
    DeviceAgreementKey, DeviceSigningKey, DeviceVerifyingKey, KeyVersion, SymmetricKey,
};
use core_sync::SyncKeys;
use uuid::Uuid;
use zeroize::Zeroizing;

use super::error::SyncError;
use crate::sync::config::{AccountConfig, LedgerSyncState, SyncPaths};

/// This device's signing and key-agreement keys.
pub struct DeviceIdentity {
    signing: DeviceSigningKey,
    agreement: DeviceAgreementKey,
}

impl fmt::Debug for DeviceIdentity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("DeviceIdentity(<redacted>)")
    }
}

impl DeviceIdentity {
    /// Generates a new identity from the operating system random source.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Internal`] when the random source fails.
    pub fn generate() -> Result<Self, SyncError> {
        let signing = DeviceSigningKey::generate().map_err(|_| SyncError::Internal)?;
        let agreement = DeviceAgreementKey::generate().map_err(|_| SyncError::Internal)?;
        Ok(Self { signing, agreement })
    }

    /// Rebuilds an identity from its stored secret bytes.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::KeyProtection`] when the bytes are malformed.
    pub fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        if bytes.len() != 64 {
            return Err(SyncError::KeyProtection);
        }
        let mut seed = [0_u8; 32];
        seed.copy_from_slice(&bytes[..32]);
        let mut secret = [0_u8; 32];
        secret.copy_from_slice(&bytes[32..]);
        Ok(Self {
            signing: DeviceSigningKey::from_seed(seed),
            agreement: DeviceAgreementKey::from_bytes(secret),
        })
    }

    /// Returns the secret bytes: the signing seed followed by the agreement
    /// secret.
    #[must_use]
    pub fn encode(&self) -> Zeroizing<Vec<u8>> {
        let seed = self.signing.to_seed();
        let secret = self.agreement.to_bytes();
        let mut bytes = Zeroizing::new(Vec::with_capacity(64));
        bytes.extend_from_slice(seed.as_ref());
        bytes.extend_from_slice(secret.as_ref());
        bytes
    }

    /// Returns the signing key.
    #[must_use]
    pub fn signing(&self) -> &DeviceSigningKey {
        &self.signing
    }

    /// Returns the agreement key.
    #[must_use]
    pub fn agreement(&self) -> &DeviceAgreementKey {
        &self.agreement
    }

    /// Returns the signing public key.
    #[must_use]
    pub fn verifying_key(&self) -> DeviceVerifyingKey {
        self.signing.public_key()
    }
}

fn device_context(device_id: &str) -> String {
    format!("sync-device:{device_id}")
}

/// Stores the identity, protected for this user and device.
///
/// # Errors
///
/// Returns [`SyncError::KeyProtection`] when the platform refuses protection
/// and [`SyncError::Internal`] when the file cannot be written.
pub fn save_device(
    paths: &SyncPaths,
    protector: &dyn KeyProtector,
    device_id: &str,
    identity: &DeviceIdentity,
) -> Result<(), SyncError> {
    let protected = protector
        .protect_bytes(&device_context(device_id), identity.encode().as_ref())
        .map_err(|_| SyncError::KeyProtection)?;
    let path = paths.device();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| SyncError::Internal)?;
    }
    fs::write(&path, protected).map_err(|_| SyncError::Internal)
}

/// Loads the identity, when one has been stored.
///
/// # Errors
///
/// Returns [`SyncError::KeyProtection`] when the stored bytes cannot be
/// unprotected and [`SyncError::Internal`] for an unreadable file.
pub fn load_device(
    paths: &SyncPaths,
    protector: &dyn KeyProtector,
    device_id: &str,
) -> Result<Option<DeviceIdentity>, SyncError> {
    let path = paths.device();
    let protected = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(SyncError::Internal),
    };
    let bytes = protector
        .unprotect_bytes(&device_context(device_id), &protected)
        .map_err(|_| SyncError::KeyProtection)?;
    DeviceIdentity::decode(&bytes).map(Some)
}

fn ledger_key_context(ledger_id: &str, version: u32) -> String {
    format!("sync-ledger:{ledger_id}:v{version}")
}

/// Stores a ledger data key for a version.
///
/// # Errors
///
/// Returns [`SyncError::KeyProtection`] when the platform refuses protection
/// and [`SyncError::Internal`] when the file cannot be written.
pub fn save_ledger_key(
    paths: &SyncPaths,
    protector: &dyn KeyProtector,
    ledger_id: &str,
    version: u32,
    key: &SymmetricKey,
) -> Result<(), SyncError> {
    let protected = protector
        .protect_bytes(&ledger_key_context(ledger_id, version), key.expose_secret())
        .map_err(|_| SyncError::KeyProtection)?;
    let path = paths.ledger_key(ledger_id, version);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| SyncError::Internal)?;
    }
    fs::write(&path, protected).map_err(|_| SyncError::Internal)
}

fn load_ledger_key(
    paths: &SyncPaths,
    protector: &dyn KeyProtector,
    ledger_id: &str,
    version: u32,
) -> Result<Option<SymmetricKey>, SyncError> {
    let path = paths.ledger_key(ledger_id, version);
    let protected = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(SyncError::Internal),
    };
    let bytes = protector
        .unprotect_bytes(&ledger_key_context(ledger_id, version), &protected)
        .map_err(|_| SyncError::KeyProtection)?;
    let secret: [u8; 32] = bytes.try_into().map_err(|_| SyncError::KeyProtection)?;
    Ok(Some(SymmetricKey::from_bytes(secret)))
}

/// The key material a sync operation needs for one ledger.
pub struct LedgerKeyMaterial {
    /// The ledger identity.
    pub ledger_id: Uuid,
    /// This device's identity.
    pub device_id: Uuid,
    /// The signing seed of this device.
    pub signing_seed: Zeroizing<[u8; 32]>,
    /// The signing public key of this device.
    pub verifying_key: DeviceVerifyingKey,
    /// Known ledger key versions and their secrets.
    pub ledger_keys: BTreeMap<u32, Zeroizing<[u8; 32]>>,
    /// The version used for new operations.
    pub current_key_version: u32,
}

impl LedgerKeyMaterial {
    /// Builds engine keys, with this device's verifying key always included.
    #[must_use]
    pub fn sync_keys(&self, mut verifying_keys: BTreeMap<Uuid, DeviceVerifyingKey>) -> SyncKeys {
        verifying_keys.insert(self.device_id, self.verifying_key.clone());
        let ledger_keys: BTreeMap<u32, SymmetricKey> = self
            .ledger_keys
            .iter()
            .map(|(version, secret)| (*version, SymmetricKey::from_bytes(**secret)))
            .collect();
        SyncKeys {
            ledger_id: self.ledger_id,
            device_id: self.device_id,
            signing_key: DeviceSigningKey::from_seed(*self.signing_seed),
            verifying_keys,
            ledger_keys,
            current_key_version: KeyVersion::new(self.current_key_version)
                .unwrap_or(KeyVersion::INITIAL),
        }
    }

    /// Returns the current ledger data key.
    #[must_use]
    pub fn current_key(&self) -> Option<SymmetricKey> {
        self.ledger_keys
            .get(&self.current_key_version)
            .map(|secret| SymmetricKey::from_bytes(**secret))
    }

    /// Returns a specific ledger data key.
    #[must_use]
    pub fn key(&self, version: u32) -> Option<SymmetricKey> {
        self.ledger_keys
            .get(&version)
            .map(|secret| SymmetricKey::from_bytes(**secret))
    }
}

/// Loads the key material for a ledger, when sync has been enabled for it.
///
/// # Errors
///
/// Returns [`SyncError::KeyProtection`] when a stored secret cannot be
/// unprotected, [`SyncError::KeyMaterialMissing`] when the device identity is
/// missing, and [`SyncError::Internal`] for unreadable files.
pub fn load_material(
    paths: &SyncPaths,
    protector: &dyn KeyProtector,
    ledger_id: Uuid,
) -> Result<Option<LedgerKeyMaterial>, SyncError> {
    let Some(account) = AccountConfig::load(&paths.account())? else {
        return Ok(None);
    };
    let device_id = Uuid::parse_str(&account.device_id).map_err(|_| SyncError::Internal)?;
    let Some(identity) = load_device(paths, protector, &account.device_id)? else {
        return Ok(None);
    };
    let ledger_key = ledger_id.to_string();
    let state = LedgerSyncState::load(&paths.ledger_state(&ledger_key))?;
    let versions = paths.ledger_key_versions(&ledger_key);
    if versions.is_empty() {
        return Ok(None);
    }
    let mut ledger_keys = BTreeMap::new();
    for version in versions {
        if let Some(key) = load_ledger_key(paths, protector, &ledger_key, version)? {
            ledger_keys.insert(version, Zeroizing::new(*key.expose_secret()));
        }
    }
    if ledger_keys.is_empty() {
        return Ok(None);
    }
    Ok(Some(LedgerKeyMaterial {
        ledger_id,
        device_id,
        signing_seed: Zeroizing::new(*identity.signing().to_seed()),
        verifying_key: identity.verifying_key(),
        ledger_keys,
        current_key_version: state.current_key_version,
    }))
}

/// Returns whether a protected device identity file exists.
#[must_use]
pub fn device_exists(paths: &SyncPaths) -> bool {
    paths.device().exists()
}

#[cfg(test)]
mod tests {
    use super::*;
    use clients_platform::KeyProtectionError;

    struct FakeProtector;

    impl KeyProtector for FakeProtector {
        fn protect(&self, context: &str, key: &[u8; 32]) -> Result<Vec<u8>, KeyProtectionError> {
            self.protect_bytes(context, key)
        }

        fn unprotect(
            &self,
            context: &str,
            protected: &[u8],
        ) -> Result<[u8; 32], KeyProtectionError> {
            self.unprotect_bytes(context, protected)?
                .try_into()
                .map_err(|_| KeyProtectionError::Failed)
        }

        fn protect_bytes(
            &self,
            context: &str,
            bytes: &[u8],
        ) -> Result<Vec<u8>, KeyProtectionError> {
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

    #[test]
    fn a_device_identity_round_trips_through_the_protector() {
        let directory = tempfile::tempdir().unwrap();
        let paths = SyncPaths::new(directory.path());
        let protector = FakeProtector;
        let identity = DeviceIdentity::generate().unwrap();
        save_device(&paths, &protector, "device-1", &identity).unwrap();

        let loaded = load_device(&paths, &protector, "device-1")
            .unwrap()
            .unwrap();
        assert_eq!(loaded.verifying_key(), identity.verifying_key());
        assert_eq!(
            loaded.agreement().public_key().to_bytes(),
            identity.agreement().public_key().to_bytes()
        );

        // The context binds the file to the device identity.
        assert_eq!(
            load_device(&paths, &protector, "device-2").unwrap_err(),
            SyncError::KeyProtection
        );
    }

    #[test]
    fn ledger_keys_are_stored_per_version() {
        let directory = tempfile::tempdir().unwrap();
        let paths = SyncPaths::new(directory.path());
        let protector = FakeProtector;
        let key = SymmetricKey::generate().unwrap();
        save_ledger_key(&paths, &protector, "ledger-1", 1, &key).unwrap();
        save_ledger_key(&paths, &protector, "ledger-1", 2, &key).unwrap();

        assert_eq!(paths.ledger_key_versions("ledger-1"), vec![1, 2]);
        assert_eq!(
            load_ledger_key(&paths, &protector, "ledger-1", 1)
                .unwrap()
                .unwrap()
                .expose_secret(),
            key.expose_secret()
        );
        assert!(
            load_ledger_key(&paths, &protector, "ledger-1", 3)
                .unwrap()
                .is_none()
        );
    }
}
