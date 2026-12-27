//! Google Business Profile account/location discovery and selection (#4583).
//!
//! Credentials are loaded strictly from Vault for the caller's resolved
//! tenant scope and never returned. Selection verifies the location belongs
//! to the chosen account before persisting non-secret target ids.

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::providers::google_business_profile::client::{
    GbpLocation, GoogleBusinessProfileClient, RestGbpTransport,
};
use crate::providers::google_business_profile::connection::{
    credentials_from_envelope, selected_configuration, GoogleBusinessProfileCredentials,
};
use crate::providers::google_business_profile::limits::PROVIDER_ID;
use crate::repository as repo;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::{resolve_scope, ConnectionScope};
use crate::state::IntegrationState;

#[derive(Debug, Deserialize)]
pub struct GoogleBusinessProfileLocationSelection {
    pub account_id: String,
    pub location_id: String,
}

fn validate_account_id(raw: &str) -> Result<String, IntegrationError> {
    crate::providers::google_business_profile::limits::clean_id(raw, "accounts/", "account_id")
        .map_err(IntegrationError::Validation)
}

fn validate_location_id(raw: &str) -> Result<String, IntegrationError> {
    crate::providers::google_business_profile::limits::clean_id(
        raw,
        "locations/",
        "location_id",
    )
    .map_err(IntegrationError::Validation)
}

fn validation_error(error: String) -> IntegrationError {
    if error.starts_with("authentication_failed:")
        || error.starts_with("permission_denied:")
        || error.starts_with("invalid_request:")
        || error.starts_with("not_found:")
    {
        IntegrationError::Validation(
            "Google Business Profile request was rejected; reconnect or check the selected location"
                .to_string(),
        )
    } else {
        IntegrationError::ProviderUnavailable
    }
}

fn account_json(account: &crate::providers::google_business_profile::client::GbpAccount) -> Value {
    json!({
        "id": account.account_id.clone(),
        "account_id": account.account_id.clone(),
        "name": account.display_name.clone(),
        "account_name": account.account_name.clone(),
    })
}

fn location_json(location: &GbpLocation) -> Value {
    json!({
        "id": location.location_id.clone(),
        "location_id": location.location_id.clone(),
        "account_id": location.account_id.clone(),
        "title": location.title.clone(),
        "address": location.address.clone(),
    })
}

fn find_selected_location<'a>(
    locations: &'a [GbpLocation],
    account_id: &str,
    location_id: &str,
) -> Result<&'a GbpLocation, IntegrationError> {
    locations
        .iter()
        .find(|location| {
            location.location_id == location_id && location.account_id == account_id
        })
        .ok_or_else(|| {
            IntegrationError::Validation(
                "Google Business Profile location does not belong to the selected account"
                    .to_string(),
            )
        })
}

async fn load_connection(
    state: &IntegrationState,
    scope: &ConnectionScope,
    connection_id: Uuid,
) -> Result<
    (
        crate::rows::ConnectionRow,
        GoogleBusinessProfileCredentials,
    ),
    IntegrationError,
> {
    let row = {
        let mut conn = state.pool.get()?;
        repo::get(&mut conn, scope, connection_id)?.ok_or(IntegrationError::NotFound)?
    };
    if !row.provider_slug.eq_ignore_ascii_case(PROVIDER_ID) {
        return Err(IntegrationError::Validation(
            "connection is not a Google Business Profile destination".to_string(),
        ));
    }
    let envelope = state.vault.load_strict(&row.vault_path).await?;
    let credentials = credentials_from_envelope(&envelope, &row.configuration)?;
    Ok((row, credentials))
}

fn default_client() -> GoogleBusinessProfileClient {
    GoogleBusinessProfileClient::new(Arc::new(RestGbpTransport))
}

