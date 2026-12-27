//! Snapshot types, correlation metadata, retention and MIME assembly (#4659).

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::campaign_eml::assets::AssetArchive;
use crate::campaign_eml::mime::{build_mime, sanitize_header_value, MimeMessageInput};

pub const SNAPSHOT_SCHEMA: &str = "campaign-eml-v1";
pub const DEFAULT_FROM: &str = "General Bots <no-reply@generalbots.org>";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArchiveRetention {
    #[serde(default)]
    pub retention_days: Option<i64>,
    #[serde(default)]
    pub legal_hold: bool,
    #[serde(default)]
    pub expires_at: Option<String>,
}

impl ArchiveRetention {
    pub fn none() -> Self {
        Self {
            retention_days: None,
            legal_hold: false,
            expires_at: None,
        }
    }

    pub fn is_expired(&self, now: DateTime<Utc>) -> bool {
        if self.legal_hold {
            return false;
        }
        self.expires_at
            .as_deref()
            .and_then(|raw| DateTime::parse_from_rfc3339(raw).ok())
            .map(|expires| expires.with_timezone(&Utc) <= now)
            .unwrap_or(false)
    }

    pub fn allows_deletion(&self) -> bool {
        !self.legal_hold
    }
}

fn metrics_flag(metrics: Option<&Value>, keys: &[&str]) -> Option<bool> {
    let map = metrics?.as_object()?;
    for key in keys {
        if let Some(value) = map.get(*key).and_then(Value::as_bool) {
            return Some(value);
        }
    }
    None
}

fn nested_object<'a>(metrics: Option<&'a Value>, keys: &[&str]) -> Option<&'a Value> {
    let map = metrics?.as_object()?;
    keys.iter().find_map(|key| map.get(*key))
}

fn retention_days_value(metrics: Option<&Value>) -> Option<i64> {
    let map = metrics?.as_object()?;
    for key in ["retention_days", "archive_retention_days", "eml_retention_days"] {
        if let Some(days) = map.get(key).and_then(Value::as_i64) {
            if days > 0 {
                return Some(days);
            }
        }
    }
    for nested in ["archive", "eml_archive", "retention"] {
        if let Some(days) = map
            .get(nested)
            .and_then(|value| value.get("retention_days"))
            .and_then(Value::as_i64)
        {
            if days > 0 {
                return Some(days);
            }
        }
    }
    None
}

pub fn archive_retention_from_metrics(
    metrics: Option<&Value>,
    captured_at: DateTime<Utc>,
) -> ArchiveRetention {
    let direct_hold = metrics_flag(metrics, &["legal_hold"]);
    let nested_hold = nested_object(metrics, &["archive", "eml_archive", "retention"])
        .and_then(|value| value.get("legal_hold"))
        .and_then(Value::as_bool);
    let legal_hold = direct_hold.or(nested_hold).unwrap_or(false);
    let retention_days = retention_days_value(metrics);
    let expires_at = retention_days.and_then(|days| {
        captured_at
            .checked_add_signed(Duration::days(days))
            .map(|expires| expires.to_rfc3339())
    });
    ArchiveRetention {
        retention_days,
        legal_hold,
        expires_at,
    }
}

/// True when campaign deletion must be refused because archived emails are
/// under legal hold. Retention expiry itself permits deletion of the archive.
pub fn archive_blocks_deletion(metrics: Option<&Value>) -> bool {
    let direct = metrics_flag(metrics, &["legal_hold", "archive_legal_hold"]);
    let nested = nested_object(metrics, &["archive", "eml_archive", "retention"])
        .and_then(|value| value.get("legal_hold"))
        .and_then(Value::as_bool);
    direct.or(nested).unwrap_or(false)
}

#[derive(Debug, Clone)]
pub struct SnapshotInput {
    pub org_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub bot_id: Option<Uuid>,
    pub campaign_id: Option<Uuid>,
    pub run_id: String,
    pub recipient_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub recipient_email: String,
    pub template_id: Option<Uuid>,
    pub template_revision: Option<u64>,
    pub provider_message_id: Option<String>,
    pub delivery_status: String,
    pub timestamp: DateTime<Utc>,
    pub subject: String,
    pub body_html: String,
    pub body_text: Option<String>,
    pub custom_headers: String,
    pub retention: ArchiveRetention,
}

