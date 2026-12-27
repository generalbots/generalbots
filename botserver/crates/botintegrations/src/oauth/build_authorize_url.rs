use super::*;

/// GET /api/bots/:bot_id/integrations/oauth/:provider/start
///
/// Redirects the caller to the provider consent screen. Client credentials
/// load strictly from the branch-scoped Vault path; the signed state carries
/// the tenant scope and expires after a short window.
/// Builds the provider consent URL. Pure so the provider-specific extras
/// (Google's offline access, scopes) are unit-testable without a network or a
/// Vault entry.
pub(crate) fn build_authorize_url(
    config: &super::OAuthProviderConfig,
    client_id: &str,
    redirect_uri: &str,
    encoded_state: &str,
    signature: &str,
    provider: &str,
    code_challenge: &str,
) -> String {
    let mut url = format!(
        "{}?client_id={}&response_type=code&redirect_uri={}&state={}.{}",
        config.authorize_url,
        urlencode(client_id),
        urlencode(redirect_uri),
        urlencode(encoded_state),
        urlencode(signature),
    );
    if !config.scopes.is_empty() {
        url.push_str("&scope=");
        url.push_str(&urlencode(config.scopes));
    }
    // Reddit only issues a refresh token when the consent explicitly asks for
    // a permanent grant; the token endpoint requires Basic client auth.
    if provider == "reddit" {
        url.push_str("&duration=permanent");
    }
    if !code_challenge.is_empty() {
        url.push_str("&code_challenge=");
        url.push_str(&urlencode(code_challenge));
        url.push_str("&code_challenge_method=S256");
    }
    // Google only returns a refresh token when the consent explicitly asks for
    // offline access; without it the connection dies when the 1-hour access
    // token expires. Microsoft signals it through the offline_access scope.
    if matches!(
        provider,
        "gmail"
            | "drive"
            | "calendar"
            | "google_photos"
            | "google_forms"
            | "google_cloud"
            | "google_workspace_admin"
            | "google_business_profile"
            | "youtube"
    ) {
        url.push_str("&access_type=offline&prompt=consent");
    }
    url
}

pub async fn start(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, provider)): Path<(String, String)>,
    headers: axum::http::HeaderMap,
    Query(query): Query<StartQuery>,
) -> Result<Response, ResponseError> {
    // These two are connected centrally (Drive -> External) and their actions
    // read that shared connection. A per-bot credential here would be a second
    // token store for the same account, silently out of sync with the one the
    // Drive app browses.
    if crate::external_mirror::is_mirrored(&provider) {
        return Err(error_response(StatusCode::CONFLICT, IntegrationError::Validation(
            format!("{provider} is connected from Drive -> External and shared with every bot in this branch")
        )));
    }
    let config = provider_config(&provider).ok_or_else(|| {
        error_response(
            StatusCode::NOT_FOUND,
            IntegrationError::Validation("unknown oauth provider".to_string()),
        )
    })?;
    let uuid = parse_uuid(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, uuid)
        .map_err(|error| error_response(StatusCode::FORBIDDEN, error))?;

    // The OAuth client is resolved bot → branch → platform, so an operator
    // registers the provider app once and every user just clicks Connect. A
    // desktop build may instead carry a managed public client id, which is
    // used only when no deployment-specific registration exists.
    let (client_config, vault_path) = load_client_or_managed(&state, &scope, &provider)
        .await
        .map_err(|_| {
            log::warn!("oauth start: no client configuration for provider {provider}");
            error_response(
                StatusCode::PRECONDITION_FAILED,
                IntegrationError::Validation(format!(
                    "no OAuth client registered for {provider}. Register it once at                      integrations/oauth/{provider} (client_id, client_secret) and every user                      can connect with their own account. A desktop build can also inject                      a managed public client id (GB_OAUTH_GOOGLE_CLIENT_ID /                      GB_OAUTH_MICROSOFT_CLIENT_ID)."
                )),
            )
        })?;
    log::info!("oauth start: provider {provider} client loaded from {vault_path}");
    let client_id = client_config
        .get("client_id")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            error_response(
                StatusCode::PRECONDITION_FAILED,
                IntegrationError::Validation(
                    "client_id missing from the provider oauth envelope".to_string(),
                ),
            )
        })?;

    let base = request_base(&headers).ok_or_else(|| {
        error_response(
            StatusCode::BAD_REQUEST,
            IntegrationError::Validation("request host missing".to_string()),
        )
    })?;
    if provider.eq_ignore_ascii_case("sendpulse") {
        let return_to = safe_return_to(query.return_to.as_deref());
        return super::sendpulse_connect::connect_client_credentials(
            &state,
            &scope,
            &base,
            &return_to,
            &client_config,
        )
        .await;
    }
    // One stable callback for every bot: the bot id travels inside the
    // signed state, so an operator registers a single redirect URI with the
    // provider (Google/Microsoft do not accept wildcards).
    let redirect_uri = format!("{base}/api/integrations/oauth/{provider}/callback");

    // PKCE: required for public (desktop/loopback) clients and harmless for
    // confidential ones. The verifier rides inside the HMAC-signed state, so a
    // self-hosted install can use a client without a secret.
    let code_verifier = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    let code_challenge = {
        use base64::Engine as _;
        use sha2::{Digest, Sha256};
        let digest = Sha256::digest(code_verifier.as_bytes());
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest)
    };

    let state_payload = json!({
        "cv": code_verifier,
        "u": scope.user_id,
        "o": scope.org_id,
        "br": scope.branch_id,
        "b": scope.bot_id,
        "p": provider,
        "base": base,
        "r": safe_return_to(query.return_to.as_deref()),
        "t": chrono::Utc::now().timestamp(),
    });
    let encoded =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(state_payload.to_string());
    let signature = sign(&encoded, &signing_key()?)?;

    let url = build_authorize_url(
        &config,
        client_id,
        &redirect_uri,
        &encoded,
        &signature,
        &provider,
        &code_challenge,
    );
    Ok(Redirect::to(&url).into_response())
}

