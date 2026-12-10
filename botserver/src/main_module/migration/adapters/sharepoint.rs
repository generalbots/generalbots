//! SharePoint document-library metadata adapter. List rows are not files and
//! must not be passed through this adapter.
use super::{FileDescriptor, FileMetadata, VersionDescriptor};

pub fn descriptor(site_id: &str, library_id: &str, item_id: &str) -> FileDescriptor {
    FileDescriptor { provider: "sharepoint".into(), drive_id: format!("{site_id}:{library_id}"), item_id: item_id.into() }
}

pub fn metadata(item: &botdrive::external::sharepoint::LibraryItem, site_id: &str, library_id: &str, path: String) -> FileMetadata {
    FileMetadata {
        name: item.name.clone(), relative_path: path, mime_type: item.mime_type.clone(),
        size_bytes: item.size_bytes.max(0) as u64, owner: None, created_at: None,
        modified_at: item.modified_at.clone(), source_version: item.e_tag.clone(), checksum_sha256: None,
        original_mime_type: None,
        custom_properties: [("site_id".into(), site_id.into()), ("library_id".into(), library_id.into()), ("web_url".into(), item.web_url.clone().unwrap_or_default())].into_iter().collect(),
    }
}

pub fn current_version(item: &botdrive::external::sharepoint::LibraryItem) -> VersionDescriptor {
    VersionDescriptor { version_id: item.e_tag.clone().unwrap_or_else(|| item.id.clone()), modified_at: item.modified_at.clone(), size_bytes: u64::try_from(item.size_bytes).ok(), is_current: true }
}
