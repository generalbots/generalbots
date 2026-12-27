pub mod api;
pub mod auth_providers;
pub mod bot_create;
pub mod ai_subscription;
pub mod commercial_scope;
pub mod commercial_record_scope;
pub mod saas_provider_policy;
pub mod saas_provider_readiness;
pub mod saas_provider_update_policy;
pub mod saas_reconciliation;
pub mod saas_reconciliation_batch;
pub mod saas_reconciliation_store;
pub mod saas_ownership_admin;
pub mod resume;
pub mod compute_provisioning;
pub mod compute_constraints;
pub mod domain_provisioning;
pub mod domain_provisioning_policy;
pub mod branch_scope;
pub mod workspace_migration;
pub mod quote_request;
pub mod quote_request_store;
pub mod offer_projection;
pub mod quote_service;
pub mod settlement;
pub mod private_cloud_deployment;
pub mod private_cloud_deployment_error;
pub mod private_cloud_deployment_record;
pub mod private_cloud_deployment_store;
pub mod integration;
pub mod notifier;
pub mod cloud_ui;
pub mod ownership_summary;
pub mod vouchers;
pub mod domains;
pub mod payment_cards;
pub mod provider_workspace;
pub mod partner_plan;
pub mod schema_ext;
pub mod stripe;
pub mod webhook;

use botbilling::api::BillingApiState;
use botbilling::stripe_integration::StripeClient;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub use botlib::db_pool::DbPool;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalculatorPayload {
    pub plan: String,
    pub period: String,
    pub storage: f64,
    pub ai: Vec<String>,
    pub total: f64,
    pub currency: String,
}

pub struct SaasService {
    pub billing_state: Arc<BillingApiState>,
    pub stripe: StripeClient,
    pub config: SaasConfig,
}

#[derive(Debug, Clone)]
pub struct SaasConfig {
    pub base_url: String,
    pub jwt_secret: String,
    pub mc_path: String,
    pub mc_alias: String,
    pub templates_dir: String,
    pub directory_api_url: Option<String>,
    pub directory_service_token: Option<String>,
    pub directory_external_domain: Option<String>,
    /// Operator opt-in (directory_config.json) mirroring
    /// botcoredirectory's flag: accept plain-http directory URLs for
    /// password-bearing calls even on non-private hosts (e.g. when Zitadel
    /// is reached through a local reverse proxy by DNS name).
    pub directory_allow_insecure_http: bool,
}

impl SaasService {
    pub fn new(
        billing_state: Arc<BillingApiState>,
        stripe: StripeClient,
        config: SaasConfig,
    ) -> Self {
        Self {
            billing_state,
            stripe,
            config,
        }
    }

    pub fn pool(&self) -> &DbPool {
        &self.billing_state.pool
    }
}
