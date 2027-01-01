use super::fixture::{load_fixture, reset_and_seed_fixture_in, seed_fixture_in};
use super::*;

fn user() -> Uuid {
    Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap_or_else(|_| Uuid::nil())
}

#[test]
fn normalize_and_format_are_stable() {
    assert_eq!(normalize_code(" pair-logn-4638 "), "PAIRLOGN4638");
    assert_eq!(format_code("PAIRLOGN4638"), "PAIR-LOGN-4638");
    assert_eq!(format_code(""), "");
    assert_eq!(PairingKind::parse("free-ai"), Some(PairingKind::FreeAi));
    assert_eq!(PairingKind::parse("login"), Some(PairingKind::Login));
    assert_eq!(PairingKind::parse("unknown"), None);
}

#[test]
fn create_is_single_active_per_purpose_and_expires() {
    let mut store = PairingStore::default();
    let now = 1_700_000_000;
    let first = store.create(user(), PairingKind::Login, now);
    let second = store.create(user(), PairingKind::Login, now + 1);
    assert_ne!(first.code, second.code);
    assert_eq!(store.len(), 1);
    assert_eq!(
        store.active(user(), PairingKind::Login, now + 2).map(|c| c.code),
        Some(second.code.clone())
    );
    assert!(store
        .active(user(), PairingKind::Login, second.expires_at)
        .is_none());
}

#[test]
fn claim_redeems_once_and_refuses_wrong_kind_or_expired() {
    let mut store = PairingStore::default();
    let now = 1_700_000_000;
    let login = store.create(user(), PairingKind::Login, now);
    let claimed = store.claim(&login.code, PairingKind::Login, now + 1);
    assert_eq!(
        claimed,
        Ok(ClaimedPairing {
            user_id: user(),
            kind: PairingKind::Login,
        })
    );
    assert_eq!(
        store.claim(&login.code, PairingKind::Login, now + 2),
        Err(PairingError::Invalid)
    );

    let free = store.create(user(), PairingKind::FreeAi, now);
    assert_eq!(
        store.claim(&free.code, PairingKind::Login, now + 1),
        Err(PairingError::Invalid)
    );
    assert!(store.active(user(), PairingKind::FreeAi, now + 1).is_some());
    assert_eq!(
        store.claim(&free.code, PairingKind::FreeAi, free.expires_at),
        Err(PairingError::Expired)
    );
}

#[test]
fn clear_only_removes_the_requested_purpose() {
    let mut store = PairingStore::default();
    let now = 1_700_000_000;
    store.create(user(), PairingKind::Login, now);
    store.create(user(), PairingKind::FreeAi, now);
    store.clear(user(), PairingKind::FreeAi);
    assert!(store.active(user(), PairingKind::Login, now + 1).is_some());
    assert!(store.active(user(), PairingKind::FreeAi, now + 1).is_none());
    store.clear_all(user());
    assert!(store.is_empty());
}

#[test]
fn committed_fixture_is_valid_and_seeding_is_idempotent() -> Result<(), String> {
    let fixture = load_fixture()?;
    assert_eq!(fixture.login.code, "PAIR-LOGN-4638");
    assert_eq!(fixture.free_ai.code, "PAIR-FREE-4638");
    let mut store = PairingStore::default();
    let first = reset_and_seed_fixture_in(&mut store, &fixture)?;
    let second = seed_fixture_in(&mut store, &fixture)?;
    assert_eq!(first, second);
    assert_eq!(first.entries, 2);
    assert_eq!(store.len(), 2);
    let now = 1_799_000_000;
    assert_eq!(
        store
            .active(first.login_user_id, PairingKind::Login, now)
            .map(|code| code.code),
        Some("PAIR-LOGN-4638".to_string())
    );
    assert_eq!(
        store
            .active(first.free_ai_user_id, PairingKind::FreeAi, now)
            .map(|code| code.code),
        Some("PAIR-FREE-4638".to_string())
    );
    assert_eq!(
        store.claim("pair logn 4638", PairingKind::Login, now),
        Ok(ClaimedPairing {
            user_id: first.login_user_id,
            kind: PairingKind::Login,
        })
    );
    Ok(())
}

#[test]
fn pair_state_machine_and_terminal_states_are_explicit() {
    for state in [
        PairingState::Pending,
        PairingState::Approved,
        PairingState::Denied,
        PairingState::Cancelled,
        PairingState::Claimed,
        PairingState::Expired,
    ] {
        assert_eq!(PairingState::parse(state.as_str()), Some(state));
    }
    assert_eq!(PairingState::parse("consumed"), Some(PairingState::Claimed));
    assert!(!PairingState::Pending.is_terminal());
    assert!(PairingState::Approved.is_claimable());
    assert!(!PairingState::Pending.is_claimable());
    assert!(PairingState::Denied.is_terminal());
    assert!(PairingState::Cancelled.is_terminal());
    assert!(PairingState::Claimed.is_terminal());
    assert!(PairingState::Expired.is_terminal());
    assert_eq!(PairingError::Denied.code(), "pairing-request-denied");
    assert_eq!(PairingError::Cancelled.code(), "pairing-request-cancelled");
    assert_eq!(PairingError::NotApproved.code(), "pairing-not-approved");
    assert_eq!(PairingError::CrossOrigin.code(), "pairing-cross-origin");
}

#[test]
fn codes_and_tokens_are_hashed_deterministically_and_scoped() {
    let code_hash = hash_code(" pair-logn-4638 ");
    assert_eq!(code_hash, hash_secret("PAIRLOGN4638"));
    assert_eq!(code_hash.len(), 64);
    assert!(!code_hash.contains("PAIRLOGN4638"));
    assert!(is_valid_code_shape("PAIR-LOGN-4638"));
    assert!(!is_valid_code_shape("SHORT"));
    let login = generate_scoped_token(SCOPE_LOGIN);
    let relay = generate_scoped_token(SCOPE_RELAY);
    let refresh = generate_scoped_token(SCOPE_RELAY_REFRESH);
    assert!(is_login_device_token(&login));
    assert!(relay.starts_with(RELAY_TOKEN_PREFIX));
    assert!(refresh.starts_with(RELAY_REFRESH_PREFIX));
    assert_ne!(hash_secret(&login), login);
    let metadata = DeviceMetadata::new(
        Some("  Laptop\n"),
        Some("linux"),
        Some("Mozilla/5.0"),
        Some("203.0.113.9"),
    );
    assert_eq!(metadata.device_name, "Laptop");
    assert_eq!(metadata.platform, "linux");
}
