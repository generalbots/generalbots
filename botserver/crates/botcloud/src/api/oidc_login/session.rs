//! Cloud JWT/cookie session minting and Cloud↔Suite redirect for OIDC login.

use super::*;

use crate::SaasService;
use axum::{
    body::Body,
    http::{header, HeaderMap, StatusCode},
    response::Response,
};
use diesel::PgConnection;
use uuid::Uuid;

use super::flow::{build_destination, cookie_authenticates_target};

pub(crate) struct OidcSession {
    pub token: String,
    pub claim_email: String,
    pub workspace_url: Option<String>,
}

/// Mints the same claims, session cache entry, persisted session and
/// domain-scoped cookie as password login, preserving org/branch membership
/// and RBAC roles resolved from the verified existing user.
pub(crate) async fn create_oidc_session(
    service: &SaasService,
    conn: &mut PgConnection,
    account: &super::account::ResolvedAccount,
) -> Result<OidcSession, String> {
    let sub = account.user_id.to_string();
    let branch_scope = branch_for_subject(conn, &sub)
        .or_else(|| resolve_branch_from_user_binding(conn, &account.email));
    let org_scope = branch_scope.and_then(|branch| {
        #[derive(diesel::QueryableByName)]
        struct OrgRow {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            org_id: Uuid,
        }
        diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .load::<OrgRow>(conn)
            .ok()
            .and_then(|rows| rows.into_iter().next())
            .map(|row| row.org_id)
    });
    let bucket = branch_scope.and_then(|branch| branch_bucket_claim(conn, branch));
    let workspace_url = branch_scope.and_then(|branch| workspace_url_for_branch(conn, branch));
    let header = base64_url_encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let ttl = i64::try_from(OIDC_LOGIN_TOKEN_TTL_SECS).unwrap_or(604_800);
    let exp = chrono::Utc::now().timestamp().saturating_add(ttl);
    let jti = botsecurity_auth::jwt::revocation::generate_jti();
    let mut claims = serde_json::Map::new();
    claims.insert("sub".to_string(), serde_json::Value::String(sub.clone()));
    claims.insert(
        "email".to_string(),
        serde_json::Value::String(account.email.clone()),
    );
    claims.insert("exp".to_string(), serde_json::Value::from(exp));
    claims.insert("jti".to_string(), serde_json::Value::String(jti));
    if let (Some(org_id), Some(branch)) = (org_scope, branch_scope) {
        claims.insert(
            "org_id".to_string(),
            serde_json::Value::String(org_id.to_string()),
        );
        claims.insert(
            "branch_id".to_string(),
            serde_json::Value::String(branch.to_string()),
        );
        if let Some(bucket_value) = &bucket {
            claims.insert(
                "bucket".to_string(),
                serde_json::Value::String(bucket_value.clone()),
            );
        }
    }
    let payload_body = serde_json::Value::Object(claims).to_string();
    let payload = base64_url_encode(payload_body.as_bytes());
    let token = jwt_sign(&header, &payload, service.config.jwt_secret.as_bytes())?;
    let roles = resolve_rbac_roles(conn, &sub);
    {
        use botcoredirectory::auth_routes::{persist_session, SessionUserData, SESSION_CACHE};
        let session_user = SessionUserData {
            user_id: sub.clone(),
            email: account.email.clone(),
            username: account.username.clone(),
            first_name: None,
            last_name: None,
            display_name: Some(account.display_name.clone()),
            organization_id: org_scope.map(|org| org.to_string()),
            roles,
            bucket: bucket.clone(),
            created_at: chrono::Utc::now().timestamp(),
        };
        let mut cache = SESSION_CACHE.write().await;
        cache.insert(token.clone(), session_user.clone());
        drop(cache);
        persist_session(&token, &session_user);
    }
    tracing::info!("cloud login minted JWT for {} via OIDC", account.email);
    Ok(OidcSession {
        token,
        claim_email: account.email.clone(),
        workspace_url,
    })
}

/// Non-cookie-domain fallback: a same-origin `/api/auth/suite-sso` hop on the
/// destination host sets the host cookie there. Never used on a shared cookie
/// domain, where the clean destination already carries no token.
pub(crate) fn suite_sso_hop(
    destination: &url::Url,
    token: &str,
) -> Result<String, String> {
    let mut redirect = destination.path().to_owned();
    if let Some(query) = destination.query() {
        redirect.push('?');
        redirect.push_str(query);
    }
    let mut hop = destination.clone();
    hop.set_path("/api/auth/suite-sso");
    hop.set_query(None);
    hop.set_fragment(None);
    hop.query_pairs_mut()
        .append_pair("token", token)
        .append_pair("redirect", &redirect);
    Ok(hop.to_string())
}

pub(crate) fn session_redirect_response(
    headers: &HeaderMap,
    session: &OidcSession,
    base_url: &str,
    redirect_after: Option<&str>,
    public_query: &[(String, String)],
    request_origin_value: &str,
) -> Result<Response, String> {
    let destination = build_destination(
        redirect_after,
        public_query,
        session.workspace_url.as_deref(),
        base_url,
        request_origin_value,
    )
    .ok_or_else(|| "oidc destination was not a safe http(s) URL".to_string())?;
    let location = if cookie_authenticates_target(headers, &destination) {
        destination.to_string()
    } else {
        suite_sso_hop(&destination, &session.token)?
    };
    let host = botsecurity_auth::sso_cookie::request_host(headers);
    let mut builder = Response::builder()
        .status(StatusCode::SEE_OTHER)
        .header(header::LOCATION, location)
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::REFERRER_POLICY, "no-referrer");
    if let Some(cookie) = session_cookie_header(&session.token, host.as_deref()) {
        builder = builder.header(header::SET_COOKIE, cookie);
    }
    if let Some(marker) = botsecurity_auth::sso_cookie::ui_auth_marker_cookie(
        host.as_deref(),
        OIDC_LOGIN_TOKEN_TTL_SECS,
    ) {
        builder = builder.header(header::SET_COOKIE, marker);
    }
    if let Some(clear) = botsecurity_auth::oidc_login::clear_nonce_cookie() {
        builder = builder.header(header::SET_COOKIE, clear);
    }
    builder
        .body(Body::empty())
        .map_err(|error| format!("oidc redirect response: {error}"))
}
