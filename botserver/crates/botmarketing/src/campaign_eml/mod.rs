//! Self-contained campaign email snapshots (#4659).
//!
//! Every campaign email attempt gets a standard RFC 5322/MIME `.eml` archive
//! correlated with the campaign, recipient, run, template revision, provider
//! message id, delivery status and timestamp. External assets referenced by the
//! HTML are recorded in a manifest and, within policy and size limits, embedded
//! as `Content-ID` parts so the archived message remains renderable after the
//! original URLs change or disappear.

pub mod api;
pub mod assets;
mod asset_urls;
pub mod fixture;
pub mod mime;
mod mime_parse;
pub mod outbound;
mod purge;
pub mod recipient_link;
pub mod snapshot;
pub mod store;

#[cfg(test)]
#[path = "tests.rs"]
mod eml_tests;

pub use assets::{
    archive_assets_async, archive_html_with_results, extract_asset_refs, ArchivePolicy,
    AssetArchive, AssetFetcher, AssetManifestEntry, FetchedAsset, InlineAsset, ReqwestFetcher,
};
pub use outbound::{prepare_outbound, PreparedOutbound};
pub use snapshot::{
    archive_blocks_deletion, archive_retention_from_metrics, build_snapshot, CampaignEmailSnapshot,
    SnapshotInput, SnapshotSummary,
};
pub use store::{
    contact_archive_legal_hold, find_snapshot, load_campaign_snapshots, purge_campaign_archive,
    purge_contact_archive, purge_expired_snapshots, record_attempt_snapshot, save_snapshot,
    snapshot_from_responses,
};
