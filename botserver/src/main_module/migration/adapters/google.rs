//! Google Drive file metadata and native-document export decisions.
use super::{FileDescriptor, FileMetadata, VersionDescriptor};
use chrono::{DateTime, Utc};

pub fn descriptor(drive_id: &str, item_id: &str) -> FileDescriptor {
    FileDescriptor { provider: "google_drive".into(), drive_id: drive_id.into(), item_id: item_id.into() }
}

pub fn metadata(item: &botdrive::external::gdrive::BrowseItem, drive_id: &str, path: String) -> FileMetadata {
    FileMetadata {
        name: item.name.clone(), relative_path: path,
        mime_type: item.mime_type.clone(), size_bytes: item.size_bytes.max(0) as u64,
        owner: item.owners.first().and_then(|owner| owner.email_address.clone()),
        created_at: None, modified_at: item.modified_at.clone(), source_version: item.version.clone(),
        checksum_sha256: None,
        original_mime_type: item.google_native.then(|| item.mime_type.clone()).flatten(),
        custom_properties: [("drive_id".into(), drive_id.into()), ("web_view_link".into(), item.web_view_link.clone().unwrap_or_default())].into_iter().collect(),
    }
}

/// Google-native documents have no downloadable binary; select an actual
/// export supported by the Drive adapter and retain the source MIME type.
pub fn export_mime(source_mime: &str, preferred: Option<&str>) -> Option<&'static str> {
    let formats = botdrive::external::gdrive::export_formats(source_mime);
    preferred
        .and_then(|choice| formats.iter().find(|format| format.mime_type() == choice).map(|format| format.mime_type()))
        .or_else(|| formats.first().map(|format| format.mime_type()))
}

pub fn current_version(item: &botdrive::external::gdrive::BrowseItem) -> VersionDescriptor {
    VersionDescriptor { version_id: item.version.clone().unwrap_or_else(|| item.id.clone()), modified_at: item.modified_at.clone(), size_bytes: u64::try_from(item.size_bytes).ok(), is_current: true }
}

pub fn parse_timestamp(value: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value).ok().map(|date| date.with_timezone(&Utc))
}
