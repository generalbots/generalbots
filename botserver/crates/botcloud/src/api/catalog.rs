use super::*;


// ─────────────────────────────────────────────────────────────────────────────
/// `GET /api/cloud/services`
/// Returns provisioned services (active subscriptions).
/// `GET /api/cloud/bots`
pub(crate) async fn list_bots(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;

    let user_branch_id = get_branch_id_from_jwt(&headers, &mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let admin = is_super_admin(&headers, &mut conn).unwrap_or(false);

    #[derive(QueryableByName, Debug)]
    struct BotRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        org_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        created_at: chrono::DateTime<chrono::Utc>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        slug: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        description: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Bool)]
        is_active: bool,
        #[diesel(sql_type = diesel::sql_types::Bool)]
        is_public: bool,
        #[diesel(sql_type = diesel::sql_types::Bool)]
        is_default_for_branch: bool,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        creation_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        provisioning_status: Option<String>,
    }

    // #4232 — include the latest additional-bot provisioning state without
    // changing the existing list contract. Pending tiles can be recovered by
    // creation ID after a refresh; failed tiles offer the same-ID retry.
    const BOT_LIST_SELECT: &str = "SELECT b.id, b.name, branch.org_id, b.created_at, COALESCE(b.slug, '') AS slug, b.description, COALESCE(b.is_active, false) AS is_active, \
        b.is_public, b.is_default_for_branch, p.id AS creation_id, p.status AS provisioning_status \
        FROM bots b LEFT JOIN branches branch ON branch.id = b.branch_id LEFT JOIN LATERAL ( \
            SELECT id, status FROM cloud_bot_provisions WHERE bot_id = b.id \
            ORDER BY created_at DESC LIMIT 1 \
        ) p ON true";
    let rows: Vec<BotRow> = if admin {
        diesel::sql_query(format!("{BOT_LIST_SELECT} ORDER BY b.name"))
            .load(&mut conn)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query: {e}")))?
    } else if let Some(bid) = user_branch_id {
        diesel::sql_query(format!("{BOT_LIST_SELECT} WHERE b.branch_id = $1 ORDER BY b.name"))
        .bind::<diesel::sql_types::Uuid, _>(bid)
        .load(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query: {e}")))?
    } else {
        Vec::new()
    };

    let result: Vec<serde_json::Value> = rows.into_iter().map(|r| {
        serde_json::json!({
            "id": r.id,
            "name": r.name,
            "org_id": r.org_id,
            "created_at": r.created_at,
            "slug": r.slug,
            "description": r.description,
            "is_active": r.is_active,
            "is_public": r.is_public,
            "is_default_for_branch": r.is_default_for_branch,
            "creation_id": r.creation_id,
            "provisioning_status": r.provisioning_status,
        })
    }).collect();

    Ok(Json(serde_json::json!({ "bots": result })))
}

