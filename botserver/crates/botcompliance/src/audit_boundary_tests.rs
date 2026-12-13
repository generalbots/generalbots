use super::*;
use std::collections::HashSet;

#[test]
fn every_edition_has_a_named_owner_and_a_claim() {
    for boundary in all() {
        assert!(!boundary.edition.is_empty());
        assert!(!boundary.audit_owner.is_empty(), "{}", boundary.edition);
        assert!(!boundary.reviewer.is_empty(), "{}", boundary.edition);
        assert!(!boundary.claim.is_empty(), "{}", boundary.edition);
        assert!(boundary.retention_days > 0, "{}", boundary.edition);
    }
}

#[test]
fn in_scope_and_out_of_scope_never_overlap() {
    for boundary in all() {
        let inside: HashSet<_> = boundary.in_scope.iter().copied().collect();
        for outside in boundary.out_of_scope {
            assert!(
                !inside.contains(outside),
                "{} claims and excludes the same event: {outside}",
                boundary.edition
            );
        }
    }
}

#[test]
fn the_cloud_edition_claims_tenant_audit_and_excludes_content() {
    let boundary = for_edition(Edition::Cloud);
    assert!(boundary
        .in_scope
        .iter()
        .any(|entry| entry.contains("tenant-scoped administrative")));
    assert!(boundary
        .out_of_scope
        .iter()
        .any(|entry| entry.contains("content of documents")));
    assert!(boundary.claim.contains("does not store the content"));
}

#[test]
fn the_desktop_edition_does_not_claim_cross_tenant_administration() {
    let boundary = for_edition(Edition::Desktop);
    assert!(boundary
        .out_of_scope
        .iter()
        .any(|entry| entry.contains("cross-tenant")));
    assert!(!boundary
        .in_scope
        .iter()
        .any(|entry| entry.contains("tenant signup")));
}

#[test]
fn the_os_edition_does_not_claim_central_collection() {
    let boundary = for_edition(Edition::Os);
    assert!(boundary
        .out_of_scope
        .iter()
        .any(|entry| entry.contains("central collection")));
    assert!(boundary.claim.contains("does not provide a hosted"));
}

#[test]
fn edition_names_parse_from_the_product_configuration_vocabulary() {
    assert_eq!(Edition::parse(" Cloud "), Some(Edition::Cloud));
    assert_eq!(Edition::parse("desktop-local"), Some(Edition::Desktop));
    assert_eq!(Edition::parse("gbgov"), Some(Edition::Desktop));
    assert_eq!(Edition::parse("OS"), Some(Edition::Os));
    assert_eq!(Edition::parse("unknown"), None);
}

#[test]
fn a_filter_selects_one_boundary_and_an_unknown_filter_is_refused() {
    let one = resolve(Some("desktop")).expect("known edition");
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].edition, "desktop");

    let everything = resolve(None).expect("no filter lists every edition");
    assert_eq!(everything.len(), Edition::ALL.len());

    assert!(resolve(Some("kubernetes")).is_none());
}
