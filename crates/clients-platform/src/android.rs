//! Android Keystore key protection.
//!
//! The wrapping key is generated inside the Android keystore, is bound to this
//! application, and never leaves the keystore. Protected blobs are AES-256-GCM
//! with the ledger context as associated data, so a blob copied to another
//! ledger directory fails authentication.
//!
//! A blob is laid out as `version (1) || IV (12) || ciphertext || tag (16)`.
//!
//! The keystore is reached through the Java VM that the Tauri runtime installs
//! in `ndk-context` during activity creation, before the Rust entry point runs.

use jni::JNIEnv;
use jni::objects::{JByteArray, JObject, JObjectArray, JValue, JValueOwned};
use jni::sys::jsize;

use crate::{KeyProtectionError, KeyProtector};

const KEY_ALIAS: &str = "com.berryui.bluewhale.ledger-key.v1";
const KEY_STORE: &str = "AndroidKeyStore";
const KEY_ALGORITHM: &str = "AES";
const TRANSFORMATION: &str = "AES/GCM/NoPadding";
const GCM_TAG_BITS: i32 = 128;
const IV_LEN: usize = 12;
const BLOB_VERSION: u8 = 1;
const HEADER_LEN: usize = 1 + IV_LEN;
const AAD_PREFIX: &[u8] = b"com.berryui.bluewhale/ledger-key/v1:";

// Values of `android.security.keystore.KeyProperties` and `javax.crypto.Cipher`.
const PURPOSE_ENCRYPT: i32 = 1;
const PURPOSE_DECRYPT: i32 = 2;
const CIPHER_ENCRYPT_MODE: i32 = 1;
const CIPHER_DECRYPT_MODE: i32 = 2;

/// Protects ledger database keys with a key held by the Android keystore.
#[derive(Debug, Default, Clone, Copy)]
pub struct AndroidKeyProtector;

impl AndroidKeyProtector {
    /// Returns a protector when the Android runtime has provided its Java VM.
    ///
    /// # Errors
    ///
    /// Returns [`KeyProtectionError::Unavailable`] before the Tauri runtime has
    /// initialized the Android context.
    pub fn new() -> Result<Self, KeyProtectionError> {
        vm().map(|_| Self)
    }
}

impl KeyProtector for AndroidKeyProtector {
    fn protect(&self, context: &str, key: &[u8; 32]) -> Result<Vec<u8>, KeyProtectionError> {
        self.protect_bytes(context, key)
    }

    fn unprotect(&self, context: &str, protected: &[u8]) -> Result<[u8; 32], KeyProtectionError> {
        self.unprotect_bytes(context, protected)?
            .try_into()
            .map_err(|_| KeyProtectionError::Failed)
    }

    fn protect_bytes(&self, context: &str, bytes: &[u8]) -> Result<Vec<u8>, KeyProtectionError> {
        with_env(|env| encrypt(env, context, bytes))
    }

    fn unprotect_bytes(
        &self,
        context: &str,
        protected: &[u8],
    ) -> Result<Vec<u8>, KeyProtectionError> {
        let (version, rest) = protected.split_first().ok_or(KeyProtectionError::Failed)?;
        if *version != BLOB_VERSION || rest.len() <= IV_LEN {
            return Err(KeyProtectionError::Failed);
        }
        let (iv, ciphertext) = rest.split_at(IV_LEN);
        with_env(|env| decrypt(env, context, iv, ciphertext))
    }
}

