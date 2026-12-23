//! Typed request/response/error surface for additional-bot creation (#4232).

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const STATUS_PENDING: &str = "pending";
pub const STATUS_READY: &str = "ready";
pub const STATUS_FAILED: &str = "failed";

pub const ERR_OWNER_REQUIRED: &str = "owner_required";
pub const ERR_INVALID_NAME: &str = "invalid_bot_name";
pub const ERR_NAME_TAKEN: &str = "bot_name_taken";
pub const ERR_TEMPLATE_UNAVAILABLE: &str = "template_unavailable";
pub const ERR_QUOTA_EXCEEDED: &str = "bot_quota_exceeded";
pub const ERR_INVALID_CONTRACT: &str = "invalid_plan_contract";
pub const ERR_CREATION_CONFLICT: &str = "creation_id_conflict";
pub const ERR_DESTINATION_FORBIDDEN: &str = "destination_forbidden";
pub const ERR_CLEANUP_PENDING: &str = "cleanup_pending";
pub const ERR_NOT_FOUND: &str = "bot_creation_not_found";

#[derive(Debug, Clone, Deserialize)]
pub struct BotCreateRequest {
    pub creation_id: Uuid,
    #[serde(alias = "name")]
    pub bot_name: String,
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub workspace_id: Option<Uuid>,
    /// Explicit retry of a failed creation that reuses the same creation ID.
    #[serde(default)]
    pub retry: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SellerSummary {
    pub id: Option<Uuid>,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrganizationSummary {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchSummary {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSummary {
    pub id: Option<Uuid>,
    pub name: String,
    pub branch_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanSummary {
    pub id: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateOption {
    pub id: String,
    pub label: String,
    pub recommended: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StandardComparison {
    pub plan_id: String,
    pub display_name: String,
    pub bots_limit: Option<u64>,
    pub price_cents: u64,
    pub currency: String,
    pub period: String,
    pub benefit: String,
    pub compare_url: String,
    pub checkout_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotAllowance {
    pub plan_id: String,
    pub limit: Option<u64>,
    pub used: u64,
    pub pending: u64,
    pub remaining: Option<u64>,
    pub at_limit: bool,
}

impl BotAllowance {
    pub fn is_at_limit(&self) -> bool {
        self.at_limit
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreationCapability {
    pub can_create: bool,
    pub role: String,
    pub owner_action: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreationContext {
    pub seller: SellerSummary,
    pub organization: OrganizationSummary,
    pub branch: BranchSummary,
    pub workspace: WorkspaceSummary,
    pub capability: CreationCapability,
    pub plan: PlanSummary,
    pub allowance: BotAllowance,
    pub recommended_template: String,
    pub templates: Vec<TemplateOption>,
    pub comparison: Option<StandardComparison>,
    pub creation_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotCreation {
    pub creation_id: Uuid,
    pub status: String,
    pub bot_id: Uuid,
    pub bot_name: String,
    pub bot_slug: String,
    pub workspace_id: Option<Uuid>,
    pub workspace_name: Option<String>,
    pub template: Option<String>,
    pub error_code: Option<String>,
    pub reserved_slot: bool,
    pub retryable: bool,
    pub open_url: Option<String>,
    pub created_at: DateTime<Utc>,
    pub ready_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateBotResponse {
    pub creation_id: Uuid,
    pub status: String,
    pub bot_id: Uuid,
    pub bot_name: String,
    pub bot_slug: String,
    pub workspace_id: Option<Uuid>,
    pub workspace_name: Option<String>,
    pub template: Option<String>,
    pub open_url: Option<String>,
    pub replayed: bool,
    pub retryable: bool,
}

#[derive(Debug, Clone)]
pub enum BotCreateError {
    Unauthorized,
    OwnerRequired { role: String },
    MissingWorkspace,
    ForbiddenDestination,
    InvalidCreationId,
    InvalidName(String),
    TemplateUnavailable { template: String },
    NameCollision { name: String, suggestions: Vec<String> },
    QuotaExceeded {
        allowance: BotAllowance,
        comparison: Option<StandardComparison>,
    },
    InvalidContract {
        message: String,
    },
    CreationConflict,
    CleanupPending,
    NotFound,
    Internal,
}

impl BotCreateError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::OwnerRequired { .. } => ERR_OWNER_REQUIRED,
            Self::MissingWorkspace => "workspace_required",
            Self::ForbiddenDestination => ERR_DESTINATION_FORBIDDEN,
            Self::InvalidCreationId => "invalid_creation_id",
            Self::InvalidName(_) => ERR_INVALID_NAME,
            Self::TemplateUnavailable { .. } => ERR_TEMPLATE_UNAVAILABLE,
            Self::NameCollision { .. } => ERR_NAME_TAKEN,
            Self::QuotaExceeded { .. } => ERR_QUOTA_EXCEEDED,
            Self::InvalidContract { .. } => ERR_INVALID_CONTRACT,
            Self::CreationConflict => ERR_CREATION_CONFLICT,
            Self::CleanupPending => ERR_CLEANUP_PENDING,
            Self::NotFound => ERR_NOT_FOUND,
            Self::Internal => "bot_creation_failed",
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::OwnerRequired { .. } | Self::ForbiddenDestination => StatusCode::FORBIDDEN,
            Self::MissingWorkspace
            | Self::InvalidCreationId
            | Self::InvalidName(_)
            | Self::TemplateUnavailable { .. } => StatusCode::BAD_REQUEST,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::NameCollision { .. } | Self::CreationConflict | Self::CleanupPending => {
                StatusCode::CONFLICT
            }
            Self::InvalidContract { .. } => StatusCode::CONFLICT,
            Self::QuotaExceeded { .. } => StatusCode::PAYMENT_REQUIRED,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::Unauthorized => "Sign in to create a bot.".to_string(),
            Self::OwnerRequired { role } => format!(
                "Only a workspace owner or administrator can create bots (your role: {role}). Ask an owner to create it or grant you the owner role."
            ),
            Self::MissingWorkspace => "Choose a destination workspace before creating a bot.".to_string(),
            Self::ForbiddenDestination => {
                "That workspace is not available in your current organization.".to_string()
            }
            Self::InvalidCreationId => {
                "A valid creation ID is required to submit this request.".to_string()
            }
            Self::InvalidName(message) => message.clone(),
            Self::TemplateUnavailable { template } => format!(
                "The selected template '{template}' is not available. Choose another template and try again."
            ),
            Self::NameCollision { name, .. } => format!(
                "The bot address '{name}' is already in use. Choose one of the suggested names."
            ),
            Self::QuotaExceeded { allowance, .. } => match allowance.limit {
                Some(limit) => format!(
                    "Your plan allows {limit} bot{}. You already use {} and {} pending. Compare Standard for more bots, or delete a bot before trying again.",
                    if limit == 1 { "" } else { "s" },
                    allowance.used,
                    allowance.pending
                ),
                None => "The bot limit for this workspace has been reached.".to_string(),
            },
            Self::InvalidContract { message } => format!(
                "This organization's billing contract needs review before a bot can be created: {message}"
            ),
            Self::CreationConflict => {
                "This creation request was already used with different details. Start a new request to change the name or template.".to_string()
            }
            Self::CleanupPending => {
                "The previous attempt could not be cleaned up yet. Retry again in a moment so no files are left behind.".to_string()
            }
            Self::NotFound => "That bot creation was not found in this workspace.".to_string(),
            Self::Internal => {
                "The bot could not be created right now. No changes were kept; please try again.".to_string()
            }
        }
    }

    pub fn payload(&self) -> serde_json::Value {
        let mut value = serde_json::json!({
            "error": self.code(),
            "message": self.message(),
        });
        let object = match value.as_object_mut() {
            Some(object) => object,
            None => return value,
        };
        match self {
            Self::OwnerRequired { role } => {
                object.insert("role".to_string(), serde_json::json!(role));
                object.insert(
                    "owner_action".to_string(),
                    serde_json::json!(
                        "Ask a workspace owner or administrator to create the bot or grant you the owner role."
                    ),
                );
            }
            Self::InvalidCreationId => {
                object.insert("field".to_string(), serde_json::json!("creation_id"));
            }
            Self::InvalidName(_) => {
                object.insert("field".to_string(), serde_json::json!("bot_name"));
            }
            Self::TemplateUnavailable { template } => {
                object.insert("field".to_string(), serde_json::json!("template"));
                object.insert("template".to_string(), serde_json::json!(template));
            }
            Self::NameCollision { name, suggestions } => {
                object.insert("field".to_string(), serde_json::json!("bot_name"));
                object.insert("name".to_string(), serde_json::json!(name));
                object.insert("suggestions".to_string(), serde_json::json!(suggestions));
            }
            Self::QuotaExceeded {
                allowance,
                comparison,
            } => {
                object.insert("allowance".to_string(), serde_json::json!(allowance));
                object.insert("comparison".to_string(), serde_json::json!(comparison));
                object.insert("limit".to_string(), serde_json::json!(allowance.limit));
                object.insert("current".to_string(), serde_json::json!(allowance.used));
                object.insert("pending".to_string(), serde_json::json!(allowance.pending));
                object.insert(
                    "action".to_string(),
                    serde_json::json!(
                        "Compare Standard or delete a bot; your draft is preserved."
                    ),
                );
            }
            Self::CleanupPending => {
                object.insert("retryable".to_string(), serde_json::json!(true));
            }
            _ => {}
        }
        value
    }
}

impl IntoResponse for BotCreateError {
    fn into_response(self) -> Response {
        (self.status(), Json(self.payload())).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_expose_typed_status_and_actionable_payload() {
        let quota = BotCreateError::QuotaExceeded {
            allowance: BotAllowance {
                plan_id: "free".to_string(),
                limit: Some(1),
                used: 1,
                pending: 0,
                remaining: Some(0),
                at_limit: true,
            },
            comparison: Some(StandardComparison {
                plan_id: "shared".to_string(),
                display_name: "Standard".to_string(),
                bots_limit: Some(5),
                price_cents: 399,
                currency: "usd".to_string(),
                period: "monthly".to_string(),
                benefit: "5 bots".to_string(),
                compare_url: "/cloud/plans?plan=shared".to_string(),
                checkout_url: "/cloud/checkout?plan=shared".to_string(),
            }),
        };
        assert_eq!(quota.status(), StatusCode::PAYMENT_REQUIRED);
        assert_eq!(quota.code(), ERR_QUOTA_EXCEEDED);
        let payload = quota.payload();
        assert_eq!(payload["limit"], 1);
        assert_eq!(payload["comparison"]["display_name"], "Standard");
        assert!(payload["message"]
            .as_str()
            .unwrap_or_default()
            .contains("Compare Standard"));
    }

    #[test]
    fn collision_offers_corrected_names() {
        let error = BotCreateError::NameCollision {
            name: "zephyr".to_string(),
            suggestions: vec!["zephyr-2".to_string(), "zephyr-3".to_string()],
        };
        assert_eq!(error.status(), StatusCode::CONFLICT);
        let payload = error.payload();
        assert_eq!(payload["suggestions"][0], "zephyr-2");
    }
}
