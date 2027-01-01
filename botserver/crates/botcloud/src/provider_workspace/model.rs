//! Typed model for delegated provider workspace operations (#4239).

use std::collections::BTreeSet;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderRole {
    Admin,
    CatalogEditor,
    Sales,
    Finance,
    Support,
}

impl ProviderRole {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "admin" | "provider_admin" => Some(Self::Admin),
            "catalog_editor" | "catalog" => Some(Self::CatalogEditor),
            "sales" => Some(Self::Sales),
            "finance" => Some(Self::Finance),
            "support" => Some(Self::Support),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::CatalogEditor => "catalog_editor",
            Self::Sales => "sales",
            Self::Finance => "finance",
            Self::Support => "support",
        }
    }

    #[must_use]
    pub fn base_scopes(self) -> BTreeSet<ProviderScope> {
        use ProviderScope::*;
        match self {
            Self::Admin => [
                WorkspaceRead,
                ProductsRead,
                ProductsWrite,
                BillingRead,
                BillingWrite,
                QuotesWrite,
                XrmRead,
                XrmWrite,
                CustomersSearch,
                CustomersDetail,
                AuditRead,
                GrantsManage,
                SupportRetry,
                SyncRetry,
            ]
            .into_iter()
            .collect(),
            Self::CatalogEditor => [
                WorkspaceRead,
                ProductsRead,
                ProductsWrite,
                CustomersSearch,
                CustomersDetail,
                AuditRead,
            ]
            .into_iter()
            .collect(),
            Self::Sales => [
                WorkspaceRead,
                ProductsRead,
                BillingRead,
                QuotesWrite,
                XrmRead,
                XrmWrite,
                CustomersSearch,
                CustomersDetail,
                AuditRead,
            ]
            .into_iter()
            .collect(),
            Self::Finance => [
                WorkspaceRead,
                BillingRead,
                BillingWrite,
                QuotesWrite,
                XrmRead,
                CustomersSearch,
                CustomersDetail,
                AuditRead,
                FinanceWrite,
            ]
            .into_iter()
            .collect(),
            Self::Support => [
                WorkspaceRead,
                CustomersSearch,
                CustomersDetail,
                SupportRetry,
                SyncRetry,
            ]
            .into_iter()
            .collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderScope {
    WorkspaceRead,
    ProductsRead,
    ProductsWrite,
    BillingRead,
    BillingWrite,
    QuotesWrite,
    XrmRead,
    XrmWrite,
    CustomersSearch,
    CustomersDetail,
    AuditRead,
    GrantsManage,
    FinanceWrite,
    SupportRetry,
    SyncRetry,
}

impl ProviderScope {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "workspace_read" => Some(Self::WorkspaceRead),
            "products_read" => Some(Self::ProductsRead),
            "products_write" => Some(Self::ProductsWrite),
            "billing_read" => Some(Self::BillingRead),
            "billing_write" => Some(Self::BillingWrite),
            "quotes_write" => Some(Self::QuotesWrite),
            "xrm_read" => Some(Self::XrmRead),
            "xrm_write" => Some(Self::XrmWrite),
            "customers_search" => Some(Self::CustomersSearch),
            "customers_detail" => Some(Self::CustomersDetail),
            "audit_read" => Some(Self::AuditRead),
            "grants_manage" => Some(Self::GrantsManage),
            "finance_write" => Some(Self::FinanceWrite),
            "support_retry" => Some(Self::SupportRetry),
            "sync_retry" => Some(Self::SyncRetry),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::WorkspaceRead => "workspace_read",
            Self::ProductsRead => "products_read",
            Self::ProductsWrite => "products_write",
            Self::BillingRead => "billing_read",
            Self::BillingWrite => "billing_write",
            Self::QuotesWrite => "quotes_write",
            Self::XrmRead => "xrm_read",
            Self::XrmWrite => "xrm_write",
            Self::CustomersSearch => "customers_search",
            Self::CustomersDetail => "customers_detail",
            Self::AuditRead => "audit_read",
            Self::GrantsManage => "grants_manage",
            Self::FinanceWrite => "finance_write",
            Self::SupportRetry => "support_retry",
            Self::SyncRetry => "sync_retry",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProviderGrant {
    pub id: Uuid,
    pub provider_org_id: Uuid,
    pub user_id: Option<Uuid>,
    pub user_email: String,
    pub role: ProviderRole,
    pub extra_scopes: Vec<ProviderScope>,
    pub revoked: bool,
}

impl ProviderGrant {
    #[must_use]
    pub fn scopes(&self) -> BTreeSet<ProviderScope> {
        let mut scopes = self.role.base_scopes();
        // Existing support grants may predate the restriction on extra scopes.
        if self.role != ProviderRole::Support {
            scopes.extend(self.extra_scopes.iter().copied());
        }
        scopes
    }

    #[must_use]
    pub fn allows(&self, scope: ProviderScope) -> bool {
        !self.revoked && self.scopes().contains(&scope)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderActor {
    pub user_id: Option<Uuid>,
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GrantMatrixRow {
    pub role: &'static str,
    pub scopes: Vec<&'static str>,
}

#[must_use]
pub fn grant_matrix() -> Vec<GrantMatrixRow> {
    [
        ProviderRole::Admin,
        ProviderRole::CatalogEditor,
        ProviderRole::Sales,
        ProviderRole::Finance,
        ProviderRole::Support,
    ]
    .into_iter()
    .map(|role| GrantMatrixRow {
        role: role.as_str(),
        scopes: role
            .base_scopes()
            .into_iter()
            .map(ProviderScope::as_str)
            .collect(),
    })
    .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DetailPermissions {
    pub contacts: bool,
    pub quotes: bool,
    pub invoices: bool,
    pub documents: bool,
    pub usage: bool,
    pub audit: bool,
    pub retry: bool,
}

#[must_use]
pub fn detail_permissions(role: ProviderRole) -> DetailPermissions {
    detail_permissions_for_scopes(role, &role.base_scopes())
}

#[must_use]
pub fn detail_permissions_for_grant(grant: &ProviderGrant) -> DetailPermissions {
    if grant.revoked {
        return DetailPermissions {
            contacts: false,
            quotes: false,
            invoices: false,
            documents: false,
            usage: false,
            audit: false,
            retry: false,
        };
    }
    detail_permissions_for_scopes(grant.role, &grant.scopes())
}

fn detail_permissions_for_scopes(
    role: ProviderRole,
    scopes: &BTreeSet<ProviderScope>,
) -> DetailPermissions {
    DetailPermissions {
        contacts: role != ProviderRole::Support && scopes.contains(&ProviderScope::CustomersDetail),
        quotes: scopes.contains(&ProviderScope::BillingRead),
        invoices: scopes.contains(&ProviderScope::BillingRead),
        // #4225 — finance is a provider billing role and must never read customer
        // documents or bot conversations; only the provider admin owns that view.
        documents: role == ProviderRole::Admin,
        usage: matches!(
            role,
            ProviderRole::Admin | ProviderRole::Finance
        ),
        audit: scopes.contains(&ProviderScope::AuditRead),
        retry: scopes.contains(&ProviderScope::SupportRetry)
            || scopes.contains(&ProviderScope::SyncRetry),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderError {
    Unauthenticated,
    Forbidden,
    ScopeDenied(ProviderScope),
    NotFound(String),
    InvalidInput(String),
    Conflict(String),
    Blocked(String),
    Database,
}

impl ProviderError {
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unauthenticated => "unauthenticated",
            Self::Forbidden => "forbidden",
            Self::ScopeDenied(_) => "scope_denied",
            Self::NotFound(_) => "not_found",
            Self::InvalidInput(_) => "invalid_input",
            Self::Conflict(_) => "conflict",
            Self::Blocked(_) => "destination_blocked",
            Self::Database => "internal_error",
        }
    }

    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Unauthenticated => "Authentication is required.".to_string(),
            Self::Forbidden => "You do not have access to this provider workspace.".to_string(),
            Self::ScopeDenied(scope) => {
                format!("This action requires the {} grant.", scope.as_str())
            }
            Self::NotFound(message) => message.clone(),
            Self::InvalidInput(message) => message.clone(),
            Self::Conflict(message) => message.clone(),
            Self::Blocked(message) => message.clone(),
            Self::Database => "The provider operation could not be completed.".to_string(),
        }
    }

    #[must_use]
    pub fn status(&self) -> StatusCode {
        match self {
            Self::Unauthenticated => StatusCode::UNAUTHORIZED,
            Self::Forbidden | Self::ScopeDenied(_) | Self::Blocked(_) => StatusCode::FORBIDDEN,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::InvalidInput(_) => StatusCode::BAD_REQUEST,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::Database => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for ProviderError {
    fn into_response(self) -> Response {
        let status = self.status();
        let body = Json(serde_json::json!({
            "error": {
                "code": self.code(),
                "message": self.message(),
            }
        }));
        (status, body).into_response()
    }
}

#[derive(Debug, Deserialize)]
pub struct GrantBody {
    pub user_email: String,
    pub role: String,
    #[serde(default)]
    pub extra_scopes: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Deserialize)]
pub struct ReasonBody {
    pub reason: String,
}

#[derive(Debug, Deserialize)]
pub struct FinancialActionBody {
    pub action: String,
    pub entity_id: Uuid,
    pub reason: String,
    #[serde(default)]
    pub confirmed: bool,
    #[serde(default)]
    pub impact_acknowledged: bool,
}

#[derive(Debug, Deserialize)]
pub struct PublishOfferBody {
    pub product_id: Option<Uuid>,
    pub plan: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub amount: f64,
    pub currency: String,
    #[serde(default)]
    pub billing_period: Option<String>,
    #[serde(default)]
    pub requirements: serde_json::Value,
}

#[derive(Debug, Deserialize)]
pub struct CreateQuoteBody {
    pub customer_org_id: Uuid,
    pub customer_email: String,
    pub customer_name: String,
    pub amount: f64,
    pub currency: String,
    #[serde(default)]
    pub valid_until: Option<String>,
    #[serde(default)]
    pub requirements: serde_json::Value,
}

#[derive(Debug, Serialize)]
pub struct MetricCount {
    pub value: Option<i64>,
    pub unavailable_reason: Option<String>,
}

impl MetricCount {
    #[must_use]
    pub fn available(value: i64) -> Self {
        Self {
            value: Some(value),
            unavailable_reason: None,
        }
    }

    #[must_use]
    pub fn unavailable(reason: impl Into<String>) -> Self {
        Self {
            value: None,
            unavailable_reason: Some(reason.into()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandoffTarget {
    Products,
    Billing,
    Xrm,
}

impl HandoffTarget {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "products" => Some(Self::Products),
            "billing" => Some(Self::Billing),
            "xrm" => Some(Self::Xrm),
            _ => None,
        }
    }

    #[must_use]
    pub fn required_scope(self) -> ProviderScope {
        match self {
            Self::Products => ProviderScope::ProductsRead,
            Self::Billing => ProviderScope::BillingRead,
            Self::Xrm => ProviderScope::XrmRead,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HandoffResolution {
    pub target: HandoffTarget,
    pub authorized: bool,
    pub url: Option<String>,
    pub message_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OnboardingItem {
    pub key: &'static str,
    pub ready: bool,
    pub link: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OnboardingReadiness {
    pub ready: bool,
    pub items: Vec<OnboardingItem>,
    pub preview_url: Option<String>,
    pub shareable_offer_url: Option<String>,
    pub last_successful_sync_at: Option<chrono::DateTime<chrono::Utc>>,
}
