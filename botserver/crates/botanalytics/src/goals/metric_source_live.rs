//! Provider and bounded execution for the live `sheet` and `api_command`
//! metric sources (#3216).
//!
//! SQL runs in-process against the bot database (`metric_source_run.rs`). A
//! sheet and a catalogued API command need resources this crate does not own —
//! Drive and the command catalog — so the host installs a
//! [`LiveSourceProvider`] at boot. Selector parsing and numeric coercion live
//! in `metric_source_selector.rs`; this file owns the provider contract, the
//! timeout and the mapping of every failure to a typed [`SourceError`] (a
//! failed computation, never a 500).

use super::metric_source::{SourceError, SourceKind};
use super::metric_source_selector::{
    numeric_from_json, parse_api_command_selector, parse_sheet_selector, read_sheet_selector,
    SheetSelector,
};
use super::*;
use async_trait::async_trait;
use std::sync::{Arc, OnceLock};

/// Wall-clock ceiling for one sheet read or command execution. The first read
/// of a freshly created sheet can include a cold object-store connection, so
/// the bound is generous but still finite (a stuck call is a failed
/// computation, never a hung request).
pub(crate) const LIVE_SOURCE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

/// One sheet read request handed to the host provider.
#[derive(Debug, Clone)]
pub struct SheetSourceRequest {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub user_id: Uuid,
    /// A Sheet app id (`users/{owner}/sheets/{id}.json`) or a Drive path.
    pub workbook: String,
    pub timeout_seconds: u64,
}

/// One command execution request handed to the host provider.
#[derive(Debug, Clone)]
pub struct ApiCommandRequest {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub user_id: Uuid,
    pub command: String,
    pub params: serde_json::Value,
    pub timeout_seconds: u64,
}

/// Host callbacks for the sources this crate cannot read by itself.
#[async_trait]
pub trait LiveSourceProvider: Send + Sync {
    /// Load a workbook as the Sheet app's JSON document (worksheets → cells).
    async fn load_sheet(
        &self,
        request: SheetSourceRequest,
    ) -> Result<serde_json::Value, SourceError>;
    /// Execute one catalogued API command and return its JSON answer.
    async fn run_command(
        &self,
        request: ApiCommandRequest,
    ) -> Result<serde_json::Value, SourceError>;
}

static PROVIDER: OnceLock<Arc<dyn LiveSourceProvider>> = OnceLock::new();

/// Install the host provider. Idempotent: a second call is ignored so a test
/// bootstrap cannot replace a real provider.
pub fn install_live_source_provider(provider: Arc<dyn LiveSourceProvider>) -> bool {
    PROVIDER.set(provider).is_ok()
}

pub(crate) fn live_source_provider() -> Option<Arc<dyn LiveSourceProvider>> {
    PROVIDER.get().cloned()
}

/// Resolve a live source through the installed provider.
pub(crate) async fn resolve_live_source(
    kind: SourceKind,
    expression: Option<&str>,
    org_id: Uuid,
    branch_id: Uuid,
    user_id: Uuid,
) -> Result<f64, SourceError> {
    let provider = live_source_provider().ok_or(SourceError::ProviderUnavailable)?;
    resolve_with_provider(
        provider.as_ref(),
        kind,
        expression,
        org_id,
        branch_id,
        user_id,
    )
    .await
}

/// The same resolution against an explicit provider (testable without a
/// process-wide install).
pub(crate) async fn resolve_with_provider(
    provider: &dyn LiveSourceProvider,
    kind: SourceKind,
    expression: Option<&str>,
    org_id: Uuid,
    branch_id: Uuid,
    user_id: Uuid,
) -> Result<f64, SourceError> {
    match kind {
        SourceKind::Sheet => {
            let expression = expression.ok_or(SourceError::ExpressionEmpty)?;
            let selector = parse_sheet_selector(expression)?;
            load_and_read(provider, &selector, org_id, branch_id, user_id).await
        }
        SourceKind::ApiCommand => {
            let expression = expression.ok_or(SourceError::ExpressionEmpty)?;
            let selector = parse_api_command_selector(expression)?;
            let request = ApiCommandRequest {
                org_id,
                branch_id,
                user_id,
                command: selector.command,
                params: selector.params,
                timeout_seconds: LIVE_SOURCE_TIMEOUT.as_secs(),
            };
            let answer = tokio::time::timeout(LIVE_SOURCE_TIMEOUT, provider.run_command(request))
                .await
                .map_err(|_| SourceError::Timeout)??;
            numeric_from_json(&answer)
        }
        SourceKind::Manual | SourceKind::Sql => Err(SourceError::UnsupportedKind),
    }
}

async fn load_and_read(
    provider: &dyn LiveSourceProvider,
    selector: &SheetSelector,
    org_id: Uuid,
    branch_id: Uuid,
    user_id: Uuid,
) -> Result<f64, SourceError> {
    let request = SheetSourceRequest {
        org_id,
        branch_id,
        user_id,
        workbook: selector.workbook.clone(),
        timeout_seconds: LIVE_SOURCE_TIMEOUT.as_secs(),
    };
    let spreadsheet = tokio::time::timeout(LIVE_SOURCE_TIMEOUT, provider.load_sheet(request))
        .await
        .map_err(|_| SourceError::Timeout)??;
    read_sheet_selector(&spreadsheet, selector)
}
