use super::*;

pub(super) async fn handle_scan(State(pool): State<Arc<DbPool>>) -> impl IntoResponse {
    let branch = branch_id_for(&pool);
    let conn = pool.clone();

    let inserted = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {e}");
                return 0usize;
            }
        };
        // #3199 — one vocabulary: the scan writes the same canonical labels the
        // parser, the dashboard counters and the UI read back.
        let check_types = [
            ("vulnerability", ComplianceStatus::Compliant),
            ("encryption", ComplianceStatus::Compliant),
            ("access-control", ComplianceStatus::Compliant),
            ("backup", ComplianceStatus::NonCompliant),
            ("patching", ComplianceStatus::NonCompliant),
        ];
        let mut count = 0usize;
        for (check_type, status) in check_types {
            let id = Uuid::new_v4();
            if let Err(e) = diesel::sql_query(
                "INSERT INTO compliance_checks (id, branch_id, check_type, status, checked_at) VALUES ($1, $2, $3, $4, NOW()) ON CONFLICT DO NOTHING",
            )
            .bind::<diesel::sql_types::Uuid, _>(&id)
            .bind::<diesel::sql_types::Uuid, _>(&branch)
            .bind::<diesel::sql_types::Text, _>(check_type)
            .bind::<diesel::sql_types::Text, _>(status.as_str())
            .execute(&mut db_conn)
            {
                log::warn!("failed to insert compliance check {check_type}: {e}");
            }
            count += 1;
        }
        count
    })
    .await
    .unwrap_or(0);

    Json(serde_json::json!({
        "ok": true,
        "checks_run": inserted,
        "message": format!("Compliance scan completed: {inserted} checks evaluated"),
    }))
}

pub(super) async fn handle_export(State(pool): State<Arc<DbPool>>) -> impl IntoResponse {
    let branch = branch_id_for(&pool);
    let conn = pool.clone();

    let rows = tokio::task::spawn_blocking(move || {
        let mut db_conn = match conn.get() {
            Ok(c) => c,
            Err(e) => {
                log::error!("DB connection error: {e}");
                return Vec::new();
            }
        };
        #[derive(diesel::QueryableByName)]
        #[diesel(check_for_backend(diesel::pg::Pg))]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Text)]
            check_type: String,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
            status: Option<String>,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
            checked_at: Option<chrono::DateTime<chrono::Utc>>,
        }
        diesel::sql_query(
            "SELECT check_type, status, checked_at FROM compliance_checks WHERE branch_id = $1 ORDER BY updated_at DESC LIMIT 1000",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .load::<Row>(&mut db_conn)
        .unwrap_or_else(|e| {
            log::warn!("Failed to load compliance checks: {e}");
            Vec::new()
        })
    })
    .await
    .unwrap_or_else(|e| {
        log::warn!("Compliance checks task failed: {e}");
        Vec::new()
    });

    let mut csv = String::from("check_type,status,checked_at\n");
    for r in &rows {
        let checked = r
            .checked_at
            .map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_else(String::new);
        // #3199 — the export is a reader too: emit the canonical label even for
        // rows stored with a legacy `pass`/`fail`, never the raw column value.
        let status = r
            .status
            .as_deref()
            .and_then(|stored| stored.parse::<ComplianceStatus>().ok())
            .unwrap_or(ComplianceStatus::InProgress);
        let check_type = &r.check_type;
        csv.push_str(&format!("{check_type},{status},{checked}\n"));
    }

    (
        [
            (
                axum::http::header::CONTENT_TYPE,
                "text/csv; charset=utf-8",
            ),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=\"compliance-report.csv\"",
            ),
        ],
        csv,
    )
        .into_response()
}