pub(crate) async fn list_services(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;

    let user_branch_id = get_branch_id_from_jwt(&headers, &mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let admin = is_super_admin(&headers, &mut conn).unwrap_or(false);
    if !admin && user_branch_id.is_none() {
        return Err((
            StatusCode::FORBIDDEN,
            "No verified tenant scope for subscriptions".to_string(),
        ));
    }

    use crate::schema_ext::billing_recurring::dsl::*;
    let mut query = billing_recurring
        .select((
            id,
            customer_name,
            description,
            frequency,
            status,
            amount,
            currency,
            interval_count,
            start_date,
            created_at,
            updated_at,
            next_invoice_date,
            end_date,
            org_id,
            branch_id,
            plan_key,
        ))
        .into_boxed();

    if let Some(bid) = user_branch_id {
        query = query.filter(branch_id.eq(bid));
    }

    let subs = query
        .load::<(
            Uuid,
            String,
            Option<String>,
            String,
            String,
            bigdecimal::BigDecimal,
            String,
            i32,
            chrono::NaiveDate,
            chrono::DateTime<chrono::Utc>,
            chrono::DateTime<chrono::Utc>,
            chrono::NaiveDate,
            Option<chrono::NaiveDate>,
            Uuid,
            Uuid,
            Option<String>,
        )>(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query: {e}")))?;

    let result: Vec<serde_json::Value> = subs.into_iter().map(|(sid, cname, desc, freq, stat, amt, cur, _interval, sdate, cdate, revision, next_date, end_date_value, sub_org_id, sub_branch_id, plan_key_value)| {
        let plan_label = desc.as_deref().unwrap_or(&cname);
        let amount_f = botbilling::api_models::bd_to_f64(&amt);
        let amount_minor = amount_f.max(0.0).round() as i64;
        let plan_id = botbilling::entitlements::resolve_plan_key_for_contract(
            plan_key_value.as_deref(),
            desc.as_deref(),
            amount_minor,
        )
        .unwrap_or_else(|_| "unknown".to_string());
        let display_name = botbilling::plans::display_label_for_plan(&plan_id)
            .unwrap_or("Unknown")
            .to_string();
        let friendly_label = if display_name == "Standard" {
            "Standard"
        } else {
            plan_label
        };
        let friendly_desc = if stat == "active" && plan_id == "free" {
            "GBO Free Service".to_string()
        } else if stat == "trialing" {
            format!("GBO {} Service (Trial)", friendly_label)
        } else if stat == "active" {
            format!("GBO {} Service", friendly_label)
        } else {
            friendly_label.to_string()
        };
        let trial_end = if stat == "trialing" {
            next_date.and_hms_opt(0, 0, 0).map(|naive| {
                chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(naive, chrono::Utc)
                    .to_rfc3339()
            })
        } else {
            None
        };
        let description_lower = desc.as_deref().unwrap_or("").to_ascii_lowercase();
        let previous_trial_end = if stat != "trialing" && description_lower.contains("trial") {
            sdate.and_hms_opt(0, 0, 0).map(|naive| {
                chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(naive, chrono::Utc)
                    .to_rfc3339()
            })
        } else {
            None
        };
        let term = match freq.trim().to_ascii_lowercase().as_str() {
            "yearly" | "annual" | "annually" | "year" => "yearly",
            _ => "monthly",
        };
        serde_json::json!({
            "id": sid,
            "subscription_id": sid,
            "name": friendly_desc,
            "description": desc,
            "plan_id": plan_id,
            "technical_id": plan_id,
            "display_name": display_name,
            "status": stat,
            "revision": revision.to_rfc3339(),
            "amount": amt.to_string(),
            "amount_minor": amount_minor,
            "currency": cur,
            "term": term,
            "period": if _interval > 1 { format!("every {} {}", _interval, freq) } else { freq.to_string() },
            "trial_end": trial_end,
            "previous_trial_end": previous_trial_end,
            "next_invoice_date": next_date,
            "end_date": end_date_value,
            "org_id": sub_org_id,
            "branch_id": sub_branch_id,
            "created_at": cdate.to_rfc3339(),
            "expires_at": sdate,
        })
    }).collect();

    let mut result = result;

    // When accessing the cloud for the default org (base system), the host that
    // runs the entire stack is itself the VPS — surface it as a service.
    #[derive(QueryableByName)]
    struct DefaultBranchRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        value: Uuid,
    }
    let default_branch_id: Option<Uuid> = diesel::sql_query(
        "SELECT b.id AS value FROM branches b JOIN organizations o ON o.org_id = b.org_id \
         WHERE o.slug = 'default' LIMIT 1"
    )
    .get_result::<DefaultBranchRow>(&mut conn)
    .optional()
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Default branch query: {e}")))?
    .map(|r| r.value);

    let is_default_access = admin
        || user_branch_id.is_none()
        || (user_branch_id.is_some() && default_branch_id == user_branch_id);

    if is_default_access {
        let scheme = headers
            .get("x-forwarded-proto")
            .and_then(|v| v.to_str().ok())
            .filter(|s| !s.is_empty())
            .unwrap_or("http");
        let host = headers
            .get("host")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let dashboard_url = if !host.is_empty() {
            Some(format!("{scheme}://{host}"))
        } else if !service.config.base_url.is_empty() {
            Some(service.config.base_url.clone())
        } else {
            None
        };
        result.insert(0, serde_json::json!({
            "id": Uuid::nil(),
            "name": "Base System VPS (Own Host)",
            "description": "The host that runs the General Bots base system",
            "status": "active",
            "amount": "0",
            "currency": "USD",
            "period": "monthly",
            "created_at": chrono::Utc::now().to_rfc3339(),
            "expires_at": null,
            "is_base_system": true,
            "dashboard_url": dashboard_url,
        }));
    }

    Ok(Json(serde_json::json!({ "services": result })))
}

// ─────────────────────────────────────────────────────────────────────────────
// Invoices
// ─────────────────────────────────────────────────────────────────────────────

/// `GET /api/cloud/invoices`
pub(crate) async fn list_invoices(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;

    let user_branch_id = get_branch_id_from_jwt(&headers, &mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;

    use botbilling::schema::billing_invoices::dsl::*;
    let mut query = billing_invoices
        .select((id, invoice_number, customer_name, total, status, issue_date, due_date))
        .into_boxed();

    if let Some(bid) = user_branch_id {
        query = query.filter(branch_id.eq(bid));
    }

    let invs = query
        .order(issue_date.desc())
        .limit(50)
        .load::<(Uuid, String, String, bigdecimal::BigDecimal, String, chrono::NaiveDate, chrono::NaiveDate)>(&mut conn)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query: {e}")))?;

    let result: Vec<serde_json::Value> = invs.into_iter().map(|(iid, inum, cname, tot, stat, idate, ddate)| {
        serde_json::json!({
            "id": iid,
            "number": inum,
            "customer": cname,
            "total": tot.to_string(),
            "status": stat,
            "issue_date": idate.to_string(),
            "due_date": ddate.to_string(),
        })
    }).collect();

    Ok(Json(serde_json::json!({ "invoices": result })))
}

// ─────────────────────────────────────────────────────────────────────────────
// Payment Cards (Stripe SetupIntent) — implemented in `crate::payment_cards`
// ─────────────────────────────────────────────────────────────────────────────

// ─────────────────────────────────────────────────────────────────────────────
// Store catalogue (products available for purchase)
// ─────────────────────────────────────────────────────────────────────────────

/// `GET /api/cloud/store`
pub(crate) async fn list_store_items(
    State(_service): State<Arc<SaasService>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    // Static catalog with doubled prices, invisible providers
    let items = serde_json::json!({
        "items": [
            // ── VPS ──
            { "id":"vps-small",  "category":"compute", "name":"VPS Small",  "icon":"🖥️", "price_type":"fixed", "amount":999,  "currency":"usd", "period":"mo", "description":"4 vCPU · 8 GB RAM · 100 GB NVMe · 2 TB BW" },
            { "id":"vps-medium", "category":"compute", "name":"VPS Medium", "icon":"🖥️", "price_type":"fixed", "amount":1999, "currency":"usd", "period":"mo", "description":"6 vCPU · 16 GB RAM · 200 GB NVMe · 4 TB BW" },
            { "id":"vps-large",  "category":"compute", "name":"VPS Large",  "icon":"🖥️", "price_type":"fixed", "amount":3999, "currency":"usd", "period":"mo", "description":"8 vCPU · 32 GB RAM · 400 GB NVMe · 8 TB BW" },
            { "id":"vps-xl",     "category":"compute", "name":"VPS XL",     "icon":"🖥️", "price_type":"fixed", "amount":7999, "currency":"usd", "period":"mo", "description":"16 vCPU · 64 GB RAM · 800 GB NVMe · 16 TB BW" },
            // ── GPU ──
            { "id":"gpu-basic",      "category":"compute", "name":"GPU Basic",      "icon":"⚡", "price_type":"fixed", "amount":3999,  "currency":"usd", "period":"mo", "description":"RTX 3060 12 GB · 4 vCPU · 8 GB RAM" },
            { "id":"gpu-pro",        "category":"compute", "name":"GPU Pro",        "icon":"⚡", "price_type":"fixed", "amount":9999,  "currency":"usd", "period":"mo", "description":"RTX 4090 (24 GB VRAM) · 8 vCPU · 32 GB RAM" },
            { "id":"gpu-enterprise", "category":"compute", "name":"GPU Enterprise", "icon":"⚡", "price_type":"fixed", "amount":29999, "currency":"usd", "period":"mo", "description":"A100 80 GB · 16 vCPU · 64 GB RAM" },
            // ── Storage ──
            { "id":"storage-50",   "category":"storage", "name":"Storage 50 GB",  "icon":"💾", "price_type":"fixed", "amount":999,  "currency":"usd", "period":"mo", "description":"S3-compatible · 100 GB egress" },
            { "id":"storage-250",  "category":"storage", "name":"Storage 250 GB", "icon":"💾", "price_type":"fixed", "amount":2999, "currency":"usd", "period":"mo", "description":"S3-compatible · 500 GB egress · Versioning" },
            { "id":"storage-1tb",  "category":"storage", "name":"Storage 1 TB",   "icon":"💾", "price_type":"fixed", "amount":5999, "currency":"usd", "period":"mo", "description":"S3-compatible · 2 TB egress · Lifecycle mgmt" },
            { "id":"storage-10tb", "category":"storage", "name":"Storage 10 TB",  "icon":"💾", "price_type":"fixed", "amount":19999,"currency":"usd", "period":"mo", "description":"S3-compatible · 20 TB egress · Priority support" },
            // ── Numbers ──
            { "id":"number-local",    "category":"comms", "name":"Local Number",   "icon":"📞", "price_type":"fixed", "amount":599,  "currency":"usd", "period":"mo", "description":"1 number · SMS + Voice · WhatsApp-ready" },
            { "id":"number-global",   "category":"comms", "name":"Global Bundle",  "icon":"📞", "price_type":"fixed", "amount":1999, "currency":"usd", "period":"mo", "description":"3 numbers · Different countries" },
            { "id":"number-business", "category":"comms", "name":"Business Pack",  "icon":"📞", "price_type":"fixed", "amount":4999, "currency":"usd", "period":"mo", "description":"10 numbers · Any countries" },
            // ── Calls ──
            { "id":"calls-100",  "category":"comms", "name":"100 Min Bundle",  "icon":"📱", "price_type":"fixed", "amount":999,  "currency":"usd", "period":"once", "description":"100 outbound minutes · Global coverage" },
            { "id":"calls-500",  "category":"comms", "name":"500 Min Bundle",  "icon":"📱", "price_type":"fixed", "amount":3999, "currency":"usd", "period":"once", "description":"500 outbound minutes · Priority routing" },
            { "id":"calls-1000", "category":"comms", "name":"1000+ Min Bundle","icon":"📱", "price_type":"fixed", "amount":6999, "currency":"usd", "period":"once", "description":"1000 outbound minutes · Dedicated routes" },
            // ── Domains ──
            { "id":"domain-com",  "category":"domains", "name":".com Domain", "icon":"🌐", "price_type":"fixed", "amount":2199, "currency":"usd", "period":"yr", "description":"Free WHOIS privacy · Managed DNS" },
            { "id":"domain-io",   "category":"domains", "name":".io Domain",  "icon":"🌐", "price_type":"fixed", "amount":7199, "currency":"usd", "period":"yr", "description":"Free WHOIS privacy · Managed DNS" },
            { "id":"domain-ai",   "category":"domains", "name":".ai Domain",  "icon":"🌐", "price_type":"fixed", "amount":15999,"currency":"usd", "period":"yr", "description":"Free WHOIS privacy · Managed DNS" },
        ]
    });
    Ok(Json(items))
}

// ─────────────────────────────────────────────────────────────────────────────
// Profile
// ─────────────────────────────────────────────────────────────────────────────

#[derive(QueryableByName, Debug)]
struct CloudProfileRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    user_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    email: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    username: String,
}

fn resolve_cloud_profile_user(
    headers: &HeaderMap,
    conn: &mut diesel::PgConnection,
) -> Result<Option<CloudProfileRow>, (StatusCode, String)> {
    let email = botsecurity_auth::platform_admin::email_from_bearer(headers);
    let subject = crate::branch_scope::subject_from_headers(headers);
    if email.is_none() && subject.is_none() {
        return Ok(None);
    }
    let row = diesel::sql_query(
        "SELECT id AS user_id, email, username FROM users \
         WHERE ($1::uuid IS NOT NULL AND id = $1::uuid) \
            OR ($2::text IS NOT NULL AND lower(email) = lower($2::text)) \
         ORDER BY CASE WHEN $1::uuid IS NOT NULL AND id = $1::uuid THEN 0 ELSE 1 END \
         LIMIT 1",
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(subject)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(email)
    .get_result::<CloudProfileRow>(conn)
    .optional()
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Profile lookup: {e}")))?;
    Ok(row)
}

fn read_cloud_pref(conn: &mut diesel::PgConnection, user_id: Uuid, key: &str) -> String {
    #[derive(QueryableByName)]
    struct PrefRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        value: Option<String>,
    }
    diesel::sql_query(
        "SELECT preference_value #>> '{}' AS value FROM user_preferences \
         WHERE user_id = $1 AND preference_key = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(key)
    .get_result::<PrefRow>(conn)
    .ok()
    .and_then(|r| r.value)
    .unwrap_or_default()
}

fn write_cloud_pref(conn: &mut diesel::PgConnection, user_id: Uuid, key: &str, value: &str) {
    let json = serde_json::json!(value).to_string();
    if let Err(err) = diesel::sql_query(
        "INSERT INTO user_preferences (id, user_id, preference_key, preference_value, created_at, updated_at) \
         VALUES ($1, $2, $3, $4::jsonb, NOW(), NOW()) \
         ON CONFLICT (user_id, preference_key) \
         DO UPDATE SET preference_value = EXCLUDED.preference_value, updated_at = NOW()",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(key)
    .bind::<diesel::sql_types::Text, _>(&json)
    .execute(conn)
    {
        tracing::warn!("cloud profile pref {key} write failed: {err}");
    }
}

/// `GET /api/cloud/profile`
pub(crate) async fn get_profile(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    let Some(user) = resolve_cloud_profile_user(&headers, &mut conn)? else {
        let email = botsecurity_auth::platform_admin::email_from_bearer(&headers)
            .unwrap_or_default();
        if email.is_empty() {
            return Err((StatusCode::UNAUTHORIZED, "Authentication required".to_string()));
        }
        return Ok(Json(serde_json::json!({
            "name": email.split('@').next().unwrap_or("User"),
            "email": email,
            "organization": "",
        })));
    };
    let name = read_cloud_pref(&mut conn, user.user_id, "display_name");
    let organization = read_cloud_pref(&mut conn, user.user_id, "organization");
    Ok(Json(serde_json::json!({
        "name": if name.is_empty() { user.username } else { name },
        "email": user.email,
        "organization": organization,
        "company": organization,
    })))
}

/// `POST/PUT /api/cloud/profile`
pub(crate) async fn update_profile(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<ProfileUpdateBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;
    let Some(user) = resolve_cloud_profile_user(&headers, &mut conn)? else {
        return Err((StatusCode::UNAUTHORIZED, "Authentication required".to_string()));
    };
    let name = body.name.unwrap_or_default().trim().chars().take(120).collect::<String>();
    let organization = body.organization.unwrap_or_default().trim().chars().take(160).collect::<String>();
    write_cloud_pref(&mut conn, user.user_id, "display_name", &name);
    write_cloud_pref(&mut conn, user.user_id, "organization", &organization);
    Ok(Json(serde_json::json!({
        "status": "ok",
        "name": if name.is_empty() { user.username } else { name },
        "email": user.email,
        "organization": organization,
        "company": organization,
    })))
}

// ─────────────────────────────────────────────────────────────────────────────
// Top-up (Special Offers)
