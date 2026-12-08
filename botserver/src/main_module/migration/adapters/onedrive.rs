//! OneDrive and Microsoft Graph file metadata adapter.
use super::{FileDescriptor, FileMetadata, VersionDescriptor};

pub fn descriptor(drive_id: &str, item_id: &str) -> FileDescriptor {
    FileDescriptor { provider: "onedrive".into(), drive_id: drive_id.into(), item_id: item_id.into() }
}

pub fn metadata(item: &botdrive::external::onedrive::BrowseItem, drive_id: &str, path: String) -> FileMetadata {
    FileMetadata {
        name: item.name.clone(), relative_path: path, mime_type: item.mime_type.clone(),
        size_bytes: item.size_bytes.max(0) as u64, owner: None, created_at: item.created_at.clone(),
        modified_at: item.modified_at.clone(), source_version: item.version().map(str::to_string),
        checksum_sha256: None, original_mime_type: None,
        custom_properties: [("drive_id".into(), drive_id.into()), ("web_url".into(), item.web_url.clone().unwrap_or_default())].into_iter().collect(),
    }
}

pub fn current_version(item: &botdrive::external::onedrive::BrowseItem) -> VersionDescriptor {
    VersionDescriptor { version_id: item.version().unwrap_or(&item.id).to_string(), modified_at: item.modified_at.clone(), size_bytes: u64::try_from(item.size_bytes).ok(), is_current: true }
}
