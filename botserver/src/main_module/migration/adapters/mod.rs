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

pub use common::{FileDescriptor, FileMetadata, PathCollision, PathMapper, VersionDescriptor};
