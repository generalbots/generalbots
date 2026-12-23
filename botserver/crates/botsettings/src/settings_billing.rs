use axum::{
    extract::State,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
};
use diesel::RunQueryDsl;
use std::sync::Arc;

use botcore::shared::state::AppState;

use crate::settings_api::{get_conn, resolve_user_id};

/// Escape stored billing values before they reach the plan/invoice fragments
/// (follow-up to #3625). Plan names, statuses and invoice numbers are written
/// by billing rows, not hard-coded here.
fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// The branch that owns the caller's billing rows. `None` means the session
/// has no resolvable branch, and a caller must never fall back to a
/// tenant-wide list (that is how six branches' placeholder invoices leaked
/// into one account's Settings page).
fn caller_branch_id(
    state: &Arc<AppState>,
    headers: &axum::http::HeaderMap,
    conn: &mut diesel::PgConnection,
) -> Option<uuid::Uuid> {
    let uid = resolve_user_id(state, headers).ok()?;
    #[derive(diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct BranchRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch_id: uuid::Uuid,
    }
    diesel::sql_query("SELECT branch_id FROM xrm_contacts WHERE owner_id = $1 LIMIT 1")
        .bind::<diesel::sql_types::Uuid, _>(uid)
        .get_result::<BranchRow>(conn)
        .ok()
        .map(|r| r.branch_id)
}

/// A zero-value invoice is a generated placeholder, not a charge. Settings
/// should not present it as an invoice the account ever received.
fn invoice_total_visible(total: Option<&bigdecimal::BigDecimal>) -> bool {
    total.is_some_and(|value| value > &bigdecimal::BigDecimal::from(0))
}

fn empty_invoices_html() -> String {
    r#"<div class="empty-state"><p>No invoices yet</p></div>"#.to_string()
}

/// GET /api/user/billing/plan — the caller's subscription plan, scoped to
/// their branch so the settings page never shows another org's plan.
pub async fn billing_plan(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let mut conn = match get_conn(&state) {
        Some(c) => c,
        None => return Html(String::new()),
    };

    let branch_id = caller_branch_id(&state, &headers, &mut conn);

    #[derive(Debug, diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct PlanRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        plan: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
        amount: Option<bigdecimal::BigDecimal>,
    }

    // Bound parameter, never string-interpolated: branch_id comes from the
    // session's own contact row, and the fallback is the nil (global) branch.
    let scope_branch = branch_id.unwrap_or_else(uuid::Uuid::nil);
    // `billing_recurring` has no `plan_name` column (#1942). The plan label is
    // persisted in `description` as `{plan} - {detail}` (see
    // botvibe::metering and botbilling::process_expiring_subscriptions), so the
    // first segment is the plan name.
    let plan: Option<PlanRow> = match diesel::sql_query(
        "SELECT COALESCE(NULLIF(split_part(description, ' - ', 1), ''), 'free') AS plan,
                COALESCE(status, 'active') AS status,
                amount
         FROM billing_recurring WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(scope_branch)
    .get_result(&mut conn)
    {
        Ok(p) => Some(p),
        Err(e) => { log::debug!("billing plan lookup failed: {e}"); None }
    };

    match plan {
        Some(p) => {
            // #4235 — Standard is the public display label of persisted shared.
            let display_plan = if matches!(p.plan.trim().to_ascii_lowercase().as_str(), "shared" | "standard") {
                "Standard".to_string()
            } else {
                p.plan
            };
            Html(format!(
                r#"<div class="plan-card">
    <span class="plan-name">{plan}</span>
    <span class="plan-status {status}">{status}</span>
    <span class="plan-amount">{amount}</span>
</div>"#,
                status = html_escape(&p.status),
                amount = p.amount.map(|a| format!("${a:.2}")).unwrap_or_else(|| "$0.00".to_string()),
                plan = html_escape(&display_plan),
            ))
        }
        None => Html(
            r#"<div class="plan-card"><span class="plan-name">free</span><span class="plan-status active">active</span><span class="plan-amount">$0.00</span></div>"#
                .to_string(),
        ),
    }
}

