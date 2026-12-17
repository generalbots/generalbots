use super::*;

const BOT_A: &str = "11111111-1111-4111-8111-111111111111";
const BOT_B: &str = "22222222-2222-4222-8222-222222222222";
const BRANCH_A: &str = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const BRANCH_B: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";

fn scope(bot: &str, branch: &str) -> ResearchScope {
    ResearchScope {
        bot_id: uuid::Uuid::parse_str(bot).unwrap(),
        branch_id: uuid::Uuid::parse_str(branch).unwrap(),
    }
}

#[test]
fn verified_matching_branch_is_authorized() {
    let owner = scope(BOT_A, BRANCH_A);
    let caller = uuid::Uuid::parse_str(BRANCH_A).unwrap();
    assert_eq!(authorize_scope(owner, Some(caller)), Some(owner));
}

#[test]
fn mismatched_branch_is_denied() {
    let owner = scope(BOT_A, BRANCH_A);
    let other = uuid::Uuid::parse_str(BRANCH_B).unwrap();
    assert_eq!(authorize_scope(owner, Some(other)), None);
}

#[test]
fn unverified_caller_is_denied() {
    let owner = scope(BOT_A, BRANCH_A);
    assert_eq!(authorize_scope(owner, None), None);
}

#[test]
fn unverified_caller_never_yields_an_unscoped_filter() {
    let filter = bot_scope_clause(&None);
    assert!(!filter.is_empty(), "an empty filter exposes every tenant");
    assert!(
        filter.contains("1 = 0"),
        "denied filter must match no rows: {filter}"
    );
    assert!(!filter.contains("bot_id"), "no bot id to scope by: {filter}");
}

#[test]
fn verified_scope_filters_by_its_resolved_bot() {
    let owner = scope(BOT_B, BRANCH_B);
    let filter = bot_scope_clause(&Some(owner));
    assert_eq!(filter, format!(" AND bot_id = '{BOT_B}'"));
}

#[test]
fn cross_tenant_bot_cannot_be_used_to_build_a_filter() {
    let owner = scope(BOT_A, BRANCH_A);
    let other_branch = uuid::Uuid::parse_str(BRANCH_B).unwrap();
    let denied = authorize_scope(owner, Some(other_branch));
    assert_eq!(bot_scope_clause(&denied), " AND 1 = 0");
}

#[test]
fn identical_friendly_names_never_share_a_collection_or_filter() {
    let tenant_a = scope(BOT_A, BRANCH_A);
    let tenant_b = scope(BOT_B, BRANCH_B);
    let scope_a = KbTenantScope::new(tenant_a.bot_id, tenant_a.branch_id).unwrap();
    let scope_b = KbTenantScope::new(tenant_b.bot_id, tenant_b.branch_id).unwrap();

    let collection_a = scope_a.collection_name("hr");
    let collection_b = scope_b.collection_name("hr");
    assert_ne!(collection_a, collection_b, "tenant collections must not collide");
    assert!(collection_a.contains(BOT_A) && collection_a.contains(BRANCH_A));
    assert!(collection_b.contains(BOT_B) && collection_b.contains(BRANCH_B));
    assert_ne!(scope_a.filter(), scope_b.filter());
    assert_eq!(scope_a.filter()["must"][0]["match"]["value"], BOT_A);
    assert_eq!(scope_b.filter()["must"][0]["match"]["value"], BOT_B);

    let unverified = authorize_scope(tenant_a, Some(uuid::Uuid::parse_str(BRANCH_B).unwrap()));
    assert!(unverified.is_none());
}
