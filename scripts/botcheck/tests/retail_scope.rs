//! Offline scope guards for the Retail picker and both inventory readers.

const READS: &str = include_str!("../../../botserver/crates/botretail/src/mutations.rs");
const PICKER: &str = include_str!("../../../botserver/crates/botretail/src/edits.rs");

#[test]
fn a_verified_workspace_is_required_even_for_the_global_store() {
    assert!(READS.contains("let claim = verified_workspace(scope)?"));
    assert!(PICKER.contains("branch_from_request(&headers, &mut conn)"));
    assert!(PICKER.contains("crate::mutations::verified_workspace(scope)?"));
    assert!(!READS.contains("claim == Uuid::nil() ||"));
    assert!(PICKER.contains("sql_types::Jsonb)] pricing_rules"));
}

#[test]
fn stock_and_sales_check_store_ownership_before_reading_their_sources() {
    assert!(PICKER.contains("FROM retail_branches WHERE branch_id = $1"));
    assert!(READS.contains("FROM retail_branches WHERE id = $1 AND branch_id = $2"));
    assert!(READS.contains("None if branch == claim => Ok(String::new())"));
    assert!(READS.contains("StatusCode::FORBIDDEN"));
    for (handler, source) in [
        ("pub async fn list_stock(", "load_pos_products(&mut conn, branch)"),
        ("pub async fn list_top_products(", "FROM pos_orders"),
    ] {
        let body = READS.split(handler).nth(1).unwrap_or_default();
        let before_source = body.split_once(source).map(|(before, _)| before).unwrap_or_default();
        assert!(before_source.contains("branch_from_request(&headers, &mut conn)"));
        assert!(before_source.contains("let (claim, branch) = read_branch(scope, &query)?"));
        assert!(before_source.contains("authorize_store(&mut conn, claim, branch).await?"));
    }
}
