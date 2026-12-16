use super::*;
use axum::http::HeaderMap;
use axum::response::Response;

pub(super) mod local_admin;
mod resolve_organization;
mod resolve_role;
mod session_cookie;

use resolve_organization::resolve_login_organization;
use resolve_role::resolve_login_roles;
use session_cookie::login_response_with_cookie;

pub async fn login(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<LoginRequest>,
) -> Result<Response, (StatusCode, Json<ErrorResponse>)> {
    info!("Login attempt for: {}", req.email);

    // Desktop edition: the wizard's administrator record is the account of
    // record, checked first so the session identity never depends on whether
    // the directory happens to accept the same password.
    if is_desktop_edition() {
        if let Some(response) = local_admin_login(&state, &req.email, &req.password).await {
            return Ok(login_response_with_cookie(response, &headers));
        }
    }

    let auth_service = state
        .auth_service
        .as_ref()
        .ok_or_else(|| without_directory_refusal(is_desktop_edition()))?
        .lock()
        .await;

    let http_client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| {
            log::error!("Failed to create HTTP client: {}", e);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    error: "Internal server error".to_string(),
                    details: None,
                }),
            )
        })?;

    let admin_token = resolve_admin_token(&http_client, &*auth_service).await;

    // If we have an admin token, try Zitadel sessions API first
    if let Some(ref admin_token) = admin_token {
        // Zitadel matches `loginName` against a user's login names, which are
        // the username and its org-domain forms. When a demo/user account was
        // created with a bare username (e.g. `sample`), sending the full email
        // (`sample@example.com`) fails. Try the full email first, then fall
        // back to the username prefix.
        let username = req
            .email
            .split('@')
            .next()
            .unwrap_or(&req.email)
            .to_string();
        let login_names = [req.email.clone(), username];

        let mut session_response: Option<reqwest::Response> = None;
        let mut session_error: Option<String> = None;
        // Set when the address was resolved to a user id before the password
        // check (the email fallback below), so the id does not have to be
        // recovered from the session afterwards.
        let mut resolved_user_id: Option<String> = None;

        for login_name in &login_names {
            let session_url = format!("{}/v2/sessions", auth_service.api_url());
            let session_body = serde_json::json!({
                "checks": {
                    "user": {
                        "loginName": login_name
                    },
                    "password": {
                        "password": req.password
                    }
                }
            });

            match http_client
                .post(&session_url)
                .bearer_auth(admin_token)
                .json(&session_body)
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    session_response = Some(resp);
                    break;
                }
                Ok(resp) => {
                    let status = resp.status();
                    let err = match resp.text().await {
                        Ok(t) => t,
                        Err(e) => {
                            log::warn!("Zitadel sessions error body unreadable: {:?}", e);
                            String::new()
                        }
                    };
                    botlog::safe_warn!(
                        "Zitadel sessions API returned {} for loginName '{}': {}",
                        status,
                        login_name,
                        err
                    );
                    session_error = Some(format!("{status} {err}"));
                }
                Err(e) => {
                    botlog::safe_warn!(
                        "Zitadel sessions API request failed for loginName '{}': {}",
                        login_name,
                        e
                    );
                    session_error = Some(e.to_string());
                }
            }
        }

        // Last resort before failing: the form collects an email, but Zitadel
        // only accepts login names — an account created with a bare username
        // (e.g. `contato`) is unreachable by its address. Resolve the email to
        // a user id and retry the password check against that id.
        if session_response.is_none() {
            if let Some(user_id) = resolve_user_id_by_email(
                &http_client,
                &*auth_service,
                admin_token.as_str(),
                &req.email,
            )
            .await
            {
                let session_url = format!("{}/v2/sessions", auth_service.api_url());
                let session_body = serde_json::json!({
                    "checks": {
                        "user": {
                            "userId": user_id
                        },
                        "password": {
                            "password": req.password
                        }
                    }
                });

                match http_client
                    .post(&session_url)
                    .bearer_auth(admin_token)
                    .json(&session_body)
                    .send()
                    .await
                {
                    Ok(resp) if resp.status().is_success() => {
                        info!("Session created for '{}' via resolved user id", req.email);
                        resolved_user_id = Some(user_id.clone());
                        session_response = Some(resp);
                    }
                    Ok(resp) => {
                        let status = resp.status();
                        let err = match resp.text().await {
                            Ok(t) => t,
                            Err(e) => {
                                log::warn!("Zitadel sessions error body unreadable: {:?}", e);
                                String::new()
                            }
                        };
                        log::warn!(
                            "Zitadel sessions API returned {} for the user resolved from '{}': {}",
                            status,
                            req.email,
                            err
                        );
                        session_error = Some(format!("{status} {err}"));
                    }
                    Err(e) => {
                        log::warn!(
                            "Zitadel sessions API request failed for the user resolved from '{}': {}",
                            req.email,
                            e
                        );
                        session_error = Some(e.to_string());
                    }
                }
            }
        }

        if let Some(resp) = session_response {
            let session_data: serde_json::Value = resp.json().await.map_err(|e| {
                log::error!("Failed to parse session response: {}", e);
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ErrorResponse {
                        error: "Invalid response from authentication server".to_string(),
                        details: None,
                    }),
                )
            })?;

            let session_id = session_data
                .get("sessionId")
                .and_then(|s| s.as_str())
                .map(String::from);

            let session_token = session_data
                .get("sessionToken")
                .and_then(|s| s.as_str())
                .map(String::from);

            // Zitadel returns only a sessionId/sessionToken when the session
            // is created; `factors` (and therefore the user id) appear once the
            // session is resolved. Requiring them here rejected every valid
            // login with "No user ID in session response". Use, in order: the
            // id from the email resolution, factors if the API included them,
            // then a follow-up session read (the id is `factors.user.id`, not
            // `userId`).
            let user_id_str = match resolved_user_id.take() {
                Some(id) => id,
                None => {
                    let from_factors = session_data
                        .get("factors")
                        .and_then(|f| f.get("user"))
                        .and_then(|u| u.get("id").or_else(|| u.get("userId")))
                        .and_then(|v| v.as_str())
                        .map(String::from);

                    match from_factors {
                        Some(id) => id,
                        None => {
                            let resolved = match session_id.as_deref() {
                                Some(id) => {
                                    resolve_session_user_id(
                                        &http_client,
                                        &auth_service.api_url(),
                                        admin_token,
                                        id,
                                    )
                                    .await
                                }
                                None => None,
                            };

                            resolved.ok_or_else(|| {
                                log::error!(
                                    "Could not resolve the user id for a valid session ({}): {}",
                                    req.email,
                                    session_data
                                );
                                (
                                    StatusCode::UNAUTHORIZED,
                                    Json(ErrorResponse {
                                        error: "Invalid email or password".to_string(),
                                        details: None,
                                    }),
                                )
                            })?
                        }
                    }
                }
            };

            // #3154 — a deactivated account must not receive a session. The
            // identity provider refuses its password, but a directory that is
            // reachable while the GB row was disabled (or an account
            // deactivated through the suite API) would otherwise still log in.
            // `None` (no local row / database unavailable) keeps the previous
            // behaviour: the directory's verdict stands.
            if matches!(
                resolve_role::db_user_is_active(&state, &user_id_str, &req.email),
                Some(false)
            ) {
                warn!(
                    "Login refused for {}: the account is deactivated in GB",
                    req.email
                );
                return Err((
                    StatusCode::FORBIDDEN,
                    Json(ErrorResponse {
                        error: "This account is deactivated. Contact your administrator."
                            .to_string(),
                        details: None,
                    }),
                ));
            }

            let api_token = format!(
                "gb_{}_{}",
                uuid::Uuid::new_v4(),
                chrono::Utc::now().timestamp()
            );

            // #2808 — roles come from the database, never from a constant.
            // Every Zitadel-authenticated user used to become an admin here,
            // which short-circuited the entire RBAC matrix.
            let roles = resolve_login_roles(&state, &user_id_str, &req.email);
            // An opaque `gb_*` suite token has no signed claims, so the session
            // cache is the only place its tenant can live. Cloud SSO sessions
            // already carry the `org_id` claim; a direct directory login must
            // carry the same scope or every org-scoped API falls back to nil.
            let organization_id = resolve_login_organization(&state, &user_id_str, &req.email);
            let session_user = SessionUserData {
                user_id: user_id_str.clone(),
                email: req.email.clone(),
                username: req.email.split('@').next().unwrap_or("user").to_string(),
                first_name: None,
                last_name: None,
                display_name: Some(req.email.split('@').next().unwrap_or("User").to_string()),
                organization_id,
                roles,
                bucket: None,
                created_at: chrono::Utc::now().timestamp(),
            };

            {
                let mut cache = SESSION_CACHE.write().await;
                cache.insert(api_token.clone(), session_user.clone());
                info!("Session cached for user: {}", req.email);
                persist_session(&api_token, &session_user);
            }

            botlog::safe_info!(
                "Login successful for: {} (user_id: {})",
                req.email,
                user_id_str
            );

            return Ok(login_response_with_cookie(
                LoginResponse {
                    success: true,
                    user_id: Some(user_id_str),
                    session_id: session_id.clone(),
                    access_token: Some(api_token),
                    refresh_token: None,
                    expires_in: Some(session_ttl_secs()),
                    requires_2fa: false,
                    session_token,
                    redirect: Some("/".to_string()),
                    message: Some("Login successful".to_string()),
                },
                &headers,
            ));
        } else {
            log::warn!(
                "Zitadel sessions API failed for {}: {} — falling back to local credential check",
                req.email,
                session_error.unwrap_or_else(String::new)
            );
        }
    } else {
        log::info!("No admin token available, falling back to local credential check");
    }

    // Directory could not verify the credentials. Desktop/single-user installs
    // keep the wizard-created administrator in `admin-credentials.json`; accept
    // that account here so login and logout work without a cloud identity
    // provider, exactly like the wizard's auto-login did.
    if let Some(user_id) = local_admin::local_admin_user_id(&req.email, &req.password) {
        local_admin::persist_local_admin(&state, &user_id, &req.email);
        let api_token = format!(
            "gb_{}_{}",
            uuid::Uuid::new_v4(),
            chrono::Utc::now().timestamp()
        );
        let session_user = SessionUserData {
            user_id: user_id.clone(),
            email: req.email.clone(),
            username: req.email.split('@').next().unwrap_or("admin").to_string(),
            first_name: None,
            last_name: None,
            display_name: Some(req.email.split('@').next().unwrap_or("Admin").to_string()),
            // Same rule as the directory path: only an unambiguous membership
            // is adopted, so a local administrator bound to one org keeps its
            // tenant scope instead of silently falling back to nil.
            organization_id: resolve_login_organization(&state, &user_id, &req.email),
            roles: vec!["admin".to_string()],
            bucket: None,
            created_at: chrono::Utc::now().timestamp(),
        };
        {
            let mut cache = SESSION_CACHE.write().await;
            cache.insert(api_token.clone(), session_user.clone());
            persist_session(&api_token, &session_user);
        }
        botlog::safe_info!(
            "Local administrator login for: {} (user_id: {})",
            req.email,
            user_id
        );
        return Ok(login_response_with_cookie(
            LoginResponse {
                success: true,
                user_id: Some(user_id),
                session_id: None,
                access_token: Some(api_token),
                refresh_token: None,
                expires_in: Some(session_ttl_secs()),
                requires_2fa: false,
                session_token: None,
                redirect: Some("/".to_string()),
                message: Some("Login successful".to_string()),
            },
            &headers,
        ));
    }

    // Zitadel sessions API failed — no fallback; Zitadel is the only auth provider
    log::error!("Zitadel authentication failed for: {}", req.email);
    Err((
        StatusCode::UNAUTHORIZED,
        Json(ErrorResponse {
            error: "Invalid email or password".to_string(),
            details: None,
        }),
    ))
}

/// The answer when no directory service is configured. On the desktop the
/// local administrator was already checked, so the credentials are simply
/// wrong (401); elsewhere a missing directory is a server fault (500).
fn without_directory_refusal(desktop: bool) -> (StatusCode, Json<ErrorResponse>) {
    if desktop {
        (
            StatusCode::UNAUTHORIZED,
            Json(ErrorResponse {
                error: "Invalid email or password".to_string(),
                details: None,
            }),
        )
    } else {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: "No auth service".to_string(),
                details: None,
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_password_without_a_directory_is_401_on_the_desktop() {
        let (status, Json(body)) = without_directory_refusal(true);
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body.error, "Invalid email or password");
        let (status, _) = without_directory_refusal(false);
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    }
}
