use super::*;

/// GET /api/bots/:bot_id/integrations/oauth/:provider/callback
///
/// Provider browser redirect carrying no JWT. Authenticity comes from the
/// HMAC-signed state issued by [`start`]; the exchanged access token is
/// stored strictly in Vault and an active connection row is created.
pub async fn callback(
    State(state): State<Arc<IntegrationState>>,
    Path((bot_id, provider)): Path<(String, String)>,
    Query(query): Query<CallbackQuery>,
) -> Result<Response, ResponseError> {
    callback_inner(state, Some(bot_id), provider, query).await
}

/// GET /api/integrations/oauth/:provider/callback — the stable redirect URI.
///
/// The bot id lives inside the HMAC-signed state, so one URI can serve every
/// bot in the deployment. That is what makes a single OAuth app registration
/// enough: Google/Microsoft require exact redirect URIs (no wildcards), and a
/// per-bot URI would force an operator to register one per bot.
pub async fn callback_stable(
    State(state): State<Arc<IntegrationState>>,
    Path(provider): Path<String>,
    Query(query): Query<CallbackQuery>,
) -> Result<Response, ResponseError> {
    callback_inner(state, None, provider, query).await
}

async fn callback_inner(
    state: Arc<IntegrationState>,
    path_bot_id: Option<String>,
    provider: String,
    query: CallbackQuery,
) -> Result<Response, ResponseError> {
    let signed = query.state.ok_or_else(|| {
        error_response(
            StatusCode::BAD_REQUEST,
            IntegrationError::Validation("missing state".to_string()),
        )
    })?;
    let (encoded, signature) = signed.rsplit_once('.').ok_or_else(|| {
        error_response(
            StatusCode::BAD_REQUEST,
            IntegrationError::Validation("malformed state".to_string()),
        )
    })?;
    let expected = sign(encoded, &signing_key()?)?;
    // #3624 — the state signature is an HMAC; `!=` short-circuits on the
    // first differing byte and leaks the expected prefix through timing.
    if !botsecurity_core::constant_time::eq_str(&expected, signature) {
        return Err(error_response(
            StatusCode::UNAUTHORIZED,
            IntegrationError::Validation("state signature mismatch".to_string()),
        ));
    }
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|_| {
            error_response(
                StatusCode::BAD_REQUEST,
                IntegrationError::Validation("malformed state payload".to_string()),
            )
        })?;
    let payload: Value = serde_json::from_slice(&raw).map_err(|_| {
        error_response(
            StatusCode::BAD_REQUEST,
            IntegrationError::Validation("malformed state payload".to_string()),
        )
    })?;
    let age = chrono::Utc::now().timestamp()
        - payload.get("t").and_then(Value::as_i64).unwrap_or(i64::MAX);
    if !(0..=STATE_MAX_AGE_SECS).contains(&age) {
        return Err(error_response(
            StatusCode::UNAUTHORIZED,
            IntegrationError::Validation("state expired".to_string()),
        ));
    }
    if payload.get("p").and_then(Value::as_str) != Some(provider.as_str()) {
        return Err(error_response(
            StatusCode::UNAUTHORIZED,
            IntegrationError::Validation("state provider mismatch".to_string()),
        ));
    }

    let config = provider_config(&provider).ok_or_else(|| {
        error_response(
            StatusCode::NOT_FOUND,
            IntegrationError::Validation("unknown oauth provider".to_string()),
        )
    })?;

    let user_id =
        Uuid::parse_str(payload.get("u").and_then(Value::as_str).unwrap_or("")).map_err(|_| {
            error_response(
                StatusCode::BAD_REQUEST,
                IntegrationError::Validation("invalid state user".to_string()),
            )
        })?;
    let org_id =
        Uuid::parse_str(payload.get("o").and_then(Value::as_str).unwrap_or("")).map_err(|_| {
            error_response(
                StatusCode::BAD_REQUEST,
                IntegrationError::Validation("invalid state org".to_string()),
            )
        })?;
    let branch_id = Uuid::parse_str(payload.get("br").and_then(Value::as_str).unwrap_or(""))
        .map_err(|_| {
            error_response(
                StatusCode::BAD_REQUEST,
                IntegrationError::Validation("invalid state branch".to_string()),
            )
        })?;
    let bot_uuid = Uuid::parse_str(payload.get("b").and_then(Value::as_str).unwrap_or(""))
        .map_err(|_| {
            error_response(
                StatusCode::BAD_REQUEST,
                IntegrationError::Validation("invalid state bot".to_string()),
            )
        })?;
    let base = payload
        .get("base")
        .and_then(Value::as_str)
        .filter(|value| value.starts_with("https://") || value.starts_with("http://localhost"))
        .ok_or_else(|| {
            error_response(
                StatusCode::UNAUTHORIZED,
                IntegrationError::Validation("invalid state base".to_string()),
            )
        })?
        .to_string();
    let return_to = safe_return_to(payload.get("r").and_then(Value::as_str));

    // A consent screen the operator dismissed must land back on the same
    // catalog with nothing changed: no Vault write, no connection row (#3523).
    if let Some(error) = query.error {
        let outcome = if error.eq_ignore_ascii_case("access_denied") {
            "denied"
        } else {
            "failed"
        };
        log::info!("oauth callback: {provider} returned {outcome} from the consent screen");
        return Ok(redirect_to_catalog(
            &base, &return_to, outcome, &provider, false,
        ));
    }
    let code = query.code.ok_or_else(|| {
        error_response(
            StatusCode::BAD_REQUEST,
            IntegrationError::Validation("missing code".to_string()),
        )
    })?;

    let mut conn = state.pool.get().map_err(|_| {
        error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            IntegrationError::VaultUnavailable,
        )
    })?;
    #[derive(diesel::QueryableByName)]
    struct BotOrgRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch_id: Uuid,
    }
    let row: BotOrgRow = diesel::sql_query(
        "SELECT b.org_id AS org_id, b.branch_id AS branch_id \
         FROM bots b INNER JOIN branches br ON br.id = b.branch_id AND br.is_active = TRUE AND br.org_id = b.org_id \
         WHERE b.id = $1 AND b.is_active = TRUE LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(bot_uuid)
    .get_result(&mut conn)
    .optional()
    .map_err(|_| error_response(StatusCode::UNAUTHORIZED, IntegrationError::UnauthorizedScope))?
    .ok_or_else(|| error_response(StatusCode::UNAUTHORIZED, IntegrationError::UnauthorizedScope))?;
    if row.org_id != org_id || row.branch_id != branch_id {
        return Err(error_response(
            StatusCode::UNAUTHORIZED,
            IntegrationError::UnauthorizedScope,
        ));
    }
    botlog::safe_debug!("oauth callback scope validated for bot {bot_uuid}");
    drop(conn);

    let scope = ConnectionScope {
        user_id,
        org_id,
        branch_id,
        bot_id: bot_uuid,
    };

    let (client, vault_path) = load_client_or_managed(&state, &scope, &provider)
        .await
        .map_err(|_| {
            error_response(
                StatusCode::PRECONDITION_FAILED,
                IntegrationError::Validation(format!(
                    "no OAuth client registered for {provider}; see integrations/oauth/{provider}"
                )),
            )
        })?;
    log::info!("oauth callback: provider {provider} client loaded from {vault_path}");
    let client_id = client
        .get("client_id")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            error_response(
                StatusCode::PRECONDITION_FAILED,
                IntegrationError::Validation("client_id missing".to_string()),
            )
        })?
        .to_string();
    // A public client (desktop / loopback install) may legitimately have no
    // secret; providers that need confidential-client auth still require one.
    let client_secret = client
        .get("client_secret")
        .and_then(Value::as_str)
        .map(str::to_string);
    if config.basic_client_auth && client_secret.as_deref().unwrap_or("").is_empty() {
        return Err(error_response(
            StatusCode::PRECONDITION_FAILED,
            IntegrationError::Validation("client_secret missing".to_string()),
        ));
    }
    let redirect_uri = match path_bot_id.as_deref() {
        Some(bot_id) if !bot_id.is_empty() => {
            format!("{base}/api/bots/{bot_id}/integrations/oauth/{provider}/callback")
        }
        _ => format!("{base}/api/integrations/oauth/{provider}/callback"),
    };

    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|_| {
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                IntegrationError::VaultUnavailable,
            )
        })?;
    let mut form: Vec<(&str, String)> = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code.clone()),
        ("client_id", client_id.clone()),
        ("redirect_uri", redirect_uri.clone()),
    ];
    if let Some(secret) = client_secret.as_deref().filter(|s| !s.is_empty()) {
        form.push(("client_secret", secret.to_string()));
    }
    if let Some(verifier) = payload.get("cv").and_then(Value::as_str) {
        if !verifier.is_empty() {
            form.push(("code_verifier", verifier.to_string()));
        }
    }
    // Reddit's token endpoint authenticates the client with Basic auth only
    // and requires a descriptive User-Agent; extra form credentials or PKCE
    // fields are not part of its documented code exchange.
    if provider == "reddit" {
        form.retain(|(key, _)| {
            matches!(*key, "grant_type" | "code" | "redirect_uri")
        });
    }
    let mut outgoing = http.post(config.token_url).form(&form);
    if config.basic_client_auth {
        let secret = client_secret.as_deref().unwrap_or("");
        let basic =
            base64::engine::general_purpose::STANDARD.encode(format!("{client_id}:{secret}"));
        outgoing = outgoing.header(header::AUTHORIZATION, format!("Basic {basic}"));
    }
    if provider == "reddit" {
        outgoing = outgoing.header(
            header::USER_AGENT,
            botchannels::reddit::DEFAULT_USER_AGENT,
        );
    }
    let response = outgoing.send().await.map_err(|error| {
        log::warn!("oauth token exchange failed for {provider}: {error}");
        error_response(StatusCode::BAD_GATEWAY, IntegrationError::VaultUnavailable)
    })?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        log::warn!("oauth token exchange returned {status} for {provider}");
        return Err(error_response(
            StatusCode::BAD_GATEWAY,
            IntegrationError::VaultUnavailable,
        ));
    }
    // Meta answers the code exchange with a token that lives about an hour.
    // Instagram publishing needs a Page or system-user token, and the Page
    // token is derived at call time from a long-lived user token, so upgrade
    // before storing. A failed upgrade keeps the short-lived token.
    let short_lived = body
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or_else(|| error_response(StatusCode::BAD_GATEWAY, IntegrationError::VaultUnavailable))?
        .to_string();
    // Banking consent tokens must never carry write, transfer, payment or
    // mandate scopes. Reject before anything is written to Vault (#4386/#4392).
    let raw_scopes = body.get("scope").cloned().unwrap_or(Value::Null);
    let banking_scopes = match banking_callback::validate_token_scopes(&provider, &raw_scopes, &config) {
        banking_callback::BankingScopes::Rejected => {
            return Ok(redirect_to_catalog(&base, &return_to, "failed", &provider, false));
        }
        banking_callback::BankingScopes::Accepted(scopes) => scopes,
    };
    let banking_environment = banking_callback::environment(&client);
    let granted_scopes = banking_callback::stored_scopes(&raw_scopes, banking_scopes.as_deref());
    let body_expires_in = body.get("expires_in").and_then(Value::as_i64);
    let threads_callback::TokenUpgrade {
        access_token,
        expires_in,
        threads_profile,
        oauth_configuration,
    } = threads_callback::upgrade_oauth_token(
        &http,
        &provider,
        &config,
        &client_id,
        client_secret.as_deref().unwrap_or(""),
        &short_lived,
        body_expires_in,
        &banking_environment,
    )
    .await;
    let refresh_token = body
        .get("refresh_token")
        .and_then(Value::as_str)
        .map(str::to_string);

    // Resume an interrupted setup: if this operator already has an active
    // connection for the provider, refresh that grant instead of creating a
    // second connection (and a second Vault entry) for the same provider.
    let existing = {
        let mut conn = state.pool.get().map_err(|_| {
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                IntegrationError::VaultUnavailable,
            )
        })?;
        repository::find_active_owned_by_provider(&mut conn, &scope, &provider)
            .map_err(|error| error_response(StatusCode::INTERNAL_SERVER_ERROR, error))?
    };
    let connection_id = existing.unwrap_or_else(Uuid::now_v7);
    let expires_at = expires_in.and_then(|seconds| {
        chrono::Duration::try_seconds(seconds).map(|duration| chrono::Utc::now() + duration)
    });
    let mut envelope = json!({ "token": access_token });
    if let Some(refresh) = &refresh_token {
        envelope["refresh_token"] = Value::String(refresh.clone());
    }
    let stored_path = state
        .vault
        .store(&scope, connection_id, &envelope)
        .await
        .map_err(|_| {
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                IntegrationError::VaultUnavailable,
            )
        })?;

    let mut conn = state.pool.get().map_err(|_| {
        error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            IntegrationError::VaultUnavailable,
        )
    })?;
    let resumed = existing.is_some();
    if resumed {
        let updated = repository::update_oauth_grant(
            &mut conn,
            &scope,
            connection_id,
            &granted_scopes,
            expires_at,
        )
        .map_err(|error| error_response(StatusCode::INTERNAL_SERVER_ERROR, error))?;
        if !updated {
            return Err(error_response(
                StatusCode::NOT_FOUND,
                IntegrationError::NotFound,
            ));
        }
        if let Some(profile) = threads_profile.as_ref() {
            profile
                .store_on_connection(&mut conn, &scope, connection_id)
                .map_err(|error| error_response(StatusCode::INTERNAL_SERVER_ERROR, error))?;
        }
    } else {
        repository::insert(
            &mut conn,
            &scope,
            &repository::NewConnectionInsert {
                connection_id,
                provider_slug: &provider,
                display_name: &format!("{provider} via oauth"),
                auth_kind: "oauth2",
                vault_path: &stored_path,
                granted_scopes: &granted_scopes,
                visibility: "private",
                configuration: &oauth_configuration,
                expires_at,
            },
        )
        .map_err(|error| {
            log::error!("oauth connection insert failed for {provider}: {error:?}");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                IntegrationError::VaultUnavailable,
            )
        })?;
    }
    if let Some(scopes) = &banking_scopes {
        banking_callback::record_pending_consent(
            &mut conn, &scope, connection_id, &provider, scopes,
            &banking_environment, chrono::Utc::now().timestamp(),
        );
    }
    let event = repository::NewConnectionEvent {
        connection_id: Some(connection_id),
        actor_user_id: user_id,
        event_type: if resumed {
            "connection.resumed"
        } else {
            "connect"
        },
        outcome: "success",
        risk_level: "medium",
        metadata: &json!({"method": "oauth2"}),
    };
    repository::record_event(&mut conn, &scope, &event).ok();
    drop(conn);

    Ok(redirect_to_catalog(
        &base,
        &return_to,
        "connected",
        &provider,
        resumed,
    ))
}

/// Return to the catalog with a sanitized outcome. The query carries a status
/// token and the provider slug only — never the code, state or token (#3523).
fn redirect_to_catalog(
    base: &str,
    return_to: &str,
    outcome: &str,
    provider: &str,
    resumed: bool,
) -> Response {
    let separator = if return_to.contains('?') { '&' } else { '?' };
    let mut target = format!(
        "{base}{return_to}{separator}integration={}&oauth_provider={}",
        urlencoding::encode(outcome),
        urlencoding::encode(provider)
    );
    if resumed { target.push_str("&resumed=1"); }
    Redirect::to(&target).into_response()
}
#[cfg(test)]
#[path = "callback_tests.rs"]
mod tests;
