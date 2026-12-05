//! Resolve a usable external-drive access token for the file surfaces
//! (#3142, #3143).
//!
//! The browse, import and export handlers all need the same three things: the
//! stored connection, a token that is not stale, and a shared HTTP client.
//! Keeping that in one place means the "reconnect" answer is identical
//! everywhere and a token is never read twice with different rules.

use crate::external::{
    db, engine,
    surface::{SurfaceCode, SurfaceError},
    types::{Connection, Provider},
};
use botcore::shared::state::AppState;
use uuid::Uuid;

/// A connection that can be used for one request.
pub struct DriveAccess {
    /// The stored connection (scopes decide `can_write`).
    pub connection: Connection,
    /// A fresh access token; never logged or returned.
    pub token: String,
    /// Shared client with the module's timeouts.
    pub http: reqwest::Client,
}

/// A Google Drive connection ready for one request.
pub type GdriveAccess = DriveAccess;
/// A OneDrive connection ready for one request.
pub type OnedriveAccess = DriveAccess;
/// A SharePoint connection ready for one request (#3144).
pub type SharepointAccess = DriveAccess;

/// Load the Google Drive connection of a branch and return a usable token.
///
/// * no row → `not_connected`;
/// * row without any token material → `reconnect_required`;
/// * expired token whose refresh fails → whatever [`engine`] classified, which
///   is `reconnect_required` for an auth failure.
pub async fn gdrive(state: &AppState, branch_id: Uuid) -> Result<DriveAccess, SurfaceError> {
    usable(state, branch_id, Provider::GoogleDrive).await
}

/// Load the OneDrive connection of a branch, with the same rules.
pub async fn onedrive(state: &AppState, branch_id: Uuid) -> Result<DriveAccess, SurfaceError> {
    usable(state, branch_id, Provider::OneDrive).await
}

/// Load the SharePoint connection of a branch (#3144). SharePoint has its own
/// row because its consent asks for `Sites.*`, which the OneDrive grant must
/// never request.
pub async fn sharepoint(state: &AppState, branch_id: Uuid) -> Result<DriveAccess, SurfaceError> {
    usable(state, branch_id, Provider::SharePoint).await
}

async fn usable(
    state: &AppState,
    branch_id: Uuid,
    provider: Provider,
) -> Result<DriveAccess, SurfaceError> {
    let connection = {
        let mut conn = db::conn(&state.conn)
            .map_err(|e| SurfaceError::with_detail(SurfaceCode::ProviderError, e))?;
        db::get_connection(&mut conn, branch_id, provider)
            .map_err(|e| SurfaceError::with_detail(SurfaceCode::ProviderError, e))?
            .ok_or_else(|| SurfaceError::new(SurfaceCode::NotConnected))?
    };
    if connection.status == "disconnected" {
        return Err(SurfaceError::new(SurfaceCode::NotConnected));
    }
    let has_access = !connection.access_token.is_empty();
    let has_refresh = connection
        .refresh_token
        .as_deref()
        .is_some_and(|token| !token.is_empty());
    if !has_access && !has_refresh {
        return Err(SurfaceError::new(SurfaceCode::ReconnectRequired));
    }
    let http = engine::http_client()
        .map_err(|error| SurfaceError::with_detail(SurfaceCode::ProviderError, error))?;
    let token = engine::connection_access_token(&http, &state.conn, branch_id, &connection)
        .await
        .map_err(|error| SurfaceError::from_sync(&error))?;
    Ok(DriveAccess {
        connection,
        token,
        http,
    })
}
