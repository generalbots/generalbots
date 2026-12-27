pub mod bot_scripts;

// #3576 — one bounded, fail-closed gate for Docs/Slides/Sheets/Drive imports.
pub mod document_import;
pub mod document_processing;
pub mod drive_files;
pub mod drive_handlers;
pub mod drive_monitor;
pub mod drive_repository_impl;
pub mod drive_types;
pub mod external;
pub mod fixture;
// #4545 — mirrored {branch}.gbarchive bucket archive/restore operations.
pub mod gbarchive;
// #3102 — layout parsing for KB ingestion and Drive search.
pub mod layout_ingest;
pub mod layout_structure;
#[cfg(test)]
mod layout_structure_tests;
pub mod local_fs;
pub mod noop;
#[cfg(feature = "sheet")]
mod re_cache;
pub mod s3_operations;
pub mod s3_repository;
pub mod s3_shims;
pub mod storage_backends;
pub mod storage_ledger;
pub mod stream_processor;
pub mod streaming;
pub mod tenant_access;
pub mod user_scope;
pub mod vectordb;

pub use bot_scripts::{BotScript, BotScriptsRepository, SourceKind};
pub use drive_files::DriveFileRepository;
pub use noop::NoopDrive;
pub use s3_repository::{
    create_s3_operator_from_config, create_shared_repository, S3Repository, SharedS3Repository,
};
pub use s3_shims::{
    ObjectMetadata, S3Bucket, S3CollectedBody, S3ListBucketsResponse, S3ListObjectsResponse,
    S3Object, S3ObjectInfo, S3Response, S3ResponseBody,
};
pub use storage_backends::{EgressMeter, EgressSnapshot, StorageBackend, StorageSelection};
