use super::*;

pub(super) async fn handle_failing_controls(State(pool): State<Arc<DbPool>>) -> impl IntoResponse {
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
        // #3199 — the reader goes through the same vocabulary as the writer:
        // `NonCompliant` covers the canonical label and the legacy `fail`, and
        // a NULL status still counts as a control that needs attention.
        let rows: Vec<DbComplianceCheck> = compliance_checks::table
            .filter(compliance_checks::branch_id.eq(branch))
            .filter(
                compliance_checks::status
                    .eq_any(ComplianceStatus::NonCompliant.stored_labels().to_vec())
                    .or(compliance_checks::status.is_null()),
            )
            .order(compliance_checks::updated_at.desc())
            .limit(25)
            .load::<DbComplianceCheck>(&mut db_conn)
            .unwrap_or_else(|e| {
                log::warn!("Failed to load compliance dashboard rows: {e}");
                Vec::new()
            });
        rows
    })
    .await
    .unwrap_or_else(|e| {
        log::warn!("Failing controls task failed: {e}");
        Vec::new()
    });

    let mut html = String::from("<div class=\"controls-list\">");
    if rows.is_empty() {
        html.push_str("<div class=\"empty-state\"><p>All controls are passing</p></div>");
    }
    for r in &rows {
        let status = r
            .status
            .as_deref()
            .and_then(|stored| stored.parse::<ComplianceStatus>().ok())
            .unwrap_or(ComplianceStatus::InProgress);
        html.push_str(&format!(
            "<div class=\"control-item\" data-control-id=\"{id}\"><span class=\"control-name\">{name}</span><span class=\"badge badge-danger\">{status}</span></div>",
            id = r.id,
            name = html_escape(&r.check_type),
        ));
    }
    html.push_str("</div>");
    Html(html)
}

pub(super) async fn handle_evidence(State(pool): State<Arc<DbPool>>) -> impl IntoResponse {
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
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Text)]
            file_path: String,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
            description: Option<String>,
        }
        diesel::sql_query(
            "SELECT id, file_path, description FROM compliance_evidence WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 25",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .load::<Row>(&mut db_conn)
        .unwrap_or_else(|e| {
            log::warn!("Failed to load compliance dashboard rows: {e}");
            Vec::new()
        })
    })
    .await
    .unwrap_or_else(|e| {
        log::warn!("Evidence task failed: {e}");
        Vec::new()
    });

    let mut html = String::from("<div class=\"evidence-list\">");
    if rows.is_empty() {
        html.push_str("<div class=\"empty-state\"><p>No evidence items yet</p></div>");
    }
    for r in &rows {
        html.push_str(&format!(
            "<div class=\"evidence-item\" data-evidence-id=\"{id}\"><span class=\"evidence-file\">{file}</span><span class=\"evidence-desc\">{desc}</span></div>",
            id = r.id,
            file = html_escape(&r.file_path),
            desc = html_escape(r.description.as_deref().unwrap_or("")),
        ));
    }
    html.push_str("</div>");
    Html(html)
}

pub(super) async fn handle_audit_log(State(pool): State<Arc<DbPool>>) -> impl IntoResponse {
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
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Text)]
            action: String,
            #[diesel(sql_type = diesel::sql_types::Text)]
            resource_type: String,
            #[diesel(sql_type = diesel::sql_types::Timestamptz)]
            created_at: chrono::DateTime<chrono::Utc>,
        }
        diesel::sql_query(
            "SELECT id, action, resource_type, created_at FROM compliance_audit_log WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 25",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .load::<Row>(&mut db_conn)
        .unwrap_or_else(|e| {
            log::warn!("Failed to load compliance dashboard rows: {e}");
            Vec::new()
        })
    })
    .await
    .unwrap_or_else(|e| {
        log::warn!("Audit log task failed: {e}");
        Vec::new()
    });

    let mut html = String::from("<div class=\"log-list\">");
    if rows.is_empty() {
        html.push_str("<div class=\"empty-state\"><p>No audit events yet</p></div>");
    }
    for r in &rows {
        html.push_str(&format!(
            "<div class=\"log-item\" data-log-id=\"{id}\"><span class=\"log-action\">{action}</span><span class=\"log-target\">{target}</span><span class=\"log-time\">{time}</span></div>",
            id = r.id,
            action = html_escape(&r.action),
            target = html_escape(&r.resource_type),
            time = r.created_at.format("%Y-%m-%d %H:%M"),
        ));
    }
    html.push_str("</div>");
    Html(html)
}
