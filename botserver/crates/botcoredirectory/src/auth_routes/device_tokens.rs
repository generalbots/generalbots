//! Device-scoped login token revocation check (#4638).
//!
//! Login tokens minted by device pairing carry the `gb_dev_` prefix and are
//! recorded (hashed) in the canonical `auth_device_grants` table bound to the
//! paired device/request. Revoking the grant marks it revoked; every auth
//! resolution path consults this check so a cached session cannot outlive
//! revocation.

use diesel::prelude::*;
use diesel::sql_types::Bool;
use sha2::{Digest, Sha256};

use super::SESSION_POOL;

/// Returns true when `token` is not a device-scoped login token, or when its
/// device grant is active and unrevoked. Fails closed when the database pool
/// is unavailable for a device token.
pub fn device_login_token_active(token: &str) -> bool {
    if !token.starts_with("gb_dev_") {
        return true;
    }
    let Some(pool) = SESSION_POOL.get() else {
        return false;
    };
    let Ok(mut conn) = pool.get() else {
        return false;
    };
    let token_hash = format!("{:x}", Sha256::digest(token.as_bytes()));
    #[derive(diesel::QueryableByName)]
    struct Marker {
        #[diesel(sql_type = Bool)]
        active: bool,
    }
    diesel::sql_query(
        "SELECT EXISTS (SELECT 1 FROM auth_device_grants g \
         WHERE g.token_hash = $1 AND g.purpose = 'login' AND g.revoked_at IS NULL \
           AND (g.expires_at IS NULL OR g.expires_at > NOW())) AS active",
    )
    .bind::<diesel::sql_types::Text, _>(&token_hash)
    .get_result::<Marker>(&mut conn)
    .map(|row| row.active)
    .unwrap_or(false)
}
