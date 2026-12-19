//! Typed state and response types for resumable signup (#4230).
//!
//! Pure rules live in `rules.rs`; persistence and HTTP handlers share these
//! types so retries, verification and provisioning stages use one vocabulary.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const SIGNUP_RESUME_COOKIE: &str = "gb-signup-resume";
pub const SIGNUP_RESUME_PATH: &str = "/api/cloud/auth/signup";
pub const SIGNUP_ATTEMPT_TTL_SECONDS: i64 = 86_400;
pub const RESEND_COOLDOWN_SECONDS: i64 = 60;
pub const RESEND_WINDOW_SECONDS: i64 = 3_600;
pub const RESEND_MAX_PER_WINDOW: i32 = 5;
pub const MAX_STATUS_POLLS: i32 = 120;
pub const STATUS_REFRESH_AFTER_SECONDS: i64 = 5;

pub const STAGE_DIRECTORY: &str = "directory";
pub const STAGE_WORKSPACE: &str = "workspace";
pub const STAGE_BOT_FILES: &str = "bot_files";
pub const STAGE_ROUTE: &str = "route";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignupStatus {
    AwaitingVerification,
    VerifiedSetupPending,
    Provisioning,
    Ready,
    QuoteRequested,
    NeedsTemplateChoice,
    Failed,
    Expired,
    Cancelled,
}

impl SignupStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AwaitingVerification => "awaiting_verification",
            Self::VerifiedSetupPending => "verified_setup_pending",
            Self::Provisioning => "provisioning",
            Self::Ready => "ready",
            Self::QuoteRequested => "quote_requested",
            Self::NeedsTemplateChoice => "needs_template_choice",
            Self::Failed => "failed",
            Self::Expired => "expired",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "awaiting_verification" => Some(Self::AwaitingVerification),
            "verified_setup_pending" => Some(Self::VerifiedSetupPending),
            "provisioning" => Some(Self::Provisioning),
            "ready" => Some(Self::Ready),
            "quote_requested" => Some(Self::QuoteRequested),
            "needs_template_choice" => Some(Self::NeedsTemplateChoice),
            "failed" => Some(Self::Failed),
            "expired" => Some(Self::Expired),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    /// Polling stops on these states; only `Failed`/`NeedsTemplateChoice`
    /// expose a manual retry action.
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Ready
                | Self::QuoteRequested
                | Self::NeedsTemplateChoice
                | Self::Failed
                | Self::Expired
                | Self::Cancelled
        )
    }

    pub const fn setup_pending(self) -> bool {
        matches!(
            self,
            Self::VerifiedSetupPending
                | Self::Provisioning
                | Self::NeedsTemplateChoice
                | Self::Failed
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationState {
    Unverified,
    Verified,
    Unknown,
}

impl VerificationState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unverified => "unverified",
            Self::Verified => "verified",
            Self::Unknown => "unknown",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "unverified" => Some(Self::Unverified),
            "verified" => Some(Self::Verified),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetupStage {
    Account,
    Directory,
    Workspace,
    BotFiles,
    Route,
    Complete,
    Quote,
}

impl SetupStage {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Directory => "directory",
            Self::Workspace => "workspace",
            Self::BotFiles => "bot_files",
            Self::Route => "route",
            Self::Complete => "complete",
            Self::Quote => "quote",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "account" => Some(Self::Account),
            "directory" => Some(Self::Directory),
            "workspace" => Some(Self::Workspace),
            "bot_files" => Some(Self::BotFiles),
            "route" => Some(Self::Route),
            "complete" => Some(Self::Complete),
            "quote" => Some(Self::Quote),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageStatus {
    Pending,
    InProgress,
    Done,
    Failed,
    Skipped,
}

impl StageStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Done => "done",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "pending" => Some(Self::Pending),
            "in_progress" => Some(Self::InProgress),
            "done" => Some(Self::Done),
            "failed" => Some(Self::Failed),
            "skipped" => Some(Self::Skipped),
            _ => None,
        }
    }
}

/// Non-secret selection fields used for idempotency review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignupSelection {
    pub email: String,
    pub display_name: String,
    pub bot_name: String,
    pub bot_slug: String,
    pub bot_host: String,
    pub plan: String,
    pub template: Option<String>,
    pub provider: Option<String>,
    pub offer: Option<String>,
    pub provider_slug: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignupAddressError {
    Empty,
    InvalidLabel,
    ReservedLabel,
    InvalidHost,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PublicSignupStatus {
    pub state: SignupStatus,
    pub verification_state: VerificationState,
    pub verification_required: bool,
    pub setup_stage: SetupStage,
    pub setup_pending: bool,
    pub ready: bool,
    pub terminal: bool,
    pub can_retry: bool,
    pub can_resend: bool,
    pub can_start_over: bool,
    pub resend_after_seconds: Option<i64>,
    pub refresh_after_seconds: Option<i64>,
    pub polling_paused: bool,
    pub first_bot_id: Option<Uuid>,
    pub plan: String,
    pub quote_only: bool,
    pub private_cloud_request: Option<serde_json::Value>,
    pub support_reference: String,
    pub last_safe_error: Option<String>,
    pub next_action: String,
}

#[derive(Debug, Clone)]
pub struct SignupStatusSnapshot {
    pub status: SignupStatus,
    pub verification_state: VerificationState,
    pub setup_stage: SetupStage,
    pub first_bot_id: Option<Uuid>,
    pub plan: String,
    pub request_summary: serde_json::Value,
    pub support_reference: String,
    pub last_safe_error: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub refresh_count: i32,
    pub last_notification_at: Option<DateTime<Utc>>,
    pub resend_window_started_at: Option<DateTime<Utc>>,
    pub resend_count_in_window: i32,
}

pub fn parsed_status(value: &str) -> SignupStatus {
    SignupStatus::parse(value).unwrap_or(SignupStatus::Failed)
}

pub fn parsed_verification(value: &str) -> VerificationState {
    VerificationState::parse(value).unwrap_or(VerificationState::Unknown)
}

pub fn parsed_stage(value: &str) -> SetupStage {
    SetupStage::parse(value).unwrap_or(SetupStage::Account)
}