/// GET /api/user/billing/invoices — the caller's recent invoices.
pub async fn billing_invoices(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let Some(mut conn) = get_conn(&state) else {
        return Html(String::new());
    };

    // Fail closed: no authenticated caller with a branch means no invoice
    // list. The previous query had no predicate at all and returned the first
    // eight rows of every tenant.
    let Some(scope_branch) = caller_branch_id(&state, &headers, &mut conn) else {
        return Html(empty_invoices_html());
    };

    #[derive(Debug, diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct InvRow {
        #[diesel(sql_type = diesel::sql_types::Varchar)]
        number: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
        total: Option<bigdecimal::BigDecimal>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
        status: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        created_at: chrono::DateTime<chrono::Utc>,
    }

    let rows: Vec<InvRow> = diesel::sql_query(
        "SELECT invoice_number AS number, total, status, created_at \
         FROM billing_invoices WHERE branch_id = $1 \
         ORDER BY created_at DESC LIMIT 64",
    )
    .bind::<diesel::sql_types::Uuid, _>(scope_branch)
    .load(&mut conn)
    .unwrap_or_else(|err| {
        log::warn!("failed to load billing invoices: {err}");
        Vec::new()
    });

    let rows: Vec<InvRow> = rows
        .into_iter()
        .filter(|r| invoice_total_visible(r.total.as_ref()))
        .take(8)
        .collect();

    if rows.is_empty() {
        return Html(empty_invoices_html());
    }

    let mut html = String::new();
    for r in rows {
        html.push_str(&format!(
            r#"<div class="invoice-item"><span class="invoice-number">#{number}</span><span class="invoice-status {status}">{status}</span><span class="invoice-total">{total}</span><span class="invoice-date">{date}</span></div>"#,
            number = html_escape(&r.number),
            status = html_escape(r.status.as_deref().unwrap_or("—")),
            total = r.total.map(|t| format!("${t:.2}")).unwrap_or_else(|| "-".to_string()),
            date = r.created_at.format("%b %d, %Y"),
        ));
    }
    Html(html)
}

/// GET /api/user/billing/payment-methods — honest empty state; no payment
/// instrument storage exists in the settings scope.
pub async fn billing_payment_methods(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    drop(state);
    Html(
        r#"<div class="payment-methods"><div class="payment-method"><span class="method-icon">💳</span><span class="method-label">No payment method on file</span></div></div>"#
            .to_string(),
    )
}