/// Builds a keystore cipher with the ledger context as associated data, runs
/// one `Cipher` operation, and returns its result.
fn with_env<T>(
    operation: impl FnOnce(&mut JNIEnv<'_>) -> Result<T, KeyProtectionError>,
) -> Result<T, KeyProtectionError> {
    let vm = vm()?;
    let mut guard = vm
        .attach_current_thread()
        .map_err(|_| KeyProtectionError::Unavailable)?;
    let result = operation(&mut guard);
    if result.is_err() {
        // A pending Java exception would fail every later call on this thread.
        let _ = guard.exception_clear();
    }
    result
}

/// The Java VM recorded for callers that run without an Android activity,
/// such as the background sync worker. Stored as a pointer so the static stays
/// `Sync`; the VM lives for the lifetime of the process.
static INSTALLED_VM: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// Records the process JavaVM for keystore access outside an activity.
///
/// The Tauri runtime installs the VM in `ndk-context` when an activity is
/// created. A WorkManager worker has no activity, so its JNI entry point calls
/// this before using [`AndroidKeyProtector`]. The first call wins.
pub fn install_java_vm(vm: &jni::JavaVM) {
    let _ = INSTALLED_VM.set(vm.get_java_vm_pointer() as usize);
}

#[allow(unsafe_code)]
fn vm() -> Result<jni::JavaVM, KeyProtectionError> {
    if let Some(installed) = INSTALLED_VM.get() {
        let pointer = *installed as *mut jni::sys::JavaVM;
        return unsafe { jni::JavaVM::from_raw(pointer) }
            .map_err(|_| KeyProtectionError::Unavailable);
    }
    // `android_context` panics when Tauri has not installed the context yet;
    // report that as an unavailable keystore instead of unwinding.
    let pointer = std::panic::catch_unwind(|| ndk_context::android_context().vm())
        .map_err(|_| KeyProtectionError::Unavailable)?;
    if pointer.is_null() {
        return Err(KeyProtectionError::Unavailable);
    }
    let vm = unsafe { jni::JavaVM::from_raw(pointer.cast()) }
        .map_err(|_| KeyProtectionError::Unavailable)?;
    Ok(vm)
}

fn aad(context: &str) -> Vec<u8> {
    let mut value = AAD_PREFIX.to_vec();
    value.extend_from_slice(context.as_bytes());
    value
}

fn java<T>(result: jni::errors::Result<T>) -> Result<T, KeyProtectionError> {
    result.map_err(|_| KeyProtectionError::Failed)
}

fn into_object(value: JValueOwned<'_>) -> Result<JObject<'_>, KeyProtectionError> {
    java(value.l())
}

fn into_boolean(value: JValueOwned<'_>) -> Result<bool, KeyProtectionError> {
    java(value.z())
}

fn encrypt(
    env: &mut JNIEnv<'_>,
    context: &str,
    bytes: &[u8],
) -> Result<Vec<u8>, KeyProtectionError> {
    let key = secret_key(env)?;
    let cipher = cipher(env)?;
    java(env.call_method(
        &cipher,
        "init",
        "(ILjava/security/Key;)V",
        &[JValue::Int(CIPHER_ENCRYPT_MODE), JValue::Object(&key)],
    ))?;
    let associated = java(env.byte_array_from_slice(&aad(context)))?;
    java(env.call_method(
        &cipher,
        "updateAAD",
        "([B)V",
        &[JValue::Object(&associated)],
    ))?;

    let iv = into_object(java(env.call_method(&cipher, "getIV", "()[B", &[]))?)?;
    let iv = java(env.convert_byte_array(JByteArray::from(iv)))?;
    if iv.len() != IV_LEN {
        return Err(KeyProtectionError::Failed);
    }

    let plaintext = java(env.byte_array_from_slice(bytes))?;
    let ciphertext = into_object(java(env.call_method(
        &cipher,
        "doFinal",
        "([B)[B",
        &[JValue::Object(&plaintext)],
    ))?)?;
    let ciphertext = java(env.convert_byte_array(JByteArray::from(ciphertext)))?;

    let mut blob = Vec::with_capacity(HEADER_LEN + ciphertext.len());
    blob.push(BLOB_VERSION);
    blob.extend_from_slice(&iv);
    blob.extend_from_slice(&ciphertext);
    Ok(blob)
}

fn decrypt(
    env: &mut JNIEnv<'_>,
    context: &str,
    iv: &[u8],
    ciphertext: &[u8],
) -> Result<Vec<u8>, KeyProtectionError> {
    let key = secret_key(env)?;
    let cipher = cipher(env)?;
    let iv = java(env.byte_array_from_slice(iv))?;
    let spec = java(env.new_object(
        "javax/crypto/spec/GCMParameterSpec",
        "(I[B)V",
        &[JValue::Int(GCM_TAG_BITS), JValue::Object(&iv)],
    ))?;
    java(env.call_method(
        &cipher,
        "init",
        "(ILjava/security/Key;Ljava/security/spec/AlgorithmParameterSpec;)V",
        &[
            JValue::Int(CIPHER_DECRYPT_MODE),
            JValue::Object(&key),
            JValue::Object(&spec),
        ],
    ))?;
    let associated = java(env.byte_array_from_slice(&aad(context)))?;
    java(env.call_method(
        &cipher,
        "updateAAD",
        "([B)V",
        &[JValue::Object(&associated)],
    ))?;

    let ciphertext = java(env.byte_array_from_slice(ciphertext))?;
    let plaintext = into_object(java(env.call_method(
        &cipher,
        "doFinal",
        "([B)[B",
        &[JValue::Object(&ciphertext)],
    ))?)?;
    java(env.convert_byte_array(JByteArray::from(plaintext)))
}

fn cipher<'local>(env: &mut JNIEnv<'local>) -> Result<JObject<'local>, KeyProtectionError> {
    let transformation = java(env.new_string(TRANSFORMATION))?;
    into_object(java(env.call_static_method(
        "javax/crypto/Cipher",
        "getInstance",
        "(Ljava/lang/String;)Ljavax/crypto/Cipher;",
        &[JValue::Object(&transformation)],
    ))?)
}

