use super::*;

fn scope(org: Uuid, branch: Uuid, bot: Uuid, user: Uuid) -> ConnectionScope {
    ConnectionScope {
        user_id: user,
        org_id: org,
        branch_id: branch,
        bot_id: bot,
    }
}

#[test]
fn fixture_ids_are_deterministic_and_scope_bound() {
    let org = Uuid::from_u128(1);
    let branch = Uuid::from_u128(2);
    let bot = Uuid::from_u128(3);
    let user = Uuid::from_u128(4);
    let first = scope(org, branch, bot, user);
    let same = scope(org, branch, bot, user);
    let other_branch = scope(org, Uuid::from_u128(22), bot, user);
    let other_user = scope(org, branch, bot, Uuid::from_u128(44));
    assert_eq!(fixture_id(&first, "connection-weather"), fixture_id(&same, "connection-weather"));
    assert_ne!(fixture_id(&first, "connection-weather"), fixture_id(&other_branch, "connection-weather"));
    assert_ne!(fixture_id(&first, "connection-weather"), fixture_id(&other_user, "connection-weather"));
    assert_eq!(shared_id(&first, "etl-job"), shared_id(&same, "etl-job"));
    assert_ne!(shared_id(&first, "etl-job"), shared_id(&other_branch, "etl-job"));
    assert_ne!(fixture_id(&first, "connection-weather"), fixture_id(&first, "api-key-sample"));
}

#[test]
fn fixture_total_counts_rows_across_surfaces() {
    let counts = FixtureCounts {
        connections: 2,
        connectors: 2,
        etl_jobs: 1,
        api_keys: 1,
        webhooks: 1,
        deliveries: 2,
    };
    assert_eq!(counts.total(), 9);
}
