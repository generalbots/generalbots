//! The shared transfer contract (#3143).
//!
//! Both provider surfaces must answer the same questions with the same types:
//! a Google Drive export request and a OneDrive export request carry the same
//! `ConflictPolicy`, produce the same `ExportDecision` and validate their
//! destination keys with the same function. These tests pin that identity so a
//! later change cannot fork the contract per provider.

use super::*;
use crate::external::gdrive::transfer as gdrive_transfer;
use crate::external::onedrive;
use crate::external::types::Provider;

#[test]
fn both_providers_share_one_conflict_policy_type() {
    // Compile-time identity: these calls only accept the shared type, so a
    // provider that grew its own enum would fail to build.
    fn shared(_: ConflictPolicy) {}
    shared(gdrive_transfer::ConflictPolicy::Skip);
    shared(onedrive::transfer::ConflictPolicy::KeepBoth);

    for value in ["skip", "overwrite", "keep_both", "keep-both", "KEEP_BOTH"] {
        assert!(ConflictPolicy::parse(value).is_some(), "{value} must parse");
    }
    assert_eq!(ConflictPolicy::parse("replace").map(|p| p.as_str()), None);
    assert_eq!(
        ConflictPolicy::parse(" overwrite ").map(|p| p.as_str()),
        Some("overwrite")
    );
}

#[test]
fn both_providers_decide_an_export_the_same_way() {
    let remote = RemoteVersion {
        remote_id: "remote-1".to_string(),
        name: "report.pdf".to_string(),
        version: Some("rev-7".to_string()),
    };
    // Google Drive and OneDrive funnel into the same function; asserting it
    // once is asserting both surfaces' decision.
    assert_eq!(
        gdrive_transfer::decide_export(
            ConflictPolicy::Overwrite,
            Some(&remote),
            Some("rev-7"),
            "report.pdf"
        ),
        onedrive::transfer::decide_export(
            ConflictPolicy::Overwrite,
            Some(&remote),
            Some("rev-7"),
            "report.pdf"
        )
    );
    assert_eq!(
        keep_both_name("report.pdf"),
        "report (General Bots copy).pdf"
    );
}

#[test]
fn provider_slugs_keep_the_import_ledger_separate() {
    // The ledger is unique on (branch, provider, remote id, bucket); the slugs
    // are what keep a OneDrive item and a Drive item with a colliding id apart.
    assert_eq!(Provider::OneDrive.as_str(), "onedrive");
    assert_eq!(Provider::GoogleDrive.as_str(), "gdrive");
    assert_ne!(Provider::OneDrive.as_str(), Provider::GoogleDrive.as_str());
}

#[test]
fn caps_are_bounded_for_both_surfaces() {
    assert_eq!(MAX_TRANSFER_BYTES, 100 * 1024 * 1024);
    assert_eq!(MAX_IMPORT_ITEMS, 5000);
    assert_eq!(MAX_FOLDER_DEPTH, 20);
    assert!(MAX_FOLDER_DEPTH < MAX_KEY_SEGMENTS as u32);
}