/// Returns the application's secret key, generating it on first use.
fn secret_key<'local>(env: &mut JNIEnv<'local>) -> Result<JObject<'local>, KeyProtectionError> {
    let provider = java(env.new_string(KEY_STORE))?;
    let key_store = into_object(java(env.call_static_method(
        "java/security/KeyStore",
        "getInstance",
        "(Ljava/lang/String;)Ljava/security/KeyStore;",
        &[JValue::Object(&provider)],
    ))?)?;
    java(env.call_method(
        &key_store,
        "load",
        "(Ljava/security/KeyStore$LoadStoreParameter;)V",
        &[JValue::Object(&JObject::null())],
    ))?;

    let alias = java(env.new_string(KEY_ALIAS))?;
    let present = into_boolean(java(env.call_method(
        &key_store,
        "containsAlias",
        "(Ljava/lang/String;)Z",
        &[JValue::Object(&alias)],
    ))?)?;
    if !present {
        generate_key(env)?;
    }

    let entry = into_object(java(env.call_method(
        &key_store,
        "getEntry",
        "(Ljava/lang/String;Ljava/security/KeyStore$ProtectionParameter;)Ljava/security/KeyStore$Entry;",
        &[JValue::Object(&alias), JValue::Object(&JObject::null())],
    ))?)?;
    if !java(env.is_instance_of(&entry, "java/security/KeyStore$SecretKeyEntry"))? {
        return Err(KeyProtectionError::Failed);
    }
    into_object(java(env.call_method(
        &entry,
        "getSecretKey",
        "()Ljavax/crypto/SecretKey;",
        &[],
    ))?)
}

fn generate_key(env: &mut JNIEnv<'_>) -> Result<(), KeyProtectionError> {
    let alias = java(env.new_string(KEY_ALIAS))?;
    let builder = java(env.new_object(
        "android/security/keystore/KeyGenParameterSpec$Builder",
        "(Ljava/lang/String;I)V",
        &[
            JValue::Object(&alias),
            JValue::Int(PURPOSE_ENCRYPT | PURPOSE_DECRYPT),
        ],
    ))?;
    let block_modes = string_array(env, &["GCM"])?;
    let paddings = string_array(env, &["NoPadding"])?;
    java(env.call_method(
        &builder,
        "setBlockModes",
        "([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
        &[JValue::Object(&block_modes)],
    ))?;
    java(env.call_method(
        &builder,
        "setEncryptionPaddings",
        "([Ljava/lang/String;)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
        &[JValue::Object(&paddings)],
    ))?;
    java(env.call_method(
        &builder,
        "setRandomizedEncryptionRequired",
        "(Z)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
        &[JValue::Bool(1)],
    ))?;
    // The ledger key is used while the application runs in the foreground; the
    // application lock is a separate, later control.
    java(env.call_method(
        &builder,
        "setUserAuthenticationRequired",
        "(Z)Landroid/security/keystore/KeyGenParameterSpec$Builder;",
        &[JValue::Bool(0)],
    ))?;

    let spec = into_object(java(env.call_method(
        &builder,
        "build",
        "()Landroid/security/keystore/KeyGenParameterSpec;",
        &[],
    ))?)?;
    let algorithm = java(env.new_string(KEY_ALGORITHM))?;
    let provider = java(env.new_string(KEY_STORE))?;
    let generator = into_object(java(env.call_static_method(
        "javax/crypto/KeyGenerator",
        "getInstance",
        "(Ljava/lang/String;Ljava/lang/String;)Ljavax/crypto/KeyGenerator;",
        &[JValue::Object(&algorithm), JValue::Object(&provider)],
    ))?)?;
    java(env.call_method(
        &generator,
        "init",
        "(Ljava/security/spec/AlgorithmParameterSpec;)V",
        &[JValue::Object(&spec)],
    ))?;
    java(env.call_method(&generator, "generateKey", "()Ljavax/crypto/SecretKey;", &[]))?;
    Ok(())
}

fn string_array<'local>(
    env: &mut JNIEnv<'local>,
    values: &[&str],
) -> Result<JObjectArray<'local>, KeyProtectionError> {
    let length = jsize::try_from(values.len()).map_err(|_| KeyProtectionError::Failed)?;
    let array = java(env.new_object_array(length, "java/lang/String", JObject::null()))?;
    for (position, value) in values.iter().enumerate() {
        let index = jsize::try_from(position).map_err(|_| KeyProtectionError::Failed)?;
        let string = java(env.new_string(*value))?;
        java(env.set_object_array_element(&array, index, &string))?;
    }
    Ok(array)
}