/// GET /api/bots/:bot_id/integration-connections/:connection_id/google-business/accounts
pub async fn list_accounts(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let (row, credentials) = load_connection(&state, &scope, connection_uuid).await?;
    let client = default_client();
    let accounts = client
        .list_accounts(&credentials.access_token)
        .await
        .map_err(validation_error)?;
    let items: Vec<Value> = accounts.iter().map(account_json).collect();
    Ok(Json(json!({
        "connection_id": connection_uuid.to_string(),
        "provider": PROVIDER_ID,
        "selected": selected_configuration(&row.configuration),
        "items": items,
    })))
}

/// GET /api/bots/:bot_id/integration-connections/:connection_id/google-business/accounts/:account_id/locations
pub async fn list_locations(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id, account_id)): Path<(String, String, String)>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let account_id = validate_account_id(&account_id)?;
    let (row, credentials) = load_connection(&state, &scope, connection_uuid).await?;
    let client = default_client();
    let locations = client
        .list_locations(&credentials.access_token, &account_id)
        .await
        .map_err(validation_error)?;
    let items: Vec<Value> = locations.iter().map(location_json).collect();
    Ok(Json(json!({
        "connection_id": connection_uuid.to_string(),
        "provider": PROVIDER_ID,
        "account_id": account_id,
        "selected": selected_configuration(&row.configuration),
        "items": items,
    })))
}

/// POST /api/bots/:bot_id/integration-connections/:connection_id/google-business/location
pub async fn select_location(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Json(body): Json<GoogleBusinessProfileLocationSelection>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let account_id = validate_account_id(&body.account_id)?;
    let location_id = validate_location_id(&body.location_id)?;
    let (row, credentials) = load_connection(&state, &scope, connection_uuid).await?;
    let previous_selected = selected_configuration(&row.configuration);
    let client = default_client();
    let locations = client
        .list_locations(&credentials.access_token, &account_id)
        .await
        .map_err(validation_error)?;
    let location = find_selected_location(&locations, &account_id, &location_id)?;
    {
        let mut conn = state.pool.get()?;
        repo::set_configuration_flag(
            &mut conn,
            &scope,
            connection_uuid,
            "account_id",
            &json!(account_id.clone()),
        )?;
        repo::set_configuration_flag(
            &mut conn,
            &scope,
            connection_uuid,
            "location_id",
            &json!(location_id.clone()),
        )?;
        repo::set_configuration_flag(
            &mut conn,
            &scope,
            connection_uuid,
            "location_title",
            &json!(location.title.clone()),
        )?;
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "google_business_profile.location_selected",
            "ok",
            "low",
            &json!({
                "provider": PROVIDER_ID,
                "account_id": account_id.clone(),
                "location_id": location_id.clone(),
            }),
        );
    }
    let record = {
        let mut conn = state.pool.get()?;
        repo::get(&mut conn, &scope, connection_uuid)?
            .ok_or(IntegrationError::NotFound)?
            .into_record()
    };
    Ok(Json(json!({
        "connection": record,
        "location": location_json(location),
        "account_id": account_id.clone(),
        "location_id": location_id.clone(),
        "previous_selected": previous_selected,
        "selected": {
            "account_id": account_id,
            "location_id": location_id,
            "location_title": location.title.clone(),
        },
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn location(account_id: &str, location_id: &str) -> GbpLocation {
        GbpLocation {
            account_id: account_id.to_string(),
            location_id: location_id.to_string(),
            title: "Fixture location".to_string(),
            address: None,
        }
    }

    #[test]
    fn selection_requires_location_belonging_to_the_scoped_account() {
        let locations = vec![location("111", "222"), location("333", "444")];
        let selected = find_selected_location(&locations, "111", "222");
        assert!(selected.is_ok());
        let rejected = find_selected_location(&locations, "111", "444");
        assert!(rejected.is_err());
        let rejected_account = find_selected_location(&locations, "333", "222");
        assert!(rejected_account.is_err());
    }

    #[test]
    fn account_and_location_ids_reject_path_traversal() {
        assert!(validate_account_id("accounts/111").is_ok());
        assert!(validate_location_id("locations/444").is_ok());
        assert!(validate_account_id("../other-tenant").is_err());
        assert!(validate_location_id("444/../secret").is_err());
    }
}
