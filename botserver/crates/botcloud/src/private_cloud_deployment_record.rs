//! Deployment request and record builder for Private Cloud configured orders
//! (#4236).

use botbilling::private_cloud::{CustomerManagedReadiness, DeploymentMode, PurchaseMode, ValidatedOrder};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::private_cloud_deployment::{DeploymentState, PrivateCloudDeployment};

#[derive(Debug, Clone, Deserialize)]
pub struct CreateDeploymentRequest {
    pub offer_id: String,
    pub purchase_mode: PurchaseMode,
    pub deployment_mode: DeploymentMode,
    pub sku: String,
    pub region: String,
    pub operating_party: String,
    pub quoted_price_cents: u64,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub customer_managed_readiness: Option<CustomerManagedReadiness>,
    #[serde(default)]
    pub quote_request_id: Option<Uuid>,
    #[serde(default)]
    pub workspace_id: Option<Uuid>,
}

impl CreateDeploymentRequest {
    #[must_use]
    pub fn to_order_request(&self) -> botbilling::private_cloud::ConfiguredOrderRequest {
        botbilling::private_cloud::ConfiguredOrderRequest {
            offer_id: self.offer_id.clone(),
            purchase_mode: self.purchase_mode,
            deployment_mode: self.deployment_mode,
            sku: self.sku.clone(),
            region: self.region.clone(),
            operating_party: self.operating_party.clone(),
            quoted_price_cents: self.quoted_price_cents,
            currency: self
                .currency
                .clone()
                .unwrap_or_else(|| "USD".to_string()),
            options: self.options.clone(),
            customer_managed_readiness: self.customer_managed_readiness.clone(),
        }
    }
}

#[must_use]
pub fn build_deployment(
    id: Uuid,
    org_id: Uuid,
    branch_id: Uuid,
    request: &CreateDeploymentRequest,
    validated: ValidatedOrder,
    now: DateTime<Utc>,
) -> PrivateCloudDeployment {
    let initial_state = if validated.missing_prerequisites.is_empty() {
        DeploymentState::Requested
    } else {
        DeploymentState::NeedsAttention
    };
    let note = if validated.missing_prerequisites.is_empty() {
        "deployment requested".to_string()
    } else {
        format!(
            "deployment needs attention: {}",
            validated.missing_prerequisites.join("; ")
        )
    };
    let trail = json!([{
        "at": now,
        "action": "created",
        "from": Value::Null,
        "to": initial_state.as_str(),
        "actor": "customer",
        "note": note,
    }]);
    let config = json!({
        "options": &request.options,
        "missing_prerequisites": &validated.missing_prerequisites,
        "requires_payment_gate": validated.requires_payment_gate,
        "provisions_infrastructure": validated.provisions_infrastructure,
        "offer_id": &validated.offer_id,
    });
    PrivateCloudDeployment {
        id,
        org_id,
        branch_id,
        workspace_id: request.workspace_id,
        quote_request_id: request.quote_request_id,
        provider: validated.provider,
        seller: validated.seller,
        offer_id: validated.offer_id,
        purchase_mode: validated.mode.purchase.as_str().to_string(),
        deployment_mode: validated.mode.deployment.as_str().to_string(),
        ownership: validated.terms.ownership.as_str().to_string(),
        operator: validated.terms.operator,
        data_location: validated.terms.data_location,
        billing_start: validated.terms.billing_start.as_str().to_string(),
        status: initial_state.as_str().to_string(),
        sku: validated.sku,
        region: validated.region,
        cost_cents: i64::try_from(validated.quoted_price_cents).ok(),
        currency: validated.currency,
        approved_by: None,
        approved_at: None,
        external_resource_id: None,
        infrastructure_ready: false,
        workspace_ready: false,
        validated_at: None,
        support_trail: trail,
        config,
        created_at: now,
        updated_at: now,
    }
}
