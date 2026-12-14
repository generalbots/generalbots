use axum::{
    extract::{Path, Query, State},
    routing::{get, post},
    Extension, Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

fn default_domain_state() -> String {
    "none".to_string()
}

impl Default for WebAppConfig {
    fn default() -> Self {
        Self {
            theme: String::new(),
            layout: String::new(),
            auth_required: false,
            custom_domain: None,
            domain_state: default_domain_state(),
            campaign_link: None,
            meta_tags: HashMap::new(),
            scripts: Vec::new(),
            styles: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebApp {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub template: WebAppTemplate,
    pub status: WebAppStatus,
    pub config: WebAppConfig,
    /// Tenant that owns the site (#3078). Stamped from the creating caller's
    /// verified branch; the reason a form capture can never fall back to a
    /// process-wide "default bot" branch. Nil only on sites created before
    /// this field existed — those fall back to the process branch.
    #[serde(default)]
    pub branch_id: Uuid,
    /// Owning organization of `branch_id`, resolved from the site's branch.
    #[serde(default)]
    pub org_id: Uuid,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub enum WebAppTemplate {
    #[default]
    Blank,
    Landing,
    Dashboard,
    Form,
    Portal,
    Custom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub enum WebAppStatus {
    #[default]
    Draft,
    Published,
    Archived,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebAppConfig {
    pub theme: String,
    pub layout: String,
    pub auth_required: bool,
    pub custom_domain: Option<String>,
    /// #2538 — domain verification state: pending | active | none.
    #[serde(default = "default_domain_state")]
    pub domain_state: String,
    /// #2538 — campaign link attribution for a published site.
    #[serde(default)]
    pub campaign_link: Option<String>,
    pub meta_tags: HashMap<String, String>,
    pub scripts: Vec<String>,
    pub styles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebAppPage {
    pub id: Uuid,
    pub app_id: Uuid,
    pub path: String,
    pub title: String,
    pub content: String,
    pub layout: Option<String>,
    pub is_index: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebAppComponent {
    pub id: Uuid,
    pub app_id: Uuid,
    pub name: String,
    pub component_type: ComponentType,
    pub props: serde_json::Value,
    pub children: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ComponentType {
    Container,
    Text,
    Image,
    Button,
    Form,
    Input,
    Table,
    Chart,
    Custom(String),
}

#[derive(Debug, Deserialize)]
pub struct CreateAppRequest {
    pub name: String,
    /// Public URL segment. When absent (or nothing survives `slugify`) the
    /// name is used, so a caller can publish at the address it asked for.
    #[serde(default)]
    pub slug: Option<String>,
    pub description: Option<String>,
    pub template: Option<WebAppTemplate>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAppRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub status: Option<WebAppStatus>,
    pub config: Option<WebAppConfig>,
}

#[derive(Debug, Deserialize)]
pub struct CreatePageRequest {
    pub path: String,
    pub title: String,
    pub content: String,
    pub layout: Option<String>,
    pub is_index: bool,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub limit: Option<usize>,
    pub offset: Option<usize>,
    pub status: Option<String>,
}

#[cfg(test)]
mod tests;

mod campaign_attr;
mod configure_routes;
mod csp;
mod escape;
mod form_endpoints;
mod forms;
mod persistence;
mod render_html;
mod render_routes;
mod site_seed;
mod weba_capture;
mod weba_scope;
mod weba_state;

pub use configure_routes::*;
pub use csp::*;
pub use escape::*;
pub use forms::*;
pub use persistence::*;
pub use render_html::*;
pub use site_seed::*;
pub use weba_state::*;
