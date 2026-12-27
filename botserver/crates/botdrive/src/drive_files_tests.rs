use super::is_kb_document_type;

#[test]
fn kb_document_types_match_the_entitlement_resource() {
    for value in ["kb", "KB", " gbkb ", "GbKb"] {
        assert!(is_kb_document_type(value), "{value:?}");
    }
    for value in ["pdf", "csv", "gbdrive", "knowledge", ""] {
        assert!(!is_kb_document_type(value), "{value:?}");
    }
}

#[test]
fn both_upsert_paths_route_new_kb_rows_through_entitlement_guard() {
    let source = include_str!("drive_files.rs");
    assert!(source.contains("EntitlementResource::KbDocuments"));
    assert_eq!(
        source.matches("with_kb_document_entitlement(&mut conn, branch_id").count(),
        2
    );
}