impl SnapshotInput {
    pub fn minimal(
        campaign_id: Option<Uuid>,
        recipient_email: &str,
        subject: &str,
        body_html: &str,
        timestamp: DateTime<Utc>,
    ) -> Self {
        Self {
            org_id: None,
            branch_id: None,
            bot_id: None,
            campaign_id,
            run_id: Uuid::nil().to_string(),
            recipient_id: None,
            contact_id: None,
            recipient_email: recipient_email.to_string(),
            template_id: None,
            template_revision: None,
            provider_message_id: None,
            delivery_status: "pending".to_string(),
            timestamp,
            subject: subject.to_string(),
            body_html: body_html.to_string(),
            body_text: None,
            custom_headers: String::new(),
            retention: ArchiveRetention::none(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CampaignEmailSnapshot {
    pub schema: String,
    #[serde(default)]
    pub org_id: Option<Uuid>,
    #[serde(default)]
    pub branch_id: Option<Uuid>,
    #[serde(default)]
    pub bot_id: Option<Uuid>,
    #[serde(default)]
    pub campaign_id: Option<Uuid>,
    pub run_id: String,
    #[serde(default)]
    pub recipient_id: Option<Uuid>,
    #[serde(default)]
    pub contact_id: Option<Uuid>,
    #[serde(default)]
    pub recipient_email: String,
    #[serde(default)]
    pub template_id: Option<Uuid>,
    #[serde(default)]
    pub template_revision: Option<u64>,
    #[serde(default)]
    pub provider_message_id: Option<String>,
    pub delivery_status: String,
    pub timestamp: String,
    pub subject: String,
    pub message_id_header: String,
    pub eml_sha256: String,
    pub eml_size_bytes: usize,
    pub eml: String,
    #[serde(default)]
    pub asset_manifest: Vec<crate::campaign_eml::assets::AssetManifestEntry>,
    #[serde(default)]
    pub retention: ArchiveRetention,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SnapshotSummary {
    pub schema: String,
    pub org_id: Option<Uuid>,
    pub branch_id: Option<Uuid>,
    pub bot_id: Option<Uuid>,
    pub campaign_id: Option<Uuid>,
    pub run_id: String,
    pub recipient_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub recipient_email: String,
    pub template_id: Option<Uuid>,
    pub template_revision: Option<u64>,
    pub provider_message_id: Option<String>,
    pub delivery_status: String,
    pub timestamp: String,
    pub subject: String,
    pub message_id_header: String,
    pub eml_sha256: String,
    pub eml_size_bytes: usize,
    pub asset_manifest: Vec<crate::campaign_eml::assets::AssetManifestEntry>,
    pub retention: ArchiveRetention,
}

impl CampaignEmailSnapshot {
    pub fn summary(&self) -> SnapshotSummary {
        SnapshotSummary {
            schema: self.schema.clone(),
            org_id: self.org_id,
            branch_id: self.branch_id,
            bot_id: self.bot_id,
            campaign_id: self.campaign_id,
            run_id: self.run_id.clone(),
            recipient_id: self.recipient_id,
            contact_id: self.contact_id,
            recipient_email: self.recipient_email.clone(),
            template_id: self.template_id,
            template_revision: self.template_revision,
            provider_message_id: self.provider_message_id.clone(),
            delivery_status: self.delivery_status.clone(),
            timestamp: self.timestamp.clone(),
            subject: self.subject.clone(),
            message_id_header: self.message_id_header.clone(),
            eml_sha256: self.eml_sha256.clone(),
            eml_size_bytes: self.eml_size_bytes,
            asset_manifest: self.asset_manifest.clone(),
            retention: self.retention.clone(),
        }
    }
}

fn message_id_token(value: &str, fallback: &str) -> String {
    let cleaned: String = value
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        .take(80)
        .collect();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

pub fn message_id_header(campaign_id: Option<Uuid>, run_id: &str) -> String {
    let campaign = campaign_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| "direct".to_string());
    let run = message_id_token(run_id, "run");
    let campaign = message_id_token(&campaign, "campaign");
    format!("<{campaign}.{run}@campaigns.general-bots.local>")
}

/// Builds the final MIME snapshot from the archived HTML and inline parts.
pub fn build_snapshot(input: &SnapshotInput, archive: &AssetArchive) -> CampaignEmailSnapshot {
    let timestamp = input.timestamp;
    let date = timestamp.format("%a, %d %b %Y %H:%M:%S %z").to_string();
    let message_id = message_id_header(input.campaign_id, &input.run_id);
    let text = input.body_text.as_deref().unwrap_or("");
    let to_header = sanitize_header_value(&input.recipient_email);
    let mime = build_mime(&MimeMessageInput {
        from: DEFAULT_FROM,
        to: to_header.as_str(),
        subject: input.subject.as_str(),
        date: &date,
        message_id: &message_id,
        text,
        html: archive.html.as_str(),
        custom_headers: &input.custom_headers,
        inline: &archive.inline,
    });
    let digest = hex::encode(Sha256::digest(mime.as_bytes()));
    CampaignEmailSnapshot {
        schema: SNAPSHOT_SCHEMA.to_string(),
        org_id: input.org_id,
        branch_id: input.branch_id,
        bot_id: input.bot_id,
        campaign_id: input.campaign_id,
        run_id: input.run_id.clone(),
        recipient_id: input.recipient_id,
        contact_id: input.contact_id,
        recipient_email: input.recipient_email.clone(),
        template_id: input.template_id,
        template_revision: input.template_revision,
        provider_message_id: input.provider_message_id.clone(),
        delivery_status: input.delivery_status.clone(),
        timestamp: timestamp.to_rfc3339(),
        subject: input.subject.clone(),
        message_id_header: message_id,
        eml_sha256: digest,
        eml_size_bytes: mime.len(),
        eml: mime,
        asset_manifest: archive.manifest.clone(),
        retention: input.retention.clone(),
    }
}

pub fn scrub_sensitive_metadata(snapshot: &mut CampaignEmailSnapshot) {
    if let Some(message_id) = snapshot.provider_message_id.as_ref() {
        let lower = message_id.to_ascii_lowercase();
        if lower.contains("bearer ") || lower.contains("password") {
            snapshot.provider_message_id = None;
        }
    }
    let cleaned: String = snapshot
        .delivery_status
        .chars()
        .filter(|ch| !ch.is_control())
        .take(40)
        .collect();
    snapshot.delivery_status = cleaned;
}
