//! Send-path adapter for campaign email snapshots (#4659).
//!
//! `prepare_outbound` archives external assets before the message is handed to
//! the transport; the rewritten HTML (with `cid:` references) is the exact body
//! that is sent and the exact body preserved in the `.eml`.

use chrono::{DateTime, Utc};

use crate::campaign_eml::assets::{
    archive_assets_async, ArchivePolicy, AssetArchive, AssetFetcher, ReqwestFetcher,
};
use crate::campaign_eml::snapshot::{
    build_snapshot, scrub_sensitive_metadata, CampaignEmailSnapshot, SnapshotInput,
};

#[derive(Debug, Clone)]
pub struct PreparedOutbound {
    input: SnapshotInput,
    archive: AssetArchive,
}

impl PreparedOutbound {
    pub fn html(&self) -> &str {
        &self.archive.html
    }

    pub fn archive(&self) -> &AssetArchive {
        &self.archive
    }

    pub fn finalize(
        &self,
        provider_message_id: Option<String>,
        delivery_status: &str,
        timestamp: DateTime<Utc>,
    ) -> CampaignEmailSnapshot {
        let mut input = self.input.clone();
        input.provider_message_id = provider_message_id;
        input.delivery_status = delivery_status.to_string();
        input.timestamp = timestamp;
        let mut snapshot = build_snapshot(&input, &self.archive);
        scrub_sensitive_metadata(&mut snapshot);
        snapshot
    }
}

pub async fn prepare_outbound<F: AssetFetcher>(
    input: SnapshotInput,
    policy: &ArchivePolicy,
    fetcher: &F,
) -> PreparedOutbound {
    let archive = archive_assets_async(&input.body_html, policy, &input.timestamp, fetcher).await;
    PreparedOutbound { input, archive }
}

/// Live send path: 5 s per-asset timeout and bounded size/asset policy.
pub async fn prepare_campaign_email(input: SnapshotInput) -> PreparedOutbound {
    let fetcher = ReqwestFetcher::new();
    let policy = ArchivePolicy::default();
    prepare_outbound(input, &policy, &fetcher).await
}