#[cfg(test)]
mod authorize_url_tests {
    use super::{build_authorize_url, provider_config};

    fn url_for(provider: &str) -> String {
        let config = provider_config(provider).expect("provider config");
        build_authorize_url(
            &config,
            "client-123",
            "https://bot.example/api/integrations/oauth/x/callback",
            "state-blob",
            "sig",
            provider,
            "challenge-abc",
        )
    }

    #[test]
    fn gmail_consent_asks_for_offline_access_and_the_read_scope() {
        let url = url_for("gmail");
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        assert!(url.contains("client_id=client-123"));
        assert!(url.contains("redirect_uri=https%3A%2F%2Fbot.example"));
        assert!(url.contains("gmail.readonly"));
        assert!(url.contains("access_type=offline"));
        assert!(url.contains("code_challenge=challenge-abc"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("prompt=consent"));
    }

    #[test]
    fn onedrive_uses_microsoft_and_offline_scope() {
        let url = url_for("onedrive");
        assert!(url.starts_with("https://login.microsoftonline.com/common/oauth2/v2.0/authorize"));
        assert!(url.contains("graph.microsoft.com"));
        assert!(url.contains("offline_access"));
    }

    #[test]
    fn other_providers_do_not_get_google_offline_params() {
        let url = url_for("hubspot");
        assert!(!url.contains("access_type=offline"));
    }
}

#[derive(Deserialize)]
pub struct ClientSetupBody {
    pub client_id: String,
    #[serde(default)]
    pub client_secret: Option<String>,
}

/// POST /api/bots/:bot_id/integrations/oauth/:provider/client
///
/// Stores the provider's OAuth client for the caller's branch, so a
/// self-hosted operator configures the app once from the UI instead of using
/// the Vault CLI. The secret is written to Vault and never returned.
pub async fn save_client(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, provider)): Path<(String, String)>,
    Json(body): Json<ClientSetupBody>,
) -> Result<Json<Value>, ResponseError> {
    let bot_uuid = parse_uuid(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)
        .map_err(|error| error_response(StatusCode::FORBIDDEN, error))?;
    if provider_config(&provider).is_none() {
        return Err(error_response(
            StatusCode::NOT_FOUND,
            IntegrationError::Validation(format!("unknown oauth provider: {provider}")),
        ));
    }
    if body.client_id.trim().is_empty() {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            IntegrationError::Validation("client_id is required".to_string()),
        ));
    }
    let path = state
        .vault
        .put_provider_client(
            scope.org_id,
            scope.branch_id,
            &provider,
            &body.client_id,
            body.client_secret.as_deref(),
        )
        .await
        .map_err(|error| ResponseError::new(error.into_response()))?;
    log::info!("oauth client for {provider} stored at {path}");
    Ok(Json(serde_json::json!({
        "success": true,
        "provider": provider,
        "stored_at": path,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(slug: &str) -> OAuthProviderConfig {
        provider_config(slug).expect("provider is configured")
    }

    fn url(slug: &str, client_id: &str, code_challenge: &str) -> String {
        build_authorize_url(
            &config(slug),
            client_id,
            "http://localhost:5000/callback",
            "encoded",
            "sig",
            slug,
            code_challenge,
        )
    }

    #[test]
    fn the_base_url_always_carries_the_code_flow_parameters() {
        let built = url("hubspot", "cid", "");
        assert!(built.starts_with("https://app.hubspot.com/oauth/authorize?"));
        assert!(built.contains("client_id=cid"));
        assert!(built.contains("response_type=code"));
        assert!(built.contains("redirect_uri=http%3A%2F%2Flocalhost%3A5000%2Fcallback"));
        assert!(built.contains("state=encoded.sig"));
    }

    #[test]
    fn state_and_signature_are_joined_by_exactly_one_dot() {
        let built = url("hubspot", "cid", "");
        let state = built
            .split("state=")
            .nth(1)
            .and_then(|rest| rest.split('&').next())
            .expect("state present");
        assert_eq!(state, "encoded.sig");
        assert_eq!(state.matches('.').count(), 1);
    }

    #[test]
    fn an_empty_scope_list_emits_no_scope_parameter() {
        // Intercom declares no scopes; `scope=` with an empty value is rejected
        // by some providers.
        assert!(!url("intercom", "cid", "").contains("scope="));
    }

    #[test]
    fn declared_scopes_are_encoded_into_one_parameter() {
        let built = url("hubspot", "cid", "");
        assert!(built.contains("scope=crm.objects.contacts.write%20crm.objects.deals.read"));
    }

    #[test]
    fn pkce_is_emitted_only_when_a_challenge_is_supplied() {
        let without = url("hubspot", "cid", "");
        assert!(!without.contains("code_challenge"));

        let with = url("hubspot", "cid", "challenge+value/=");
        assert!(with.contains("code_challenge=challenge%2Bvalue%2F%3D"));
        assert!(with.contains("code_challenge_method=S256"));
    }

    #[test]
    fn google_slugs_request_offline_access() {
        let built = url("gmail", "cid", "");
        assert!(built.contains("access_type=offline"));
        assert!(built.contains("prompt=consent"));
    }

    #[test]
    fn non_google_slugs_do_not_request_offline_access() {
        let built = url("hubspot", "cid", "");
        assert!(!built.contains("access_type=offline"));
        assert!(!built.contains("prompt=consent"));
    }

    #[test]
    fn social_publishing_providers_carry_scopes_and_youtube_offline_access() {
        let youtube = config("youtube");
        assert!(youtube.scopes.contains("youtube.upload"));
        let youtube_url = url("youtube", "cid", "");
        assert!(youtube_url.contains("access_type=offline"));
        assert!(config("tiktok").scopes.contains("video.publish"));
        let pinterest = config("pinterest");
        assert!(pinterest.scopes.contains("pins:write"));
        assert!(pinterest.basic_client_auth);
    }

    #[test]
    fn a_client_id_with_reserved_characters_is_encoded_once() {
        let built = url("hubspot", "a+b/c=", "");
        assert!(built.contains("client_id=a%2Bb%2Fc%3D"));
        assert!(!built.contains("%252B"), "double-encoded: {built}");
    }

    #[test]
    fn unknown_providers_have_no_configuration() {
        assert!(provider_config("no-such-provider").is_none());
    }
}
