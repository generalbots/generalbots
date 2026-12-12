//! #1441 P2 — CSV import/export for leads plus the audit-trail reader
//! (split from `bulk_csv.rs` to respect the 450-line budget; the bulk
//! action handlers stay there).

use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use botsecurity_core::upload_policy::{self, UploadClass};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use crate::audit;
use crate::models::XrmDeal;
use crate::requests::{CsvImportReport, CsvLeadRow};
use crate::schema::{xrm_accounts, xrm_contacts, xrm_deals};
use crate::handlers::csv_parse::{csv_cell, csv_number, csv_opt, normalise_email, parse_leads_csv};
use crate::scope::{branch_from_jwt, email_from_jwt};
use crate::CrateState;

fn get_bot_context(state: &CrateState) -> Uuid {
    state.get_bot_context()
}

/// #1456 — import options: `?dry_run=true` validates without writing.
#[derive(Debug, serde::Deserialize)]
pub struct ImportQuery {
    pub dry_run: Option<bool>,
}

fn db_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
}

// ────────────────────────────────────────────────────────────────────────────
// CSV export / import
// ────────────────────────────────────────────────────────────────────────────

/// `GET /api/xrm/leads/export` — the branch's leads as `text/csv`, honoring
/// the same `stage`/`search` filters as the list endpoint.
pub async fn export_leads_csv(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<crate::requests::ListQuery>,
) -> Result<impl IntoResponse, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch_from_jwt(&headers, &mut conn).unwrap_or_else(|| get_bot_context(&state));

    // #1456 — bounded export; X-Total-Count reports the full branch volume
    // so the UI can show "exported N of M".
    let total: i64 = filtered_deals(branch_id, query.stage.clone(), query.search.clone())
        .count()
        .get_result(&mut conn)
        .map_err(db_err)?;
    let rows: Vec<XrmDeal> = filtered_deals(branch_id, query.stage, query.search)
        .order(xrm_deals::created_at.desc())
        .limit(50_000)
        .load(&mut conn)
        .map_err(db_err)?;

    let mut out = String::from("title,first_name,last_name,email,phone,company,job_title,source,value,currency,stage\n");
    for row in &rows {
        let contact = match row.contact_id {
            Some(cid) => xrm_contacts::table
                .filter(xrm_contacts::id.eq(cid))
                .select((
                    xrm_contacts::first_name,
                    xrm_contacts::last_name,
                    xrm_contacts::email,
                    xrm_contacts::phone,
                    xrm_contacts::job_title,
                ))
                .first::<(
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                    Option<String>,
                )>(&mut conn)
                .ok(),
            None => None,
        };
        let (first, last, email, phone, job) = crate::value_or_default(contact.map(|(f, l, e, p, j)| {
            (
                crate::value_or_default(f),
                crate::value_or_default(l),
                e,
                p,
                j,
            )
        }));
        let company = match row.account_id {
            Some(aid) => crate::default_on_error(
                xrm_accounts::table
                    .filter(xrm_accounts::id.eq(aid))
                    .select(xrm_accounts::name)
                    .first::<String>(&mut conn),
                "account name lookup for CSV export",
            ),
            None => String::new(),
        };
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{}\n",
            csv_opt(&row.title),
            csv_cell(&first),
            csv_cell(&last),
            csv_opt(&email),
            csv_opt(&phone),
            csv_cell(&company),
            csv_opt(&job),
            csv_opt(&row.source),
            csv_number(row.value),
            csv_opt(&row.currency),
            csv_opt(&row.stage),
        ));
    }
    audit::record(
        &state,
        audit::AuditRecord {
            headers: &headers,
            branch_id,
            entity: "lead",
            entity_id: None,
            action: "export_csv",
            before: None,
            after: None,
            detail: Some(serde_json::json!({ "rows": rows.len(), "total": total })),
        },
    );
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (header::HeaderName::from_static("x-total-count"), total.to_string()),
        ],
        out,
    ))
}

/// Builds the branch-scoped, filter-honoring deals query. Used twice per
/// export (#1456): once for the total count, once for the bounded page.
fn filtered_deals(
    branch_id: Uuid,
    stage: Option<String>,
    search: Option<String>,
) -> xrm_deals::BoxedQuery<'static, diesel::pg::Pg> {
    let mut q = xrm_deals::table
        .filter(xrm_deals::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(stage) = stage {
        q = q.filter(xrm_deals::stage.eq(stage));
    }
    if let Some(search) = search {
        q = q.filter(xrm_deals::title.ilike(format!("%{search}%")));
    }
    q
}

