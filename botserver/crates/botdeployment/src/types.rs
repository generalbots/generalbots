//! Type definitions for deployment module
//!
//! Three project types under the ALM (Forgejo) model:
//! - **bots**: GB Native scripts in .gbdialog/ — no ALM, runs in chat mode
//! - **apps**: Custom full-stack apps — ALM repo → alm-ci builds → own Incus container
//! - **sites**: Static HTML/CSS/JS — ALM repo → alm-ci builds → Caddy serves from proxy container

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};

use std::path::Path;

use super::forgejo::ForgejoError;
use super::paths::{validate_app_name, validate_relative_file_path};
use super::{log_and_sanitize, StringError};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum ProjectType {
    #[default]
    Bot,
    App {
        framework: String,
        node_version: Option<String>,
        build_command: Option<String>,
        output_directory: Option<String>,
    },
    Site,
}

impl std::fmt::Display for ProjectType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProjectType::Bot => write!(f, "bot"),
            ProjectType::App { framework, .. } => write!(f, "app-{}", framework),
            ProjectType::Site => write!(f, "site"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum DeployTarget {
    None,
    IncusContainer,
    CaddyStatic,
}

impl From<&ProjectType> for DeployTarget {
    fn from(pt: &ProjectType) -> Self {
        match pt {
            ProjectType::Bot => DeployTarget::None,
            ProjectType::App { .. } => DeployTarget::IncusContainer,
            ProjectType::Site => DeployTarget::CaddyStatic,
        }
    }
}

impl std::fmt::Display for DeployTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeployTarget::None => write!(f, "none"),
            DeployTarget::IncusContainer => write!(f, "incus-container"),
            DeployTarget::CaddyStatic => write!(f, "caddy-static"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeployKey {
    pub key_id: String,
    pub key_hash: String,
    pub org: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeployGatewayRequest {
    pub app_name: String,
    pub org: String,
    pub project_type: ProjectType,
    pub artifact_url: String,
    pub environment: DeploymentEnvironment,
    /// #1386 — the project's per-environment database URL. When present it is
    /// injected into the container's `app.service` as `DATABASE_URL` so the
    /// deployed app reaches its own database through the standard env-var
    /// convention (dev twin gets the `_dev` database, prod the public one).
    #[serde(default)]
    pub database_url: Option<String>,
    /// #4521 — optional monorepo crate/package directory and start override.
    #[serde(default)]
    pub package_dir: Option<String>,
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub start_command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeployGatewayResponse {
    pub success: bool,
    pub url: Option<String>,
    pub container: Option<String>,
    pub status: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeploymentConfig {
    pub organization: String,
    pub app_name: String,
    pub project_type: ProjectType,
    pub deploy_target: DeployTarget,
    pub environment: DeploymentEnvironment,
    pub custom_domain: Option<String>,
    pub ci_cd_enabled: bool,
    /// #1386 — per-environment database URL propagated to the deploy gateway
    /// (see `DeployGatewayRequest::database_url`).
    #[serde(default)]
    pub database_url: Option<String>,
    /// #4521 — optional monorepo crate/package directory and start override.
    #[serde(default)]
    pub package_dir: Option<String>,
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub start_command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum DeploymentEnvironment {
    #[default]
    Development,
    Staging,
    Production,
}

impl std::fmt::Display for DeploymentEnvironment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeploymentEnvironment::Development => write!(f, "development"),
            DeploymentEnvironment::Staging => write!(f, "staging"),
            DeploymentEnvironment::Production => write!(f, "production"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeploymentResult {
    pub url: String,
    pub repository: String,
    pub project_type: String,
    pub deploy_target: String,
    pub environment: String,
    pub status: DeploymentStatus,
    pub metadata: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum DeploymentStatus {
    Pending,
    Building,
    Deployed,
    Failed,
}

#[derive(Debug)]
pub enum DeploymentError {
    ConfigurationError(String),
    ForgejoError(String),
    GitError(String),
    CiCdError(String),
}

impl std::fmt::Display for DeploymentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeploymentError::ConfigurationError(msg) => {
                write!(f, "Configuration error: {}", msg)
            }
            DeploymentError::ForgejoError(msg) => write!(f, "Forgejo error: {}", msg),
            DeploymentError::GitError(msg) => write!(f, "Git error: {}", msg),
            DeploymentError::CiCdError(msg) => write!(f, "CI/CD error: {}", msg),
        }
    }
}

impl std::error::Error for DeploymentError {}

impl From<ForgejoError> for DeploymentError {
    fn from(err: ForgejoError) -> Self {
        DeploymentError::ForgejoError(err.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct GeneratedApp {
    pub name: String,
    pub description: String,
    pub files: Vec<GeneratedFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedFile {
    pub path: String,
    pub content: Vec<u8>,
}

impl GeneratedApp {
    pub fn new(name: String, description: String) -> Self {
        Self {
            name,
            description,
            files: Vec::new(),
        }
    }

    pub fn temp_dir(&self) -> Result<std::path::PathBuf, DeploymentError> {
        validate_app_name(&self.name)?;
        let temp_dir = std::env::temp_dir()
            .join("gb-deployments")
            .join(&self.name);
        Ok(temp_dir)
    }

    /// Validate the whole payload before any filesystem path is assembled
    /// (#3638). The handler calls this so a hostile name/path is a 400, not a
    /// late write failure.
    pub fn validate(&self) -> Result<(), DeploymentError> {
        validate_app_name(&self.name)?;
        for file in &self.files {
            validate_relative_file_path(&file.path)?;
        }
        Ok(())
    }

    /// Write every file under `temp_dir`.
    ///
    /// `temp_dir` is created fresh by the caller. Each `files[].path` is a
    /// plain relative path and the resolved parent is re-checked against the
    /// canonical temp root, so neither an absolute path nor `..` nor a
    /// planted symlink can write outside it (#3638).
    pub fn write_files_to(&self, temp_dir: &Path) -> Result<(), DeploymentError> {
        self.validate()?;
        let canon_base = temp_dir.canonicalize().map_err(|e| {
            DeploymentError::GitError(format!(
                "Failed to canonicalize temp dir {}: {e}",
                temp_dir.display()
            ))
        })?;
        for file in &self.files {
            let relative = validate_relative_file_path(&file.path)?;
            let file_path = canon_base.join(&relative);
            if let Some(parent) = file_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| {
                    DeploymentError::GitError(format!(
                        "Failed to create parent dir {}: {e}",
                        parent.display()
                    ))
                })?;
                if let Ok(canon_parent) = parent.canonicalize() {
                    if !canon_parent.starts_with(&canon_base) {
                        return Err(DeploymentError::ConfigurationError(
                            "file path escapes the deployment temp dir".to_string(),
                        ));
                    }
                }
            }
            if let Ok(canon_target) = file_path.canonicalize() {
                if !canon_target.starts_with(&canon_base) {
                    return Err(DeploymentError::ConfigurationError(
                        "file path escapes the deployment temp dir".to_string(),
                    ));
                }
            }
            std::fs::write(&file_path, &file.content)
                .map_err(|e| DeploymentError::GitError(format!("Failed to write file: {e}")))?;
        }
        Ok(())
    }

    pub fn add_file(&mut self, path: String, content: Vec<u8>) {
        self.files.push(GeneratedFile { path, content });
    }

    pub fn add_text_file(&mut self, path: String, content: String) {
        self.add_file(path, content.into_bytes());
    }
}

#[derive(Debug, Deserialize)]
pub struct DeploymentRequest {
    pub organization: Option<String>,
    pub app_name: String,
    pub project_type: String,
    pub description: Option<String>,
    pub framework: Option<String>,
    pub environment: String,
    pub custom_domain: Option<String>,
    pub ci_cd_enabled: Option<bool>,
    pub node_version: Option<String>,
    pub build_command: Option<String>,
    pub output_directory: Option<String>,
    /// #768 — optional per-project scope; when present, the deployment is
    /// gated by the caller's role on that project (admin+ required).
    #[serde(default)]
    pub project_id: Option<uuid::Uuid>,
    /// #1280 — the acting user the internal caller is publishing on behalf
    /// of. Internal (X-Internal-Token) requests authenticate as a nil user,
    /// so the handler cannot resolve a role from the session alone; vibe run
    /// contexts carry the initiating user_id here and the handler enforces
    /// the same RBAC gate for them (never silently privileged).
    #[serde(default)]
    pub on_behalf_of_user: Option<uuid::Uuid>,
    /// The project's source files to deploy, relative paths to bytes. When
    /// present, these are pushed to the ALM repo instead of an empty app.
    #[serde(default)]
    pub files: Vec<GeneratedFile>,
    /// #1386 — per-environment database URL resolved by the publish flow
    /// (production → `app_{branch}_{slug}`, dev → `..._dev`). The gateway
    /// injects it into the deployed app's systemd unit as `DATABASE_URL`;
    /// the URL is never generated inside the gateway anymore so the same
    /// database follows every redeploy of an environment.
    #[serde(default)]
    pub database_url: Option<String>,
    /// #4521 — optional crate/package directory, entry and start command
    /// overrides for monorepos (propagated to the gateway).
    #[serde(default)]
    pub package_dir: Option<String>,
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub start_command: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DeploymentResponse {
    pub success: bool,
    pub url: Option<String>,
    pub repository: Option<String>,
    pub project_type: Option<String>,
    pub deploy_target: Option<String>,
    pub status: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ProjectTypesResponse {
    pub project_types: Vec<ProjectTypeInfo>,
}

#[derive(Debug, Serialize)]
pub struct ProjectTypeInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub deploy_target: String,
    pub features: Vec<String>,
}

#[derive(Debug)]
pub enum DeploymentApiError {
    ValidationError(String),
    DeploymentFailed(String),
    ConfigurationError(String),
    /// #768 — the caller is authenticated but lacks the required role.
    Forbidden(String),
}

impl IntoResponse for DeploymentApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            DeploymentApiError::ValidationError(msg) => (StatusCode::BAD_REQUEST, msg),
            DeploymentApiError::DeploymentFailed(msg) => {
                let error = StringError(msg);
                let sanitized = log_and_sanitize(&error, "deployment");
                (StatusCode::INTERNAL_SERVER_ERROR, sanitized.message)
            }
            DeploymentApiError::ConfigurationError(msg) => {
                let error = StringError(msg);
                let sanitized = log_and_sanitize(&error, "deployment_config");
                (StatusCode::INTERNAL_SERVER_ERROR, sanitized.message)
            }
            DeploymentApiError::Forbidden(msg) => (StatusCode::FORBIDDEN, msg),
        };

        let body = Json(serde_json::json!({
            "success": false,
            "error": message,
        }));

        (status, body).into_response()
    }
}
