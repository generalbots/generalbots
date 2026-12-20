//! File source adapters for organization migration (#3127).
//!
//! Provider access tokens are deliberately not part of these adapter values:
//! callers obtain them from the server's connection/Vault layer and pass them
//! only to provider clients. These adapters normalize provider metadata and
//! enforce deterministic, tenant-relative target paths.

mod common;
pub mod gb;
pub mod google;
pub mod onedrive;
pub mod sharepoint;

pub use common::{FileDescriptor, FileMetadata, VersionDescriptor};

#[test]
fn test_provider_keys_and_target_collisions() -> Result<(), &'static str> {
    let sources = [
        gb::descriptor("org", "branch", "id"),
        google::descriptor("drive", "id"),
        onedrive::descriptor("drive", "id"),
        sharepoint::descriptor("site", "drive", "id"),
    ];
    let keys = sources.map(|source| source.source_key());
    assert_eq!(
        keys.iter().collect::<std::collections::BTreeSet<_>>().len(),
        4
    );
    let mut paths = common::PathMapper::new("src", "dst")?;
    assert_eq!(paths.map("src/a.txt", &keys[0])?, "dst/a.txt");
    let next = paths.map("src/a.txt", &keys[1])?;
    assert_ne!(next, "dst/a.txt");
    assert_eq!(paths.collisions()[0].mapped, next);
    assert!(paths.map("other/a.txt", &keys[2]).is_err());
    let file = gb::metadata("a.txt".into(), next, None, b"abc");
    assert_eq!(file.size_bytes, 3);
    assert_eq!(file.checksum_sha256, Some(common::sha256(b"abc")));
    Ok(())
}

#[test]
fn test_current_versions_and_source_metadata() {
    use botdrive::external;
    use serde_json::json;
    let mime = "application/vnd.google-apps.document";
    let google_page = external::gdrive::parse_browse_page(&json!({
        "files": [{"id":"id", "name":"doc", "mimeType":mime, "version":"12"}]
    }));
    let doc = &google_page.items[0];
    let meta = google::metadata(doc, "drive", "doc".into());
    assert_eq!(meta.original_mime_type.as_deref(), Some(mime));
    assert_eq!(google::current_version(doc).version_id, "12");
    assert!(google::export_mime(mime, None).is_some());
    assert!(google::parse_timestamp("2026-01-02T03:04:05Z").is_some());

    let ms_page = external::onedrive::parse_page(
        &json!({
            "value": [{"id":"id", "name":"doc", "size":12, "file":{}}]
        }),
        false,
    );
    let ms_doc = &ms_page.items[0];
    let ms_meta = onedrive::metadata(ms_doc, "drive", "doc".into());
    assert_eq!(ms_meta.size_bytes, 12);
    assert_eq!(onedrive::current_version(ms_doc).version_id, "id");

    let item = external::sharepoint::LibraryItem {
        id: "id".into(),
        name: "doc".into(),
        size_bytes: 12,
        is_folder: false,
        mime_type: None,
        modified_at: None,
        web_url: None,
        e_tag: Some("v2".into()),
    };
    let sp_meta = sharepoint::metadata(&item, "site", "library", "doc".into());
    assert_eq!(sp_meta.source_version.as_deref(), Some("v2"));
    assert_eq!(sharepoint::current_version(&item).version_id, "v2");
}