/// `POST /api/xrm/leads/import` — parse a CSV body (`text/csv` or JSON rows)
/// into leads. Email is the dedupe key inside the branch; rows with no email
/// and no name are reported as errors instead of being dropped silently.
pub async fn import_leads_csv(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<ImportQuery>,
    body: String,
) -> Result<Json<CsvImportReport>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch_from_jwt(&headers, &mut conn).unwrap_or_else(|| get_bot_context(&state));
    let actor = email_from_jwt(&headers);

    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("text/csv");
    let rows: Vec<CsvLeadRow> = if content_type.contains("application/json") {
        serde_json::from_str(&body)
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("invalid JSON rows: {e}")))?
    } else {
        // #2132 — a CSV import is an upload: the payload must be the text it
        // claims to be, not markup or a binary disguised as `.csv`.
        if let Err(error) = upload_policy::validate_upload(
            UploadClass::SpreadsheetImport,
            "leads.csv",
            content_type,
            body.as_bytes(),
        ) {
            return Err(upload_policy::rejection_message(&error, &headers));
        }
        parse_leads_csv(&body)?
    };

    let mut report = CsvImportReport {
        imported: 0,
        skipped_duplicates: 0,
        errors: Vec::new(),
    };
    let dry_run = query.dry_run.unwrap_or(false);
    let now = chrono::Utc::now();
    // E-mails already seen in *this* file: the query below only detects rows
    // that already exist in the branch, so a repeated row inside one
    // spreadsheet used to import twice.
    let mut seen_emails: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (idx, row) in rows.iter().enumerate() {
        let email = normalise_email(row.email.as_deref());
        let has_name = row.first_name.as_deref().map(str::trim).filter(|s| !s.is_empty()).is_some()
            || row.last_name.as_deref().map(str::trim).filter(|s| !s.is_empty()).is_some()
            || row.title.as_deref().map(str::trim).filter(|s| !s.is_empty()).is_some();
        if email.is_none() && !has_name {
            report.errors.push((idx + 1, "row has neither email nor name".to_string()));
            continue;
        }

        // Branch-wide dedupe on email — the same key the lead form uses.
        if let Some(mail) = email.as_deref() {
            if !seen_emails.insert(mail.to_string()) {
                report.skipped_duplicates += 1;
                continue;
            }
            let match_ids: Vec<Uuid> = crate::default_on_error(
                xrm_contacts::table
                    .filter(xrm_contacts::branch_id.eq(branch_id))
                    .filter(xrm_contacts::email.ilike(mail))
                    .select(xrm_contacts::id)
                    .load(&mut conn),
                "dedupe lookup for CSV import",
            );
            let exists = if match_ids.is_empty() {
                0
            } else {
                xrm_deals::table
                    .filter(xrm_deals::branch_id.eq(branch_id))
                    .filter(xrm_deals::contact_id.eq_any(&match_ids))
                    .count()
                    .get_result::<i64>(&mut conn)
                    .unwrap_or(0)
            };
            if exists > 0 {
                report.skipped_duplicates += 1;
                continue;
            }
        }

        // #1456 — dry run: validate only, write nothing. Duplicates are
        // still detected above; everything below would create rows.
        if dry_run {
            report.imported += 1;
            continue;
        }

        let contact_id = email.and_then(|mail| {
            xrm_contacts::table
                .filter(xrm_contacts::branch_id.eq(branch_id))
                .filter(xrm_contacts::email.ilike(mail.as_str()))
                .select(xrm_contacts::id)
                .first::<Uuid>(&mut conn)
                .ok()
                .or_else(|| {
                    let cid = Uuid::new_v4();
                    diesel::insert_into(xrm_contacts::table)
                        .values((
                            xrm_contacts::id.eq(cid),
                            xrm_contacts::org_id.eq(branch_id),
                            xrm_contacts::bot_id.eq(state.bot_for_branch(branch_id)),
                            xrm_contacts::branch_id.eq(branch_id),
                            xrm_contacts::first_name.eq(row.first_name.clone()),
                            xrm_contacts::last_name.eq(row.last_name.clone()),
                            xrm_contacts::email.eq(row.email.clone()),
                            xrm_contacts::phone.eq(row.phone.clone()),
                            xrm_contacts::company.eq(row.company.clone()),
                            xrm_contacts::job_title.eq(row.job_title.clone()),
                            xrm_contacts::source.eq(row.source.clone()),
                            xrm_contacts::created_at.eq(now),
                            xrm_contacts::updated_at.eq(now),
                        ))
                        .execute(&mut conn)
                        .ok()
                        .map(|_| cid)
                })
        });

        let title = row
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .or_else(|| {
                let name = [row.first_name.as_deref(), row.last_name.as_deref()]
                    .iter()
                    .flatten()
                    .filter(|s| !s.trim().is_empty())
                    .copied()
                    .collect::<Vec<&str>>()
                    .join(" ");
                if name.is_empty() { None } else { Some(format!("Lead — {name}")) }
            })
            .unwrap_or_else(|| "Imported lead".to_string());

        let lead = XrmDeal {
            id: Uuid::new_v4(),
            org_id: branch_id,
            bot_id: state.bot_for_branch(branch_id),
            branch_id,
            contact_id,
            account_id: None,
            am_id: None,
            lead_id: None,
            title: Some(title.clone()),
            name: Some(title),
            description: None,
            value: row.value,
            currency: row.currency.clone(),
            stage_id: None,
            stage: Some(row.stage.clone().unwrap_or_else(|| "new".to_string())),
            probability: None,
            source: row.source.clone(),
            segment_id: None,
            department_id: None,
            expected_close_date: None,
            actual_close_date: None,
            period: None,
            deal_date: None,
            won: None,
            owner_id: None,
            lost_reason: None,
            closed_at: None,
            notes: None,
            tags: None,
            custom_fields: Some(serde_json::json!({
                "imported_by": actor,
                "import_row": idx + 1,
            })),
            created_at: Some(now),
            updated_at: Some(now),
            category_slug: None,
        };
        match diesel::insert_into(xrm_deals::table)
            .values(&lead)
            .execute(&mut conn)
        {
            Ok(_) => {
                report.imported += 1;
                audit::record(
                    &state,
                    audit::AuditRecord {
                        headers: &headers,
                        branch_id,
                        entity: "lead",
                        entity_id: Some(lead.id),
                        action: "import_csv",
                        before: None,
                        after: Some(serde_json::to_value(&lead).unwrap_or(serde_json::Value::Null)),
                        detail: Some(serde_json::json!({ "row": idx + 1 })),
                    },
                );
            }
            Err(e) => report.errors.push((idx + 1, format!("insert failed: {e}"))),
        }
    }

    audit::record(
        &state,
        audit::AuditRecord {
            headers: &headers,
            branch_id,
            entity: "lead",
            entity_id: None,
            action: "import_csv",
            before: None,
            after: None,
            detail: Some(serde_json::json!({
            "rows": report.imported,
            "skipped": report.skipped_duplicates,
            "errors": report.errors.len(),
            "dry_run": dry_run
        })),
        },
    );
    Ok(Json(report))
}

