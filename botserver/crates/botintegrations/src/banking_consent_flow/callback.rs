use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::response::Response;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::Utc;
use serde_json::json;

use crate::banking::load_consent;
use crate::banking_core::{accounts_within_grant, validate_required_scopes, ConsentStatus};
use crate::banking_state::verify_state;
use crate::banking_store::{consume_request, get_request};
use crate::error::IntegrationError;
use crate::handlers_connections::record_outcome;
use crate::oauth;
use crate::request::{parse_bot_id, parse_connection_id};
use crate::scope::resolve_scope;
use crate::state::IntegrationState;

use super::activate::{self, Activation};
use super::common::{
    clean_accounts, failure_metadata, mark_failed, redirect_to_catalog,
    require_connect_permission, session_key,
};
use super::token::{
    accounts_from_query, accounts_from_value, exchange_provider_code, scopes_from_token_body,
};
use super::BankingCallbackQuery;

/// GET /api/bots/:bot_id/integration-connections/:connection_id/banking/callback
pub async fn callback(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path((bot_id, connection_id)): Path<(String, String)>,
    Query(query): Query<BankingCallbackQuery>,
) -> Result<Response, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let connection_uuid = parse_connection_id(&connection_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    require_connect_permission(&user, &scope)?;
    let now = Utc::now();
    let raw_state = query.state.as_deref().ok_or_else(|| {
        IntegrationError::Validation("missing banking authorization state".to_string())
    })?;
    let claims = verify_state(raw_state, now.timestamp())?;
    let session_id = session_key(&user);
    if claims.o != scope.org_id
        || claims.br != scope.branch_id
        || claims.b != scope.bot_id
        || claims.u != scope.owner_user_id()
        || claims.c != Some(connection_uuid)
        || claims.s != session_id
    {
        return Err(IntegrationError::Validation(
            "banking authorization callback does not match this workspace or session"
                .to_string(),
        ));
    }
    let pending = {
        let mut conn = state.pool.get()?;
        get_request(&mut conn, &scope, claims.rid)?
    }
    .ok_or(IntegrationError::NotFound)?;
    if !pending.provider_slug.eq_ignore_ascii_case(&claims.p)
        || pending.connection_id != Some(connection_uuid)
        || pending.session_id != session_id
    {
        return Err(IntegrationError::Validation(
            "banking authorization binding mismatch".to_string(),
        ));
    }
    if pending.used_at.is_some() || pending.status != "pending" {
        let mut conn = state.pool.get()?;
        record_outcome(
            &mut conn,
            &scope,
            Some(connection_uuid),
            "banking.consent_replay",
            "denied",
            "medium",
            &failure_metadata(&pending, "callback state was already used"),
        );
        return Ok(redirect_to_catalog(
            &pending.base,
            &pending.return_to,
            "failed",
            &pending.provider_slug,
        ));
    }
    if pending.expires_at.timestamp() <= now.timestamp() {
        mark_failed(
            &state,
            &scope,
            &pending,
            "expired",
            "banking.consent_expired",
            "failed",
            "authorization request expired",
        );
        return Ok(redirect_to_catalog(
            &pending.base,
            &pending.return_to,
            "failed",
            &pending.provider_slug,
        ));
    }
    {
        let mut conn = state.pool.get()?;
        if let Err(error) = consume_request(&mut conn, &scope, pending.id, now) {
            record_outcome(
                &mut conn,
                &scope,
                Some(connection_uuid),
                "banking.consent_replay",
                "denied",
                "medium",
                &failure_metadata(&pending, &error.to_string()),
            );
            return Ok(redirect_to_catalog(
                &pending.base,
                &pending.return_to,
                "failed",
                &pending.provider_slug,
            ));
        }
    }

    if let Some(error_code) = query.error.as_deref() {
        let denied = error_code.eq_ignore_ascii_case("access_denied");
        mark_failed(
            &state,
            &scope,
            &pending,
            if denied { "denied" } else { "failed" },
            "banking.consent_denied",
            if denied { "denied" } else { "failed" },
            if denied {
                "authorization denied or cancelled at provider"
            } else {
                "authorization failed at provider"
            },
        );
        return Ok(redirect_to_catalog(
            &pending.base,
            &pending.return_to,
            if denied { "denied" } else { "failed" },
            &pending.provider_slug,
        ));
    }

    let code = query.code.as_deref().unwrap_or("").trim();
    if code.is_empty() {
        mark_failed(
            &state,
            &scope,
            &pending,
            "failed",
            "banking.consent_failed",
            "failed",
            "missing authorization code",
        );
        return Ok(redirect_to_catalog(
            &pending.base,
            &pending.return_to,
            "failed",
            &pending.provider_slug,
        ));
    }

    let has_oauth_config = oauth::provider_config(&pending.provider_slug).is_some();
    let token_body = if has_oauth_config {
        match exchange_provider_code(&state, &scope, &pending.provider_slug, &pending, code).await {
            Ok(body) => body,
            Err(_) => {
                mark_failed(
                    &state,
                    &scope,
                    &pending,
                    "failed",
                    "banking.consent_failed",
                    "failed",
                    "provider token exchange failed",
                );
                return Ok(redirect_to_catalog(
                    &pending.base,
                    &pending.return_to,
                    "failed",
                    &pending.provider_slug,
                ));
            }
        }
    } else {
        json!({})
    };

    let scopes = scopes_from_token_body(&token_body, &query, &pending);
    if validate_required_scopes(&pending.provider_slug, &scopes).is_err() {
        mark_failed(
            &state,
            &scope,
            &pending,
            "failed",
            "banking.consent_rejected",
            "denied",
            "missing or non-read-only provider scopes",
        );
        return Ok(redirect_to_catalog(
            &pending.base,
            &pending.return_to,
            "failed",
            &pending.provider_slug,
        ));
    }
    let provider_accounts = {
        let from_body = token_body
            .get("accounts")
            .map(accounts_from_value)
            .unwrap_or_default();
        if from_body.is_empty() {
            accounts_from_query(query.accounts.as_deref())
        } else {
            from_body
        }
    };
    let accounts = if !pending.requested_accounts.is_empty() {
        if !provider_accounts.is_empty()
            && pending
                .requested_accounts
                .iter()
                .any(|account| !provider_accounts.iter().any(|granted| granted == account))
        {
            mark_failed(
                &state,
                &scope,
                &pending,
                "failed",
                "banking.consent_partial",
                "failed",
                "provider granted only part of the selected accounts",
            );
            return Ok(redirect_to_catalog(
                &pending.base,
                &pending.return_to,
                "partial",
                &pending.provider_slug,
            ));
        }
        pending.requested_accounts.clone()
    } else if !provider_accounts.is_empty() {
        clean_accounts(&provider_accounts)
    } else {
        Vec::new()
    };
    if accounts.is_empty() {
        mark_failed(
            &state,
            &scope,
            &pending,
            "failed",
            "banking.consent_rejected",
            "denied",
            "no authorized account was returned",
        );
        return Ok(redirect_to_catalog(
            &pending.base,
            &pending.return_to,
            "failed",
            &pending.provider_slug,
        ));
    }

    let existing_consent = {
        let mut conn = state.pool.get()?;
        load_consent(&mut conn, &scope, connection_uuid)?
    };
    if let Some(current) = existing_consent.as_ref() {
        let revoked = current.status == ConsentStatus::Revoked || current.revoked_at.is_some();
        if revoked && !pending.reconnect {
            mark_failed(
                &state,
                &scope,
                &pending,
                "failed",
                "banking.consent_rejected",
                "denied",
                "consent was revoked while authorization was in flight",
            );
            return Ok(redirect_to_catalog(
                &pending.base,
                &pending.return_to,
                "failed",
                &pending.provider_slug,
            ));
        }
        if !revoked && !accounts_within_grant(&current.allowed_accounts, &accounts) {
            mark_failed(
                &state,
                &scope,
                &pending,
                "failed",
                "banking.consent_rejected",
                "denied",
                "reauthorization cannot expand the selected accounts",
            );
            return Ok(redirect_to_catalog(
                &pending.base,
                &pending.return_to,
                "failed",
                &pending.provider_slug,
            ));
        }
    } else if pending.renew_only {
        mark_failed(
            &state,
            &scope,
            &pending,
            "failed",
            "banking.consent_rejected",
            "denied",
            "renewal has no existing consent",
        );
        return Ok(redirect_to_catalog(
            &pending.base,
            &pending.return_to,
            "failed",
            &pending.provider_slug,
        ));
    }

    activate::activate(
        &state,
        &scope,
        Activation {
            connection_uuid,
            pending,
            existing_consent,
            token_body,
            has_oauth_config,
            accounts,
            scopes,
            now,
        },
    )
    .await
}
