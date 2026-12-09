//! General Bots Drive archive/file metadata adapter.
use super::{FileDescriptor, FileMetadata};
use super::common::sha256;

pub fn descriptor(source_org: &str, source_branch: &str, item_id: &str) -> FileDescriptor {
    FileDescriptor { provider: "general_bots".into(), drive_id: format!("{source_org}:{source_branch}"), item_id: item_id.into() }
}

pub fn metadata(name: String, relative_path: String, mime_type: Option<String>, bytes: &[u8]) -> FileMetadata {
    FileMetadata {
        name, relative_path, mime_type, size_bytes: bytes.len() as u64, owner: None,
        created_at: None, modified_at: None, source_version: None,
        checksum_sha256: Some(sha256(bytes)), original_mime_type: None,
        custom_properties: Default::default(),
    }
}
