//! Range-to-role write gate (#3303): each rule has an allowed and a denied
//! case, and the refusal carries the stable `policy_range_role_denied` code.

use super::*;
use crate::types::enterprise_policy::codes;

fn rule(range: &str, readable: &[&str], hidden: &[&str]) -> RangeAccessRule {
    RangeAccessRule {
        range: range.to_string(),
        readable: readable.iter().map(|role| (*role).to_string()).collect(),
        hidden: hidden.iter().map(|role| (*role).to_string()).collect(),
    }
}

fn with_rules(rules: Vec<RangeAccessRule>) -> EnterprisePolicy {
    EnterprisePolicy {
        range_access: rules,
        ..EnterprisePolicy::default()
    }
}

#[test]
fn a_hidden_role_cannot_write_inside_the_range() {
    let policy = with_rules(vec![rule("B2:D9", &[], &["editor"])]);
    let error = policy
        .range_access_denial("editor", 1, 1, 1, 1)
        .expect("an editor hidden from B2 must not write B2");
    assert_eq!(error.code, codes::RANGE_ROLE_DENIED);
}

#[test]
fn the_same_role_can_still_write_outside_the_range() {
    let policy = with_rules(vec![rule("B2:D9", &[], &["editor"])]);
    assert!(policy.range_access_denial("editor", 20, 1, 20, 1).is_none());
}

#[test]
fn the_owner_is_never_refused_by_a_role_rule() {
    let policy = with_rules(vec![rule("A1:B2", &["viewer"], &["owner"])]);
    assert!(
        policy.range_access_denial("owner", 0, 0, 1, 1).is_none(),
        "the owner administers the policy that governs the range"
    );
}

#[test]
fn an_allowlist_restricts_the_write_to_the_roles_it_names() {
    let policy = with_rules(vec![rule("A1:A9", &["editor"], &[])]);
    assert!(policy.range_access_denial("editor", 3, 0, 3, 0).is_none());
    assert_eq!(
        policy
            .range_access_denial("viewer", 3, 0, 3, 0)
            .expect("viewer is outside the allowlist")
            .code,
        codes::RANGE_ROLE_DENIED
    );
}

#[test]
fn a_bulk_write_is_refused_when_the_block_intersects_the_rule() {
    let policy = with_rules(vec![rule("C3:C5", &[], &["editor"])]);
    // The block D1:E9 overlaps column C only at its left edge, so it is priced
    // by rectangle intersection rather than by one call per cell.
    assert!(policy.range_access_denial("editor", 0, 3, 8, 4).is_none());
    assert!(policy.range_access_denial("editor", 0, 2, 8, 4).is_some());
}

#[test]
fn a_role_the_server_cannot_prove_never_matches_so_the_rule_fails_closed() {
    // An allowlist naming only an unprovable role: every share role is outside
    // it, so only the owner keeps writing. The rule cannot be satisfied by
    // claiming the name, and `finance` is not a role the server can hand out.
    let allow_only_unknown = with_rules(vec![rule("A1:B2", &["finance"], &[])]);
    assert_eq!(
        allow_only_unknown
            .range_access_denial("editor", 0, 0, 0, 0)
            .expect("an editor is outside the allowlist")
            .code,
        codes::RANGE_ROLE_DENIED
    );
    assert!(
        allow_only_unknown
            .range_access_denial("owner", 0, 0, 0, 0)
            .is_none(),
        "the owner administers the policy"
    );

    // A hidden list naming an unprovable role denies nobody: no caller carries
    // that role, so the range stays open to the roles that exist.
    let hidden_unknown = with_rules(vec![rule("A1:B2", &[], &["finance"])]);
    assert!(hidden_unknown
        .range_access_denial("editor", 0, 0, 0, 0)
        .is_none());
}

#[test]
fn normalization_uppercases_lowercases_dedupes_and_keeps_the_newest_rule() {
    let mut policy = with_rules(vec![
        rule("b2:d9", &[" Editor "], &["Editor", "editor"]),
        rule("b2:d9", &["viewer"], &[]),
        rule("", &["editor"], &[]),
        rule("E1", &[], &[]),
    ]);
    policy = policy.normalized();
    assert_eq!(policy.range_access.len(), 1, "empty rules are dropped");
    let kept = &policy.range_access[0];
    assert_eq!(kept.range, "B2:D9");
    assert_eq!(kept.readable, vec!["viewer".to_string()]);
    assert!(kept.hidden.is_empty(), "the newest rule for a range wins");
}

#[test]
fn a_malformed_range_is_refused_before_the_policy_is_stored() {
    let bad = with_rules(vec![rule("not-a-range", &[], &["editor"])]);
    assert_eq!(
        bad.validate().expect_err("invalid A1 range").code,
        codes::RANGE_TARGET_INVALID
    );
    let ok = with_rules(vec![rule("$B$2:$D$9", &[], &["editor"])]);
    assert!(ok.validate().is_ok(), "anchors are accepted");
}
