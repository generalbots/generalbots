use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// #3484 — the editor sends the editable source (`source_svg`), the guided
/// layout (`design`) and the rendered JPEG; the server derives the delivered
/// output from them. `content_html` stays for older clients.
#[derive(Debug, Deserialize)]
pub struct CreateSignatureRequest {
    pub name: String,
    #[serde(default)]
    pub content_html: String,
    #[serde(default)]
    pub content_plain: Option<String>,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub source_svg: Option<String>,
    #[serde(default)]
    pub design: Option<Value>,
    #[serde(default)]
    pub account_scope: Option<Value>,
    #[serde(default)]
    pub image_jpeg_base64: Option<String>,
    #[serde(default)]
    pub image_background: Option<String>,
    #[serde(default)]
    pub image_alt: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateSignatureRequest {
    pub name: Option<String>,
    pub content_html: Option<String>,
    pub content_plain: Option<String>,
    pub is_default: Option<bool>,
    pub is_active: Option<bool>,
    #[serde(default)]
    pub source_svg: Option<String>,
    #[serde(default)]
    pub design: Option<Value>,
    #[serde(default)]
    pub account_scope: Option<Value>,
    #[serde(default)]
    pub image_jpeg_base64: Option<String>,
    #[serde(default)]
    pub image_background: Option<String>,
    #[serde(default)]
    pub image_alt: Option<String>,
}

/// #3484 — `POST /api/email/signatures/render` validates the editable vector,
/// flattens the uploaded JPEG and answers the bounded inline part. Nothing is
/// stored and no public asset is created.
#[derive(Debug, Deserialize)]
pub struct RenderSignatureRequest {
    #[serde(default)]
    pub source_svg: Option<String>,
    #[serde(default)]
    pub design: Option<Value>,
    pub image_jpeg_base64: String,
    #[serde(default)]
    pub image_background: Option<String>,
    #[serde(default)]
    pub image_alt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveDraftRequest {
    pub account_id: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub cc: Option<String>,
    #[serde(default)]
    pub bcc: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    /// The composer posts `body_html`; older callers post `body`.
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub body_html: Option<String>,
    #[serde(default)]
    pub body_text: Option<String>,
    /// Present when the composer already saved this draft once; the same row is
    /// updated instead of creating a duplicate.
    #[serde(default)]
    pub draft_id: Option<String>,
    /// Metadata for unsent files, kept so the composer can ask for them again.
    #[serde(default)]
    pub attachments: Option<Value>,
}

impl SaveDraftRequest {
    /// One stored body: the HTML the composer sends, falling back to the plain
    /// text field or the legacy `body` key.
    pub fn body_combined(&self) -> String {
        match (
            self.body_html.as_deref(),
            self.body_text.as_deref(),
            self.body.as_deref(),
        ) {
            (Some(html), Some(text), _) if !text.trim().is_empty() => {
                format!("<!--html-->{html}\n{text}")
            }
            (Some(html), _, _) if !html.trim().is_empty() => html.to_string(),
            (_, Some(text), _) => text.to_string(),
            (_, _, Some(body)) => body.to_string(),
            _ => String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SentEmailTracking {
    pub id: String,
    pub tracking_id: String,
    pub bot_id: String,
    pub account_id: String,
    pub from_email: String,
    pub to_email: String,
    pub cc: Option<String>,
    pub bcc: Option<String>,
    pub subject: String,
    pub sent_at: DateTime<Utc>,
    pub read_at: Option<DateTime<Utc>>,
    pub read_count: i32,
    pub first_read_ip: Option<String>,
    pub last_read_ip: Option<String>,
    pub user_agent: Option<String>,
    pub is_read: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackingStatusResponse {
    pub tracking_id: String,
    /// Mailbox that owns the tracked message. It is the caller's own
    /// `user_email_accounts.id`, carried so a row's isolation can be audited
    /// from the payload. It is an identifier, never a credential.
    pub account_id: String,
    pub to_email: String,
    pub subject: String,
    pub sent_at: String,
    pub is_read: bool,
    pub read_at: Option<String>,
    pub read_count: i32,
    /// Loads with positive human evidence; the estimate the sender sees.
    #[serde(default)]
    pub eligible_read_count: i32,
    #[serde(default)]
    pub estimated_opens: Option<i64>,
    #[serde(default)]
    pub unknown_loads: i64,
    #[serde(default)]
    pub confidence: String,
    #[serde(default)]
    pub uncertain: bool,
    #[serde(default)]
    pub last_activity_at: Option<String>,
    #[serde(default)]
    pub expires_at: Option<String>,
    #[serde(default)]
    pub revoked_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct TrackingPixelQuery {
    pub t: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListTrackingQuery {
    pub account_id: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub filter: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TrackingStatsResponse {
    pub total_sent: i64,
    pub total_read: i64,
    pub read_rate: f64,
    pub avg_time_to_read_hours: Option<f64>,
    /// Sum of eligible loads; still an estimate, never a guaranteed read.
    #[serde(default)]
    pub estimated_opens: i64,
    #[serde(default)]
    pub uncertain: bool,
}

/// `GET /api/email/tracking/preview` — an administrator's configuration check.
#[derive(Debug, Serialize)]
pub struct TrackingPreviewResponse {
    pub enabled: bool,
    pub origin: Option<String>,
    pub mode: String,
    /// Shape of the URL with a placeholder token, never a real one.
    pub sample_url: Option<String>,
    pub blockers: Vec<String>,
}

pub use crate::account_types::{EmailAccountRequest, EmailAccountResponse};

#[derive(Debug, Serialize)]
pub struct EmailResponse {
    pub id: String,
    pub from_name: String,
    pub from_email: String,
    pub to: String,
    pub subject: String,
    pub preview: String,
    pub body: String,
    pub date: String,
    pub time: String,
    pub read: bool,
    pub folder: String,
    pub has_attachments: bool,
    /// `In-Reply-To` of the live message, so a client can group the thread
    /// without a second request (#3206).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_reply_to: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EmailRequest {
    pub to: String,
    pub subject: String,
    pub body: String,
    pub cc: Option<String>,
    pub bcc: Option<String>,
    pub attachments: Option<Vec<String>>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SendEmailRequest {
    pub account_id: String,
    pub to: String,
    pub cc: Option<String>,
    pub bcc: Option<String>,
    pub subject: String,
    pub body: String,
    pub is_html: bool,
    /// Reply threading (#3075): the Message-ID being answered and the chain it
    /// belongs to. Without them a reply starts a new thread in the recipient's
    /// client instead of joining the conversation.
    #[serde(default)]
    pub in_reply_to: Option<String>,
    #[serde(default)]
    pub references: Option<String>,
    #[serde(default)]
    pub attachments: Vec<EmailAttachment>,
    /// #3468 — the sender's explicit per-message choice. Default off; the
    /// server still requires the deployment flag, an HTTPS origin and the
    /// disclosure acknowledgement.
    #[serde(default)]
    pub track_opens: bool,
    #[serde(default)]
    pub tracking_disclosure: bool,
    /// #3469 — ask for one "possible open" notification when tracking is on.
    #[serde(default)]
    pub notify_opens: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailAttachment {
    pub filename: String,
    #[serde(default)]
    pub mime: Option<String>,
    /// Standard base64 of the file bytes.
    pub content_base64: String,
    /// #3483 — an image the body references with `cid:` travels inline; a
    /// missing value keeps the ordinary attachment disposition.
    #[serde(default)]
    pub content_id: Option<String>,
    #[serde(default)]
    pub disposition: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SaveDraftResponse {
    pub success: bool,
    pub draft_id: Option<String>,
    pub message: String,
}

#[derive(Debug, Deserialize)]
pub struct ListEmailsRequest {
    pub account_id: String,
    pub folder: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct MarkEmailRequest {
    pub account_id: String,
    pub email_id: String,
    pub read: bool,
}

#[derive(Debug, Deserialize)]
pub struct DeleteEmailRequest {
    pub account_id: String,
    pub email_id: String,
}

#[derive(Debug, Serialize)]
pub struct FolderInfo {
    pub name: String,
    pub path: String,
    pub unread_count: i32,
    pub total_count: i32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ApiResponse<T> {
    pub success: bool,
    pub data: Option<T>,
    pub message: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EmailSignature {
    pub id: String,
    pub name: String,
    pub content_html: String,
    pub content_text: String,
    pub is_default: bool,
}

#[derive(Debug, Deserialize)]
pub struct FlagRequest {
    pub email_ids: Vec<Uuid>,
    pub follow_up: String,
}

#[derive(Debug, Serialize)]
pub struct FlagResponse {
    pub flagged_count: usize,
}

#[derive(Debug, Deserialize)]
pub struct SnoozeRequest {
    pub email_ids: Vec<Uuid>,
    pub preset: String,
}

#[derive(Debug, Serialize)]
pub struct SnoozeResponse {
    pub snoozed_count: usize,
    pub snooze_until: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct NudgeCheckRequest {
    pub user_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct Nudge {
    pub email_id: Uuid,
    pub from: String,
    pub subject: String,
    pub days_ago: i64,
}

#[derive(Debug, Serialize)]
pub struct NudgesResponse {
    pub nudges: Vec<Nudge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeatureFlags {
    pub xrm_enabled: bool,
    pub campaigns_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailXrmLink {
    pub email_id: Uuid,
    pub contact_id: Option<Uuid>,
    pub opportunity_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeadExtractionRequest {
    pub from: String,
    pub subject: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeadExtractionResponse {
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: String,
    pub company: Option<String>,
    pub phone: Option<String>,
    pub value: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartReplyRequest {
    pub email_id: Uuid,
    pub context: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartReplyResponse {
    pub suggestions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailCategoryResponse {
    pub category: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailConfig {
    pub username: String,
    pub password: String,
    pub server: String,
    pub port: u16,
    pub from: String,
    pub smtp_server: String,
    pub smtp_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthenticatedUser {
    pub user_id: Uuid,
    pub email: Option<String>,
    pub display_name: Option<String>,
    pub roles: Vec<String>,
    pub groups: Vec<String>,
    pub organization_id: Option<Uuid>,
    pub is_admin: bool,
    pub is_super_admin: bool,
}

#[derive(Debug, Deserialize)]
pub struct MeetingResolveRequest {
    pub subject: String,
    pub proposed_start: String,
    pub proposed_end: String,
    pub organizer: String,
    pub attendees: Vec<String>,
    pub calendar_id: Option<String>,
    pub body: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MeetingResolveResponse {
    pub has_conflicts: bool,
    pub conflicts: Vec<String>,
    pub suggested_alternatives: Vec<String>,
    pub reply_draft: String,
}

#[derive(Debug, Deserialize)]
pub struct RefineDraftRequest {
    pub draft: String,
    /// Optional free-form instruction; when absent the tone is used.
    #[serde(default)]
    pub instruction: Option<String>,
    /// `neutral`, `warm`, `concise`, `formal` or `firm` (#3485).
    #[serde(default)]
    pub tone: Option<String>,
    /// `selection` or `newest`; recorded in the response so the caller can show
    /// which part of the draft the comparison covers.
    #[serde(default)]
    pub scope: Option<String>,
    /// The sender acknowledged that the draft carries sensitive material.
    #[serde(default)]
    pub confirm_sensitive: bool,
}

#[derive(Debug, Serialize)]
pub struct RefineDraftResponse {
    /// Backwards-compatible field: the rewritten draft.
    pub draft: String,
    pub before: String,
    pub after: String,
    pub tone: String,
    pub scope: String,
    pub diff: Vec<crate::tone_edit::DiffOp>,
    pub protected: Vec<crate::tone_edit::ProtectedCount>,
    pub sensitive: bool,
    pub used_ai: bool,
    pub ai_available: bool,
    pub unchanged: bool,
    /// Version of the draft the comparison was made against; the review card
    /// refuses to apply it when the composer moved on.
    pub draft_version: String,
}

pub struct EmailTrackingParams<'a> {
    pub tracking_id: Uuid,
    pub account_id: Uuid,
    pub bot_id: Uuid,
    pub from_email: &'a str,
    pub to_email: &'a str,
    pub cc: Option<&'a str>,
    pub subject: &'a str,
    pub notify_opens: bool,
    pub public_origin: Option<&'a str>,
}

#[derive(Debug, Deserialize)]
pub struct UnifiedListQuery {
    pub folder: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct SearchAllQuery {
    pub q: String,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub attachments_only: Option<bool>,
    pub unread_only: Option<bool>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ThreadQuery {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct UnifiedEmailItem {
    pub id: String,
    pub account_id: String,
    pub account_email: String,
    pub from_address: String,
    pub subject: String,
    pub preview: String,
    pub date: String,
    pub is_read: bool,
    pub is_flagged: bool,
    pub has_attachments: bool,
    pub folder: String,
    pub account_color: String,
}

#[derive(Debug, Serialize)]
pub struct SearchResultItem {
    pub id: String,
    pub account_id: String,
    pub from_address: String,
    pub subject: String,
    pub preview: String,
    pub date: String,
    pub is_read: bool,
    pub has_attachments: bool,
    pub match_context: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ThreadItem {
    pub normalized_subject: String,
    pub subject: String,
    pub message_count: i64,
    pub latest_date: String,
    pub from_addresses: String,
    pub has_unread: bool,
    pub has_attachments: bool,
}