// ────────────────────────────────────────────────────────────────────────────
// Audit trail reader
// ────────────────────────────────────────────────────────────────────────────

/// `GET /api/xrm/audit?entity=&entity_id=&limit=&offset=` — newest-first audit
/// rows for the branch, optionally narrowed to one entity or record.
pub async fn list_audit(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<AuditQuery>,
) -> Result<Json<Vec<crate::models::XrmAuditLog>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch_from_jwt(&headers, &mut conn).unwrap_or_else(|| get_bot_context(&state));

    let mut q = crate::schema::xrm_audit_logs::table
        .filter(crate::schema::xrm_audit_logs::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(entity) = query.entity {
        q = q.filter(crate::schema::xrm_audit_logs::entity.eq(entity));
    }
    if let Some(entity_id) = query.entity_id {
        q = q.filter(crate::schema::xrm_audit_logs::entity_id.eq(entity_id));
    }
    let rows = q
        .order(crate::schema::xrm_audit_logs::created_at.desc())
        .limit(query.limit.unwrap_or(50))
        .offset(query.offset.unwrap_or(0))
        .load::<crate::models::XrmAuditLog>(&mut conn)
        .map_err(db_err)?;
    Ok(Json(rows))
}

#[derive(Debug, serde::Deserialize)]
pub struct AuditQuery {
    pub entity: Option<String>,
    pub entity_id: Option<Uuid>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}
