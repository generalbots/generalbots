use super::*;
use botcoresecrets::SecretError;
use tracing::error;

/// The credential that owns the platform master key (#3242).
///
/// The name is the old environment variable, kept only as the registry label:
/// resolution goes to `secret/gbo/encryption` field `master_key`, and the
/// environment is never consulted. `JWT_SECRET` is no longer an alias — deriving
/// the message key from a signing key meant rotating one silently invalidated
/// every stored ciphertext.
pub const MASTER_KEY_SECRET: &str = "MESSAGE_ENCRYPTION_KEY";

pub(super) fn master_key_lock() -> &'static std::sync::RwLock<Option<Vec<u8>>> {
    MASTER_KEY.get_or_init(|| std::sync::RwLock::new(None))
}

/// Turns the Vault value into the 32-byte AES key.
///
/// A 64-character hex string is the key itself; any other value is hashed with
/// SHA-256 so an operator may store a passphrase of any length. Pure, so the
/// conversion is unit-tested without Vault.
pub fn derive_master_key(value: &str) -> Vec<u8> {
    if let Ok(bytes) = hex::decode(value) {
        if bytes.len() == 32 {
            return bytes;
        }
    }
    let mut hasher = Sha256::new();
    hasher.update(value.as_bytes());
    hasher.finalize().to_vec()
}

/// Reads the master key from Vault and caches it. Called after the Vault
/// provider is available (post-bootstrap). A failure is logged sanitized (path
/// and key, never the value) and leaves the cache untouched.
pub fn reload_master_key_from_vault() {
    match botcoresecrets::resolve_blocking(MASTER_KEY_SECRET).map(|value| derive_master_key(&value))
    {
        Ok(key) => {
            if let Ok(mut guard) = master_key_lock().write() {
                *guard = Some(key);
                info!("Master encryption key loaded from Vault");
            }
        }
        // A start-up operator must see this: without the Vault key every new
        // ciphertext uses an ephemeral key. The message names the path and the
        // key, never a value.
        Err(e) => error!("Master encryption key is not provisioned: {e}"),
    }
}

/// Resolves the master key, failing closed with a typed error when Vault does
/// not hold one.
///
/// Callers that must refuse to start (or refuse to write) use this. The error
/// names `secret/gbo/encryption::master_key` and never carries the value.
pub fn try_load_master_encryption_key() -> Result<Vec<u8>, SecretError> {
    // 1. Cached key (set by `reload_master_key_from_vault` at start-up).
    if let Ok(guard) = master_key_lock().read() {
        if let Some(ref key) = *guard {
            return Ok(key.clone());
        }
    }

    // 2. Vault. It may have been seeded after the boot-time reload (first run
    //    of a new stack), so ask directly instead of assuming absence.
    let value = botcoresecrets::resolve_blocking(MASTER_KEY_SECRET)?;
    let key = derive_master_key(&value);
    if let Ok(mut guard) = master_key_lock().write() {
        *guard = Some(key.clone());
    }
    info!("Master encryption key loaded from Vault");
    Ok(key)
}

/// The platform master key.
///
/// Compatibility wrapper for the many call sites that cannot propagate an
/// error. It prefers the Vault value; when Vault has none it logs the typed
/// failure (sanitized) and uses an ephemeral per-process key, which is a
/// degraded development mode — ciphertext written now is unreadable after the
/// next restart. New code should call [`try_load_master_encryption_key`].
pub fn load_master_encryption_key() -> Vec<u8> {
    match try_load_master_encryption_key() {
        Ok(key) => key,
        Err(e) => {
            warn!(
                "{e}. Using an ephemeral master key: stored messages will be unreadable after the next restart."
            );
            ephemeral_master_key()
        }
    }
}

/// A random key for this process only.
///
/// Take the write lock BEFORE minting a key and re-check the cache inside it:
/// otherwise two concurrent callers each generate a different random key and
/// overwrite one another, so a thread that encrypted with key A later reads
/// key B from the cache and decrypts to an empty string. That race made
/// botdrive's token round-trip unit test flaky under the parallel test runner.
fn ephemeral_master_key() -> Vec<u8> {
    let mut guard = match master_key_lock().write() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(ref key) = *guard {
        return key.clone();
    }
    let key: Vec<u8> = rand::random::<[u8; 32]>().to_vec();
    *guard = Some(key.clone());
    key
}

#[cfg(test)]
#[path = "master_key_lock_tests.rs"]
mod tests;
