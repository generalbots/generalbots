use super::*;
use uuid::Uuid;

fn scope() -> FixtureScope {
    FixtureScope {
        organization_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002),
        bot_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004),
        branch_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003),
        user_id: Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010),
    }
}

#[test]
fn fixture_ids_are_deterministic_and_branch_scoped() {
    let scope = scope();
    let first = fixture_id(scope.branch_id, "camera-lobby");
    let second = fixture_id(scope.branch_id, "camera-lobby");
    let other_branch = fixture_id(Uuid::from_u128(1), "camera-lobby");
    let other_key = fixture_id(scope.branch_id, "camera-parking");
    assert_eq!(first, second);
    assert_ne!(first, other_branch);
    assert_ne!(first, other_key);
    let expected = Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{}:video:camera-lobby", scope.branch_id).as_bytes(),
    );
    assert_eq!(first, expected);
}

#[test]
fn fixture_rejects_nil_scope() {
    let mut scope = scope();
    assert!(scope.is_scoped());
    scope.branch_id = Uuid::nil();
    assert!(!scope.is_scoped());
}

#[test]
fn fixture_definitions_cover_online_offline_and_acknowledged_states() {
    assert!(CAMERAS.iter().any(|camera| camera.online));
    assert!(CAMERAS.iter().any(|camera| !camera.online));
    assert!(EVENTS.iter().any(|event| event.ack_minutes_ago.is_none()));
    assert!(EVENTS.iter().any(|event| event.ack_minutes_ago.is_some()));
    assert!(SNAPSHOTS.len() == EVENTS.len());
    assert!(!sample_clip_mp4().is_empty());
    let svg = snapshot_svg("Lobby", "Sample snapshot");
    assert!(svg.contains("Lobby"));
    assert!(svg.starts_with("<svg"));
}
