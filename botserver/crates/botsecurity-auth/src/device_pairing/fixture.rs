//! Deterministic, idempotent device-pairing fixture (#4638).
//!
//! The committed JSON names one login code and one Free AI extension code for
//! the same synthetic account. Seeding is idempotent: repeating it leaves the
//! same two active codes in the store.

use super::{normalize_code, PairingKind, PairingStore};
use serde::Deserialize;
use uuid::Uuid;

pub const DEVICE_PAIRING_FIXTURE_JSON: &str =
    include_str!("../../fixtures/device_pairing_4638.json");

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FixtureEntry {
    pub user_id: String,
    pub email: String,
    pub code: String,
    pub expires_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct PairingFixture {
    pub issue: u32,
    pub ttl_seconds: i64,
    pub login: FixtureEntry,
    pub free_ai: FixtureEntry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureSeedReport {
    pub issue: u32,
    pub login_code: String,
    pub login_user_id: Uuid,
    pub login_email: String,
    pub login_expires_at: i64,
    pub free_ai_code: String,
    pub free_ai_user_id: Uuid,
    pub free_ai_email: String,
    pub free_ai_expires_at: i64,
    pub entries: usize,
}

/// Parses and validates the committed fixture.
pub fn load_fixture() -> Result<PairingFixture, String> {
    let fixture: PairingFixture =
        serde_json::from_str(DEVICE_PAIRING_FIXTURE_JSON).map_err(|error| error.to_string())?;
    if fixture.issue != 4638 {
        return Err(format!("unexpected fixture issue {}", fixture.issue));
    }
    if fixture.ttl_seconds <= 0 {
        return Err("fixture ttl_seconds must be positive".to_string());
    }
    if normalize_code(&fixture.login.code).is_empty()
        || normalize_code(&fixture.free_ai.code).is_empty()
    {
        return Err("fixture pairing codes must not be empty".to_string());
    }
    if normalize_code(&fixture.login.code) == normalize_code(&fixture.free_ai.code) {
        return Err("fixture login and free_ai codes must differ".to_string());
    }
    Ok(fixture)
}

fn parse_user_id(entry: &FixtureEntry) -> Result<Uuid, String> {
    let raw = entry.user_id.trim();
    Uuid::parse_str(raw).map_err(|error| format!("invalid fixture user_id {raw}: {error}"))
}

/// Seeds the fixture into a caller-owned store. Calling this twice with the
/// same fixture produces identical active codes and the same entry count.
pub fn seed_fixture_in(
    store: &mut PairingStore,
    fixture: &PairingFixture,
) -> Result<FixtureSeedReport, String> {
    let login_user_id = parse_user_id(&fixture.login)?;
    let free_ai_user_id = parse_user_id(&fixture.free_ai)?;
    let login_code = store
        .seed(
            login_user_id,
            PairingKind::Login,
            &fixture.login.code,
            fixture.login.expires_at,
        )
        .ok_or_else(|| "fixture login code is empty".to_string())?;
    let free_ai_code = store
        .seed(
            free_ai_user_id,
            PairingKind::FreeAi,
            &fixture.free_ai.code,
            fixture.free_ai.expires_at,
        )
        .ok_or_else(|| "fixture free_ai code is empty".to_string())?;
    Ok(FixtureSeedReport {
        issue: fixture.issue,
        login_code: login_code.code,
        login_user_id,
        login_email: fixture.login.email.clone(),
        login_expires_at: login_code.expires_at,
        free_ai_code: free_ai_code.code,
        free_ai_user_id,
        free_ai_email: fixture.free_ai.email.clone(),
        free_ai_expires_at: free_ai_code.expires_at,
        entries: store.len(),
    })
}

/// Seeds the fixture into a store after resetting it, so the result is always
/// the same deterministic two-entry state.
pub fn reset_and_seed_fixture_in(
    store: &mut PairingStore,
    fixture: &PairingFixture,
) -> Result<FixtureSeedReport, String> {
    store.reset();
    seed_fixture_in(store, fixture)
}
