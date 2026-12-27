//! OAuth token upgrade and Threads profile resolution (#4579).

use super::*;

pub(super) struct ThreadsProfile {
    pub account_id: String,
    pub username: String,
}

pub(super) struct TokenUpgrade {
    pub access_token: String,
    pub expires_in: Option<i64>,
    pub threads_profile: Option<ThreadsProfile>,
    pub oauth_configuration: Value,
}

async fn exchange_long_lived_threads_token(
    http: &reqwest::Client,
    client_secret: &str,
    short_lived: &str,
) -> Option<(String, Option<i64>)> {
    if client_secret.trim().is_empty() {
        return None;
    }
    let response = http
        .get("https://graph.threads.net/access_token")
        .query(&[
            ("grant_type", "th_exchange_token"),
            ("client_secret", client_secret),
            ("access_token", short_lived),
        ])
        .send()
        .await
        .map_err(|error| log::warn!("threads long-lived token exchange failed: {error}"))
        .ok()?;
    if !response.status().is_success() {
        log::warn!(
            "threads long-lived token exchange returned {}",
            response.status()
        );
        return None;
    }
    let body: Value = response.json().await.ok()?;
    let token = body.get("access_token").and_then(Value::as_str)?;
    if token.trim().is_empty() {
        return None;
    }
    Some((
        token.to_string(),
        body.get("expires_in").and_then(Value::as_i64),
    ))
}

async fn resolve_threads_profile(
    http: &reqwest::Client,
    access_token: &str,
) -> Option<ThreadsProfile> {
    let response = http
        .get("https://graph.threads.net/v1.0/me")
        .query(&[("fields", "id,username"), ("access_token", access_token)])
        .send()
        .await
        .map_err(|error| log::warn!("threads profile lookup failed: {error}"))
        .ok()?;
    if !response.status().is_success() {
        log::warn!("threads profile lookup returned {}", response.status());
        return None;
    }
    let body: Value = response.json().await.ok()?;
    let id = body.get("id").and_then(Value::as_str)?.trim();
    let username = body.get("username").and_then(Value::as_str)?.trim();
    let id_ok = !id.is_empty()
        && id.len() <= 32
        && id.bytes().all(|byte| byte.is_ascii_digit());
    let username_ok = !username.is_empty()
        && username.len() <= 64
        && username
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-'));
    if !id_ok || !username_ok {
        return None;
    }
    Some(ThreadsProfile {
        account_id: id.to_string(),
        username: username.to_string(),
    })
}

/// Upgrades a short-lived token for Meta/Threads providers, resolves the
/// Threads user id/username and builds the connection configuration.
pub(super) async fn upgrade_oauth_token(
    http: &reqwest::Client,
    provider: &str,
    config: &OAuthProviderConfig,
    client_id: &str,
    client_secret: &str,
    short_lived: &str,
    expires_in: Option<i64>,
    environment: &str,
) -> TokenUpgrade {
    let (access_token, expires_in, threads_profile) = if is_meta_provider(provider) {
        match exchange_long_lived_meta_token(
            http,
            config,
            client_id,
            client_secret,
            short_lived,
        )
        .await
        {
            Some((token, long_expires)) => {
                (token, long_expires.or(expires_in), None)
            }
            None => (short_lived.to_string(), expires_in, None),
        }
    } else if provider.eq_ignore_ascii_case("threads") {
        let (token, long_expires) =
            match exchange_long_lived_threads_token(http, client_secret, short_lived).await {
                Some((token, long_expires)) => (token, long_expires.or(expires_in)),
                None => (short_lived.to_string(), expires_in),
            };
        let profile = resolve_threads_profile(http, &token).await;
        (token, long_expires, profile)
    } else {
        (short_lived.to_string(), expires_in, None)
    };
    let base = super::banking_callback::connection_configuration(provider, environment);
    let oauth_configuration = match threads_profile.as_ref() {
        Some(profile) => profile.apply_to_configuration(base),
        None => base,
    };
    TokenUpgrade {
        access_token,
        expires_in,
        threads_profile,
        oauth_configuration,
    }
}

impl ThreadsProfile {
    pub fn apply_to_configuration(&self, configuration: Value) -> Value {
        let mut configuration = configuration;
        if let Some(object) = configuration.as_object_mut() {
            object.insert("account_id".to_string(), json!(self.account_id));
            object.insert("username".to_string(), json!(self.username));
        }
        configuration
    }

    pub fn store_on_connection(
        &self,
        conn: &mut diesel::PgConnection,
        scope: &ConnectionScope,
        connection_id: Uuid,
    ) -> Result<(), IntegrationError> {
        repository::set_configuration_flag(
            conn,
            scope,
            connection_id,
            "account_id",
            &json!(self.account_id),
        )?;
        repository::set_configuration_flag(
            conn,
            scope,
            connection_id,
            "username",
            &json!(self.username),
        )?;
        Ok(())
    }
}
