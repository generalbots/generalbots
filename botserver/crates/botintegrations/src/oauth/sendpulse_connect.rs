//! SendPulse OAuth 2.0 client-credentials connection start (#4795).
//!
//! SendPulse does not expose a browser consent screen: the account API
//! settings issue a client ID and client secret that are exchanged at
//! `POST /oauth/authorize` with `grant_type=client_credentials`. The
//! Integrations catalog saves that client pair as app configuration; the
//! Authorize action stores both values in the connection Vault envelope and
//! resumes an existing owned connection instead of creating duplicates.

use super::*;

const PROVIDER: &str = "sendpulse";

fn redirect_to_catalog(base: &str, return_to: &str, outcome: &str, resumed: bool) -> Response {
    let separator = if return_to.contains('?') { '&' } else { '?' };
    let mut target = format!(
        "{base}{return_to}{separator}integration={}&oauth_provider={PROVIDER}",
        urlencoding::encode(outcome)
    );
    if resumed {
        target.push_str("&resumed=1");
    }
    Redirect::to(&target).into_response()
}

pub(crate) async fn connect_client_credentials(
    state: &IntegrationState,
    scope: &ConnectionScope,
    base: &str,
    return_to: &str,
    client: &Value,
) -> Result<Response, ResponseError> {
    let client_id = client
        .get("client_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            error_response(
                StatusCode::PRECONDITION_FAILED,
                IntegrationError::Validation(
                    "client_id missing from the provider oauth envelope".to_string(),
                ),
            )
        })?;
    let client_secret = client
        .get("client_secret")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            error_response(
                StatusCode::PRECONDITION_FAILED,
                IntegrationError::Validation(
                    "client_secret missing from the provider oauth envelope".to_string(),
                ),
            )
        })?;

    let existing = {
        let mut conn = state.pool.get().map_err(|_| {
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                IntegrationError::VaultUnavailable,
            )
        })?;
        repository::find_active_owned_by_provider(&mut conn, scope, PROVIDER)
            .map_err(|error| error_response(StatusCode::INTERNAL_SERVER_ERROR, error))?
    };
    let connection_id = existing.unwrap_or_else(Uuid::now_v7);
    let envelope = json!({
        "client_id": client_id,
        "client_secret": client_secret,
    });
    let stored_path = state
        .vault
        .store(scope, connection_id, &envelope)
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
    let empty_scopes = json!([]);
    let empty_configuration = json!({});
    let resumed = existing.is_some();
    if resumed {
        let updated = repository::update_oauth_grant(
            &mut conn,
            scope,
            connection_id,
            &empty_scopes,
            None,
        )
        .map_err(|error| error_response(StatusCode::INTERNAL_SERVER_ERROR, error))?;
        if !updated {
            return Err(error_response(
                StatusCode::NOT_FOUND,
                IntegrationError::NotFound,
            ));
        }
    } else {
        repository::insert(
            &mut conn,
            scope,
            &repository::NewConnectionInsert {
                connection_id,
                provider_slug: PROVIDER,
                display_name: "SendPulse via oauth",
                auth_kind: "oauth2",
                vault_path: &stored_path,
                granted_scopes: &empty_scopes,
                visibility: "private",
                configuration: &empty_configuration,
                expires_at: None,
            },
        )
        .map_err(|error| {
            log::error!("oauth sendpulse connection insert failed: {error:?}");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                IntegrationError::VaultUnavailable,
            )
        })?;
    }
    let event = repository::NewConnectionEvent {
        connection_id: Some(connection_id),
        actor_user_id: scope.owner_user_id(),
        event_type: if resumed {
            "connection.resumed"
        } else {
            "connect"
        },
        outcome: "success",
        risk_level: "medium",
        metadata: &json!({"method": "oauth2"}),
    };
    if let Err(error) = repository::record_event(&mut conn, scope, &event) {
        log::warn!("oauth sendpulse event insert failed: {error:?}");
    }
    drop(conn);
    Ok(redirect_to_catalog(base, return_to, "success", resumed))
}
