use super::*;
use super::oidc_callback::{create_callback_url, valid_auth_request};

#[path = "login_cookie.rs"]
mod login_cookie;
use login_cookie::{complete_login_response, LOGIN_TOKEN_TTL_SECS};
pub(crate) use login_cookie::{
    body_token_allowed, session_cookie_header, signup_resume_cookie,
};

/// OIDC login sessions use the same lifetime as password login sessions.
pub(crate) const OIDC_LOGIN_TOKEN_TTL_SECS: u64 = LOGIN_TOKEN_TTL_SECS;

#[path = "login_directory.rs"]
mod login_directory;
use login_directory::{
    allows_username_fallback, resolve_login_verification, LoginVerification, SessionCheck,
};
/// Verifies the password with Zitadel sessions, or a local argon2 hash in dev.
pub(crate) async fn handle_login(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> Result<Response, (StatusCode, String)> {
    use std::time::{SystemTime, UNIX_EPOCH};

    // A login body is untrusted text: the address goes into directory lookups
    // and becomes a signed identity claim. The old `contains('@')` check let an
    // address carrying quotes and JSON members reach both stages, so a caller
    // could authenticate their own bare account and still mint a payload with
    // attacker-chosen `sub`/`email`/`org_id`/`branch_id` claims (GHSA-6rm3).
    // Only a strict ASCII address is accepted and only the normalized value is
    // used from here on.
    let Some(login_email) = normalize_login_email(&body.email) else {
        return Err((StatusCode::BAD_REQUEST, "Invalid email".to_string()));
    };

    // Try Zitadel v2 sessions API for password verification.
    // Returns (stable Zitadel user id, password-verified flag): this Zitadel
    // build omits session factors, so a created session proves the password but
    // may not expose the user id — in that case callers resolve the stable id
    // from the users table keyed by the verified email.
    // #1262 — resolve the directory token with a Vault fallback so a missing
    // `service_token` in directory_config.json can never silently disable
    // password verification. The error below makes the unavailable case
    // diagnosable instead of surfacing as a bare "Invalid credentials".
    let effective_directory_token = match (&service.config.directory_api_url, &service.config.directory_service_token) {
        (Some(_), Some(token)) if !token.is_empty() => Some(token.clone()),
        (Some(_), _) => match directory_token_from_vault() {
            Some(t) => {
                tracing::warn!(
                    "directory_config.json has no service_token - using Vault gbo/directory fallback"
                );
                Some(t)
            }
            None => {
                tracing::error!(
                    "No directory service token available - Zitadel password verification is DISABLED for this login"
                );
                None
            }
        },
        _ => None,
    };
    // Set when the directory could not be reached at all (timeout, refused
    // connection, DNS). A password that was never actually checked must not be
    // reported as a wrong password: prod saw a login return "Invalid
    // credentials" purely because the Zitadel round trip exceeded the client
    // timeout, which sends users chasing password resets that are not needed.
    let mut directory_unreachable = false;
    let (
        zitadel_user_id,
        zitadel_password_verified,
        zitadel_session_id,
        zitadel_session_token,
        full_email_verified,
    ) = match (&service.config.directory_api_url, &effective_directory_token) {
        (Some(dir_url), Some(dir_token)) => {
            let client = reqwest::Client::builder()
                // A slow credential check (the prod directory took >15 s for
                // some login names) must not look like an outage. The two
                // attempts stay bounded by this per-attempt limit.
                .timeout(std::time::Duration::from_secs(30))
                .build().ok();
            match client {
                Some(c) => {
                    // Zitadel matches `loginName` against a user's login names
                    // (username + org-domain forms). For accounts created with a
                    // bare username, sending the full email fails; try the email
                    // first, then fall back to the username prefix.
                    let username = login_email.split('@').next().unwrap_or(&login_email).to_string();
                    let login_names = [login_email.clone(), username];

                    let mut user_id: Option<String> = None;
                    let mut verified = false;
                    // True only when the password was checked against the FULL
                    // address. The bare-username fallback proves the account,
                    // not the domain in `login_email`: scope and claims must not
                    // be derived from an unverified address (#GHSA-6rm3).
                    let mut full_email_verified = false;
                    let mut session_id: Option<String> = None;
                    let mut session_token: Option<String> = None;

                    let mut email_outcome: Option<SessionCheck> = None;
                    let mut username_outcome: Option<SessionCheck> = None;

                    for (name_index, login_name) in login_names.iter().enumerate() {
                        // Use the v2 `checks` wrapper so the password is actually
                        // verified. A bare `{loginName, password}` flat shape makes
                        // Zitadel start a session WITHOUT checking credentials, so
                        // ANY password would mint a valid JWT. The checks wrapper
                        // runs the user + password checks and only returns a
                        // session when they pass (wrong password -> COMMAND-3M0fs).
                        let mut rb = c.post(format!("{dir_url}/v2/sessions"))
                            .header("Authorization", format!("Bearer {dir_token}"))
                            .json(&serde_json::json!({
                                "checks": {
                                    "user": { "loginName": login_name },
                                    "password": { "password": body.password }
                                }
                            }));
                        if let Some(host) = &service.config.directory_external_domain {
                            rb = rb.header("Host", host);
                        }
                        let outcome = match rb.send().await {
                            Ok(r) => {
                                let status = r.status();
                                let outcome = SessionCheck::from_status(status.as_u16());
                                if outcome != SessionCheck::Verified {
                                    tracing::warn!(
                                        "Zitadel session check rejected credentials for loginName '{}' (HTTP {})",
                                        login_name,
                                        status.as_u16()
                                    );
                                    outcome
                                } else {
                                    verified = true;
                                    full_email_verified = name_index == 0;
                                    // On a successful checks wrapper, the response carries
                                    // the verified user factor directly; use it as the
                                    // stable JWT subject (RBAC derives UUIDv5 from it).
                                    let session = r.json::<serde_json::Value>().await.ok();
                                    // OIDC finalization needs the fresh session proof.
                                    // It is consumed in-process by CreateCallback and is
                                    // never returned to the browser or placed in a URL.
                                    session_id = session.as_ref()
                                        .and_then(|v| v.get("sessionId").and_then(|s| s.as_str()))
                                        .map(|s| s.to_string());
                                    session_token = session.as_ref()
                                        .and_then(|v| v.get("sessionToken").and_then(|s| s.as_str()))
                                        .map(|s| s.to_string());
                                    // #1263 — never fall back to `sessionId` here: it
                                    // changes on every login, so the JWT sub (and
                                    // everything derived from it — RBAC UUIDv5, org
                                    // membership, project ownership) would rotate per
                                    // session. When this build omits session factors,
                                    // leave user_id None; the verified-password path
                                    // below resolves the STABLE subject from the users
                                    // table keyed by the verified email.
                                    user_id = session.as_ref()
                                        .and_then(|v| v.get("factors").cloned())
                                        .and_then(|f| f.get("user").cloned())
                                        .and_then(|u| u.get("userId").or_else(|| u.get("id")).cloned())
                                        .and_then(|uid| uid.as_str().map(|s| s.to_string()));
                                    outcome
                                }
                            }
                            Err(e) => {
                                tracing::warn!("Zitadel session check failed for loginName '{}': {}", login_name, e);
                                SessionCheck::DirectoryUnreachable
                            }
                        };

                        if name_index == 0 {
                            email_outcome = Some(outcome);
                        } else {
                            username_outcome = Some(outcome);
                        }
                        // Stop on success, on a transport failure, and on every
                        // definitive 4xx except an email lookup miss. Only the
                        // 404 fallback may try the bare username.
                        match outcome {
                            SessionCheck::Verified => break,
                            _ if name_index == 0 && allows_username_fallback(outcome) => {}
                            _ => break,
                        }
                    }

                    if let Some(email_attempt) = email_outcome {
                        if resolve_login_verification(email_attempt, username_outcome)
                            == LoginVerification::DirectoryUnavailable
                        {
                            directory_unreachable = true;
                        }
                    }

                    (
                        user_id,
                        verified,
                        session_id,
                        session_token,
                        full_email_verified,
                    )
                }
                None => (None, false, None, None, false),
            }
        }
        _ => (None, false, None, None, false),
    };

    // The password was never checked because the directory did not answer.
    // Say so instead of claiming the credentials are wrong.
    if directory_unreachable && !zitadel_password_verified {
        tracing::error!(
            "login for {} could not be verified: directory service unreachable (Zitadel)",
            login_email
        );
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            serde_json::json!({
                "detail": "Directory service unavailable - the password could not be verified. Please retry."
            })
            .to_string(),
        ));
    }

    // Look up user in XRM contacts for JWT claims
    let mut conn = service.pool().get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB: {e}")))?;

    use crate::schema_ext::xrm_contacts::dsl::{xrm_contacts, email, id, first_name, last_name, branch_id};
    // A bare-username login proves the account, not the address typed into the
    // form. Consult the XRM row (and its branch) only when the directory
    // verified the FULL address; otherwise an attacker could authenticate their
    // own bare login and borrow a victim's contact branch (#GHSA-6rm3).
    let contact_opt = if full_email_verified {
        xrm_contacts
            .filter(email.eq(&login_email))
            .select((id, first_name, last_name, email, branch_id))
            .first::<(Uuid, Option<String>, Option<String>, Option<String>, Uuid)>(&mut conn)
            .optional()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Query: {e}")))?
    } else {
        None
    };

    // Generate JWT (HMAC-SHA256 with configured secret)
    let exp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_else(|_| std::time::Duration::default())
        .as_secs()
        + LOGIN_TOKEN_TTL_SECS;

    let header = base64_url_encode(b"{\"alg\":\"HS256\",\"typ\":\"JWT\"}");
    // Auth gate: a token is only issued after password verification.
    // 1) Zitadel v2 session check succeeded (sessionId), or
    // 2) dev-only bootstrap admin (admin-credentials.json, present only in dev).
    // NEVER fall back to an unverified XRM contact row.
    let sub = zitadel_user_id
        .clone()
        .map(|zid| {
            let subject_email = if full_email_verified {
                login_email.as_str()
            } else {
                ""
            };
            resolve_login_subject(&mut conn, &zid, subject_email)
        })
        .or_else(|| {
            if !zitadel_password_verified {
                return None;
            }
            resolve_subject_without_directory_id(
                &mut conn,
                &login_email,
                full_email_verified,
            )
        })
        .or_else(|| lookup_admin_credentials_user_id(&login_email, &body.password))
        .ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                serde_json::json!({ "detail": "Invalid credentials" }).to_string(),
            )
        })?;

    // OIDC relying parties (issue #2992): finalize the authorization request
    // with the session that was just created by the password check. The
    // session token is used only in-process and is never sent to the browser.
    if let Some(auth_request) = body.auth_request.as_deref() {
        if !valid_auth_request(auth_request) {
            return Err((StatusCode::BAD_REQUEST, "Invalid auth request".to_string()));
        }
        let directory_url = service.config.directory_api_url.as_deref().ok_or_else(|| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Directory service unavailable".to_string(),
            )
        })?;
        let directory_token = effective_directory_token.as_deref().ok_or_else(|| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Directory service unavailable".to_string(),
            )
        })?;
        let (session_id, session_token) = match (zitadel_session_id, zitadel_session_token) {
            // Do not name these bindings `id`/`token`: `botcloud::api::*` also
            // imports the Diesel `id` column unit struct, which shadows them.
            (Some(sid), Some(stoken)) => (sid, stoken),
            _ => {
                return Err((
                    StatusCode::UNAUTHORIZED,
                    "OIDC session unavailable after password check".to_string(),
                ))
            }
        };
        let external_domain = service.config.directory_external_domain.as_deref();
        let redirect = create_callback_url(
            directory_url,
            directory_token,
            external_domain,
            auth_request,
            &session_id,
            &session_token,
        )
        .await?;
        return Ok(Json(serde_json::json!({
            "status": "oidc_redirect",
            "redirect": redirect,
        }))
        .into_response());
    }

    // Mint verified tenant scope claims (issue #736): the branch comes from
    // the XRM contact owned by the authenticated identity — never from the
    // client. When the user has no XRM contact row, fall back to their org
    // membership binding (users → user_organizations → branches) so suite
    // apps scope to the caller's own workspace (issue #808 fix: prod admin
    // without a xrm_contacts row got nil-branch scoping → empty grids).
    // The org owning the branch is resolved from the branches table.
    // Tenant scope comes from the verified subject, never from the typed
    // address: a bare-username login must not borrow a victim contact's branch.
    // The XRM contact row is already gated by `full_email_verified`, and the
    // address-keyed binding is only consulted when the FULL address was proven.
    let branch_scope: Option<Uuid> = branch_for_subject(&mut conn, &sub)
        .or_else(|| contact_opt.as_ref().map(|(_, _, _, _, br)| *br))
        .or_else(|| {
            if full_email_verified {
                resolve_branch_from_user_binding(&mut conn, &login_email)
            } else {
                None
            }
        });
    let org_scope: Option<Uuid> = branch_scope.and_then(|b| {
        #[derive(diesel::QueryableByName)]
        struct OrgRow {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            org_id: Uuid,
        }
        diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
            .bind::<diesel::sql_types::Uuid, _>(b)
            .get_result::<OrgRow>(&mut conn)
            .optional()
            .ok()
            .flatten()
            .map(|r| r.org_id)
    });

    // #2631 — every minted token needs a jti so logout can address it in the
    // shared revocation blacklist. UUIDv4 is URL/base64-safe and opaque.
    let jti = botsecurity_auth::jwt::revocation::generate_jti();

    // Claims are serialized, never interpolated: `sub`, `email` and the tenant
    // scope are the only authority the verifier reads, so a value containing
    // JSON syntax must not be able to add or replace members (GHSA-6rm3).
    // The email claim comes from the verified subject when a users row exists;
    // otherwise the strictly normalized login address is used.
    let claim_email = canonical_email_for_subject(&mut conn, &sub)
        .or_else(|| full_email_verified.then(|| login_email.clone()))
        .unwrap_or_else(|| {
            format!(
                "{}@anonymous.local",
                login_email.split('@').next().unwrap_or("user")
            )
        });
    let mut claims = serde_json::Map::new();
    claims.insert("sub".to_string(), serde_json::Value::String(sub.clone()));
    claims.insert("email".to_string(), serde_json::Value::String(claim_email.clone()));
    claims.insert("exp".to_string(), serde_json::Value::from(exp));
    claims.insert("jti".to_string(), serde_json::Value::String(jti.clone()));
    if let (Some(org_id), Some(branch)) = (org_scope, branch_scope) {
        // The caller's workspace bucket travels in the JWT so the suite shell
        // (Drive in particular) lands in the caller's own org layout instead of
        // probing garbage: `{branch_slug}.gborg` is the org workspace bucket the
        // drive monitor materializes for the branch
        // (`beiner.gborg/beiner.gbai/...`).
        claims.insert("org_id".to_string(), serde_json::Value::String(org_id.to_string()));
        claims.insert("branch_id".to_string(), serde_json::Value::String(branch.to_string()));
        if let Some(bucket) = branch_bucket_claim(&mut conn, branch) {
            claims.insert("bucket".to_string(), serde_json::Value::String(bucket));
        }
    }
    let payload_body = serde_json::Value::Object(claims).to_string();
    let payload = base64_url_encode(payload_body.as_bytes());
    let token = jwt_sign(&header, &payload, service.config.jwt_secret.as_bytes())
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    // #3622/#3623 — never log any part of the signing secret, not even a
    // "fingerprint": eight bytes of an HMAC key are still secret material.
    tracing::info!("cloud login minted JWT for {claim_email}");
    let (user_name, found) = if let Some((_, fn_, ln_, _, _)) = &contact_opt {
        let n = [fn_.as_deref().unwrap_or(""), ln_.as_deref().unwrap_or("")]
            .iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" ");
        (if n.is_empty() { claim_email.split('@').next().unwrap_or("User").to_string() } else { n }, true)
    } else {
        (claim_email.split('@').next().unwrap_or("User").to_string(), false)
    };

    // Cache the session so /api/auth/me resolves the bearer token to a real
    // user (signup already stores it; login must too — otherwise the suite
    // treats freshly logged-in users as anonymous, issue #808 report).
    // Persist to login_sessions so the session survives botserver restarts
    // (same durability the suite-sso hop provides).
    // The session carries the caller's workspace bucket, so /api/auth/me can
    // hand the suite its own org layout (Drive's discoverBuckets short-circuits
    // on it — with it null the UI probed wrong buckets and hung on loading).
    let session_bucket: Option<String> =
        branch_scope.and_then(|b| branch_bucket_claim(&mut conn, b));
    {
        use botcoredirectory::auth_routes::{SESSION_CACHE, persist_session};
        let mut cache = SESSION_CACHE.write().await;
        let session_user = botcoredirectory::auth_routes::SessionUserData {
            user_id: sub.clone(),
            email: claim_email.clone(),
            username: claim_email.split('@').next().unwrap_or("user").to_string(),
            first_name: contact_opt.as_ref().and_then(|(_, fn_, _, _, _)| fn_.clone()),
            last_name: contact_opt.as_ref().and_then(|(_, _, ln_, _, _)| ln_.clone()),
            display_name: Some(user_name.clone()),
            organization_id: org_scope.map(|o| o.to_string()),
            roles: resolve_rbac_roles(&mut conn, &sub),
            bucket: session_bucket,
            created_at: chrono::Utc::now().timestamp(),
        };
        cache.insert(token.clone(), session_user.clone());
        persist_session(&token, &session_user);
    }
    // Completing verification on another browser reconciles this attempt
    // (#4230); pending setup withholds the workspace landing URL.
    Ok(complete_login_response(
        &token, &headers, &service, &mut conn, &login_email,
        zitadel_user_id.as_deref().or(Some(sub.as_str())), full_email_verified,
        &claim_email, &user_name, !found, branch_scope,
    ))
}
