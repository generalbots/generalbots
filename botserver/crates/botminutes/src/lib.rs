pub mod actions;
pub mod db;
pub mod documents;
pub mod export;
pub mod export_render;
pub mod forms;
pub mod handlers;
pub mod models;
pub mod routes;
pub mod sample;
pub mod storage;
pub mod transcripts;

pub use routes::configure;

/// Resolve the same workspace for Minutes JSON and embedded Meet views.
/// A session without a verified workspace must never read or write global rows.
pub fn request_branch(
    headers: &axum::http::HeaderMap,
    conn: &mut diesel::PgConnection,
) -> Result<uuid::Uuid, (axum::http::StatusCode, String)> {
    require_branch(botcore::shared::tenant::branch_from_request(headers, conn))
}

fn require_branch(branch: Option<uuid::Uuid>) -> Result<uuid::Uuid, (axum::http::StatusCode, String)> {
    branch.filter(|id| !id.is_nil())
        .ok_or_else(|| (axum::http::StatusCode::FORBIDDEN, "minutes_workspace_required".into()))
}

#[cfg(test)]
mod workspace_tests {
    use super::require_branch;
    use uuid::Uuid;

    #[test]
    fn missing_and_global_workspaces_are_denied() {
        for branch in [None, Some(Uuid::nil())] {
            assert_eq!(require_branch(branch).unwrap_err().0, axum::http::StatusCode::FORBIDDEN);
        }
        let branch = Uuid::from_u128(4755);
        assert_eq!(require_branch(Some(branch)), Ok(branch));
    }
}
