use super::*;

pub async fn generate_report(
    headers: HeaderMap,
    Json(req): Json<GenerateReport>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    resolve_branch(&headers)?;
    let kind = req.kind.trim();
    if kind.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Report kind is required".to_string()));
    }
    // No report generator/artifact store is wired. Do not insert a metadata
    // row or manufacture a URL that cannot be retrieved (#4414).
    Err((
        StatusCode::SERVICE_UNAVAILABLE,
        format!("Report generation is unavailable for kind '{kind}': no report generator is configured"),
    ))
}

/// `GET /api/banking/reports/:id` — resolves a historical report reference.
///
/// Existing metadata rows were written before output storage existed. They
/// must not look downloadable: a present row answers 410 with a typed message,
/// and a missing/foreign row stays 404 for the scoped branch.
pub async fn download_report(
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let existing: Option<Uuid> = diesel::sql_query(
        "SELECT id FROM banking_reports WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result::<ReportIdRow>(&mut conn)
    .optional()
    .map_err(db::map_diesel_err)?
    .map(|row| row.id);
    match existing {
        Some(_) => Err((
            StatusCode::GONE,
            "Report output is unavailable: this historical entry has no readable artifact".to_string(),
        )),
        None => Err((StatusCode::NOT_FOUND, format!("Report {id} not found"))),
    }
}

#[derive(diesel::QueryableByName)]
struct ReportIdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}