/// POST /api/user/data/export — real, user-scoped ZIP export (#1931).
///
/// Checks available disk space before creating the archive, never includes
/// secrets/credentials, and scopes data to the authenticated caller.
pub async fn data_export(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Response {
    let user_id = match resolve_user_id(&state, &headers) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                [(header::CONTENT_TYPE, "application/json")],
                r#"{"success":false,"message":"Authentication required"}"#,
            )
                .into_response();
        }
    };

    // Disk space check before creating/writing the export artifact.
    // Require a conservative minimum (256 MiB) on the filesystem holding /tmp.
    let min_free: u64 = 256 * 1024 * 1024;
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let tmp = std::env::temp_dir();
    let free = disks
        .iter()
        .filter(|d| tmp.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
        .unwrap_or(u64::MAX);
    if free < min_free {
        // #3007 — CodeQL rust/cleartext-logging: identifier redacted by botlog.
        botlog::safe_warn!(
            "data export refused for {user_id}: insufficient disk space ({free} bytes free)"
        );
        return (
            StatusCode::INSUFFICIENT_STORAGE,
            [(header::CONTENT_TYPE, "application/json")],
            r#"{"success":false,"message":"Insufficient server disk space to generate export"}"#,
        )
            .into_response();
    }

    let mut conn = match get_conn(&state) {
        Some(c) => c,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                [(header::CONTENT_TYPE, "application/json")],
                r#"{"success":false,"message":"Service unavailable"}"#,
            )
                .into_response();
        }
    };

    #[derive(Debug, diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct JsonRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Jsonb>)]
        data: Option<serde_json::Value>,
    }

    // Export only the caller's own profile, selecting safe columns (no
    // password/secret/token material). Scoped by the authenticated user id.
    let profile: serde_json::Value = diesel::sql_query(
        "SELECT to_jsonb(t) AS data FROM (\
           SELECT id, email, username, is_active, is_admin, created_at, updated_at \
           FROM users WHERE id = $1 LIMIT 1\
         ) t",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<JsonRow>(&mut conn)
    .ok()
    .and_then(|r| r.data)
    .unwrap_or(serde_json::Value::Null);

    #[derive(Debug, diesel::QueryableByName)]
    #[diesel(check_for_backend(diesel::pg::Pg))]
    struct PrefRow {
        #[diesel(sql_type = diesel::sql_types::Varchar)]
        preference_key: String,
        #[diesel(sql_type = diesel::sql_types::Jsonb)]
        preference_value: serde_json::Value,
    }
    let prefs_raw: Vec<PrefRow> = diesel::sql_query(
        "SELECT preference_key, preference_value FROM user_preferences WHERE user_id = $1 ORDER BY preference_key",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .load(&mut conn)
    .unwrap_or_else(|err| {
        log::warn!("failed to load user preferences for export: {err}");
        Vec::new()
    });
    let sensitive = ["token", "key", "secret", "password", "credential", "auth", "cookie", "session"];
    let preferences: Vec<serde_json::Value> = prefs_raw
        .into_iter()
        .map(|r| {
            let k = r.preference_key.to_lowercase();
            let redacted = sensitive.iter().any(|x| k.contains(x));
            serde_json::json!({
                "key": r.preference_key,
                "value": if redacted { serde_json::json!("[redacted]") } else { r.preference_value },
            })
        })
        .collect();

    let manifest = serde_json::json!({
        "format": "general-bots-export-v1",
        "exported_at": chrono::Utc::now().to_rfc3339(),
        "user_id": user_id,
        "includes": ["profile.json", "preferences.json", "manifest.json"],
        "excludes": ["passwords", "api_keys", "tokens", "vault_secrets", "credentials"],
        "notes": "Export is scoped to the authenticated user. Preference values with sensitive-looking keys are redacted. Some datasets may be omitted when unavailable.",
    });

    // Build ZIP in memory.
    let build = (|| -> Result<Vec<u8>, String> {
        use std::io::Write;
        let mut cursor = std::io::Cursor::new(Vec::new());
        let mut archive = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::FileOptions::<()>::default()
            .compression_method(zip::CompressionMethod::Deflated);
        archive
            .start_file("manifest.json", opts)
            .map_err(|e| e.to_string())?;
        archive
            .write_all(
                serde_json::to_string_pretty(&manifest)
                    .unwrap_or_else(|err| {
                        log::warn!("failed to serialize export manifest: {err}");
                        String::new()
                    })
                    .as_bytes(),
            )
            .map_err(|e| e.to_string())?;
        archive
            .start_file("profile.json", opts)
            .map_err(|e| e.to_string())?;
        archive
            .write_all(
                serde_json::to_string_pretty(&profile)
                    .unwrap_or_else(|err| {
                        log::warn!("failed to serialize export profile: {err}");
                        String::new()
                    })
                    .as_bytes(),
            )
            .map_err(|e| e.to_string())?;
        archive
            .start_file("preferences.json", opts)
            .map_err(|e| e.to_string())?;
        archive
            .write_all(
                serde_json::to_string_pretty(&preferences)
                    .unwrap_or_else(|err| {
                        log::warn!("failed to serialize export preferences: {err}");
                        String::new()
                    })
                    .as_bytes(),
            )
            .map_err(|e| e.to_string())?;
        archive.finish().map_err(|e| e.to_string())?;
        Ok(cursor.into_inner())
    })();

    let bytes = match build {
        Ok(b) => b,
        Err(e) => {
            // #3008 — CodeQL rust/cleartext-logging: identifier redacted by botlog.
            botlog::safe_error!("data export zip build failed for {user_id}: {e}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                [(header::CONTENT_TYPE, "application/json")],
                r#"{"success":false,"message":"Failed to generate export"}"#,
            )
                .into_response();
        }
    };

    let ts = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
    let filename = format!("generalbots-export-{ts}.zip");
    let mut response = bytes.into_response();
    let h = response.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/zip"));
    h.extend(botsecurity_core::content_disposition::private_attachment_headers(&filename));
    response
}

#[cfg(test)]
mod tests {
    use super::invoice_total_visible;

    #[test]
    fn zero_value_placeholder_invoices_are_hidden() {
        let zero = bigdecimal::BigDecimal::from(0);
        let one = bigdecimal::BigDecimal::from(1);
        assert!(!invoice_total_visible(None));
        assert!(!invoice_total_visible(Some(&zero)));
        assert!(invoice_total_visible(Some(&one)));
    }
}
