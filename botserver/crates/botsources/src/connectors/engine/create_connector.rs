use super::*;

impl ConnectorEngine {
    pub fn new() -> Self {
        Self
    }

    pub fn create_connector(
        conn: &mut PgConnection,
        req: CreateConnectorRequest,
    ) -> Result<ConnectorConfig, String> {
        // #3177 — no code path may store a connector aimed at an internal
        // target. The raw connector form validates before calling here; this
        // covers the engine entry points (template install, internal callers)
        // so the policy cannot be bypassed.
        crate::connector_guard::validate_auth_config(&req.auth_config)
            .map_err(|rejection| rejection.to_string())?;
        if let Some(ref endpoints) = req.endpoints {
            for endpoint in endpoints {
                crate::connector_guard::validate_endpoint_url(&endpoint.url)
                    .map_err(|rejection| rejection.to_string())?;
            }
        }

        let id = Uuid::new_v4();
        let now = Utc::now();
        // #2054 — secrets go to Vault; the row keeps only the sanitized config
        // and the path.
        let (auth_config, vault_path) = vault_auth(req.bot_id, id, &req.auth_config);

        sql_query(
            "INSERT INTO connectors (id, bot_id, name, connector_type, description, auth_config, schedule, is_active, created_at, updated_at, secrets_vault_path)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)"
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(req.bot_id)
        .bind::<diesel::sql_types::Text, _>(&req.name)
        .bind::<diesel::sql_types::Text, _>(&req.connector_type)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&req.description)
        .bind::<diesel::sql_types::Jsonb, _>(&serde_json::to_value(&auth_config)
            .unwrap_or_else(|e| {
                log::warn!("Connector auth config serialization failed: {e}");
                serde_json::Value::Null
            }))
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&req.schedule)
        .bind::<diesel::sql_types::Bool, _>(true)
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&vault_path)
        .execute(conn)
        .map_err(|e| format!("Failed to create connector: {e}"))?;

        let endpoints = req.endpoints.unwrap_or_else(Vec::new);
        for ep in &endpoints {
            Self::insert_endpoint(conn, id, ep, now)?;
        }

        Self::get_connector(conn, id)
    }

    pub fn get_connector(
        conn: &mut PgConnection,
        id: Uuid,
    ) -> Result<ConnectorConfig, String> {
        let row: ConnectorRow  = sql_query("SELECT * FROM connectors WHERE id = $1")
            .bind::<diesel::sql_types::Uuid, _>(id)
            .get_result(conn)
            .map_err(|e| format!("Connector not found: {e}"))?;

        Self::row_to_config(conn, row)
    }

    pub fn list_connectors(
        conn: &mut PgConnection,
        bot_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<ConnectorConfig>, String> {
        let rows: Vec<ConnectorRow> = sql_query(
            "SELECT * FROM connectors WHERE bot_id = $1 ORDER BY created_at DESC LIMIT $2 OFFSET $3"
        )
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .bind::<diesel::sql_types::BigInt, _>(limit)
        .bind::<diesel::sql_types::BigInt, _>(offset)
        .get_results(conn)
        .map_err(|e| format!("Failed to list connectors: {e}"))?;

        let mut configs = Vec::new();
        for row in rows {
            configs.push(Self::row_to_config(conn, row)?);
        }
        Ok(configs)
    }

    pub fn update_connector(
        conn: &mut PgConnection,
        id: Uuid,
        req: UpdateConnectorRequest,
    ) -> Result<ConnectorConfig, String> {
        if let Some(ref name) = req.name {
            sql_query("UPDATE connectors SET name = $1 WHERE id = $2")
                .bind::<diesel::sql_types::Text, _>(name)
                .bind::<diesel::sql_types::Uuid, _>(id)
                .execute(conn)
                .map_err(|e| format!("Failed to update name: {e}"))?;
        }
        if let Some(ref desc) = req.description {
            sql_query("UPDATE connectors SET description = $1 WHERE id = $2")
                .bind::<diesel::sql_types::Text, _>(desc)
                .bind::<diesel::sql_types::Uuid, _>(id)
                .execute(conn)
                .map_err(|e| format!("Failed to update description: {e}"))?;
        }
        if let Some(ref auth) = req.auth_config {
            // #2054 — an update must not put the secrets back into the row.
            let owner: OwnerRow = sql_query("SELECT bot_id FROM connectors WHERE id = $1")
                .bind::<diesel::sql_types::Uuid, _>(id)
                .get_result::<OwnerRow>(conn)
                .map_err(|e| format!("Failed to load connector owner: {e}"))?;
            // #3177 — an update is a write path for the same target.
            crate::connector_guard::validate_auth_config(auth)
                .map_err(|rejection| rejection.to_string())?;
            let (sanitized, vault_path) = vault_auth(owner.bot_id, id, auth);
            sql_query(
                "UPDATE connectors SET auth_config = $1, secrets_vault_path = COALESCE($3, secrets_vault_path) WHERE id = $2",
            )
            .bind::<diesel::sql_types::Jsonb, _>(&serde_json::to_value(&sanitized)
                .unwrap_or_else(|e| {
                    log::warn!("Connector sanitized auth serialization failed: {e}");
                    serde_json::Value::Null
                }))
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(&vault_path)
            .execute(conn)
            .map_err(|e| format!("Failed to update auth: {e}"))?;
        }
        if let Some(ref schedule) = req.schedule {
            sql_query("UPDATE connectors SET schedule = $1 WHERE id = $2")
                .bind::<diesel::sql_types::Text, _>(schedule)
                .bind::<diesel::sql_types::Uuid, _>(id)
                .execute(conn)
                .map_err(|e| format!("Failed to update schedule: {e}"))?;
        }
        if let Some(active) = req.is_active {
            sql_query("UPDATE connectors SET is_active = $1 WHERE id = $2")
                .bind::<diesel::sql_types::Bool, _>(active)
                .bind::<diesel::sql_types::Uuid, _>(id)
                .execute(conn)
                .map_err(|e| format!("Failed to update active status: {e}"))?;
        }

        sql_query("UPDATE connectors SET updated_at = NOW() WHERE id = $1")
            .bind::<diesel::sql_types::Uuid, _>(id)
            .execute(conn)
            .map_err(|e| format!("Failed to update timestamp: {e}"))?;

        if let Some(ref endpoints) = req.endpoints {
            // #3177 — stored endpoint URLs are request targets too.
            for endpoint in endpoints {
                crate::connector_guard::validate_endpoint_url(&endpoint.url)
                    .map_err(|rejection| rejection.to_string())?;
            }
            sql_query("DELETE FROM connector_endpoints WHERE connector_id = $1")
                .bind::<diesel::sql_types::Uuid, _>(id)
                .execute(conn)
                .map_err(|e| format!("Failed to clear endpoints: {e}"))?;

            let now = Utc::now();
            for ep in endpoints {
                Self::insert_endpoint(conn, id, ep, now)?;
            }
        }

        Self::get_connector(conn, id)
    }

    pub fn delete_connector(
        conn: &mut PgConnection,
        id: Uuid,
    ) -> Result<(), String> {
        if let Err(e) = sql_query("DELETE FROM connector_sync_logs WHERE connector_id = $1")
            .bind::<diesel::sql_types::Uuid, _>(id)
            .execute(conn)
        {
            log::warn!("connector sync-log cleanup failed: {e}");
        }
        sql_query("DELETE FROM connector_endpoints WHERE connector_id = $1")
            .bind::<diesel::sql_types::Uuid, _>(id)
            .execute(conn)
            .map_err(|e| format!("Failed to delete endpoints: {e}"))?;
        sql_query("DELETE FROM connectors WHERE id = $1")
            .bind::<diesel::sql_types::Uuid, _>(id)
            .execute(conn)
            .map_err(|e| format!("Failed to delete connector: {e}"))?;
        Ok(())
    }

    pub fn test_connection(
        conn: &mut PgConnection,
        id: Uuid,
    ) -> Result<String, String> {
        // #2052/#2054 — the request path merges the Vaulted grant and refreshes
        // an expired token; the sanitized row config cannot authenticate.
        let config = Self::request_config(conn, id)?;
        let client = build_blocking_client(&config.auth_config)
            .map_err(|e| format!("Failed to build client: {e}"))?;

        let test_url = match config.connector_type {
            ConnectorType::Salesforce => Some("/services/data/v52.0/".to_string()),
            ConnectorType::SharePoint => Some("/v1.0/sites?search=".to_string()),
            _ => config.endpoints.first().map(|ep| ep.url.clone()),
        };

        let base = config.auth_config.base_url
            .as_ref()
            .ok_or_else(|| "Base URL not configured".to_string())?;
        let url = format!("{}{}", base.trim_end_matches('/'), test_url.as_deref().unwrap_or("/"));
        // #3177 — the stored base URL is attacker-controlled at write time, so
        // it is re-validated before every request, not only when it was saved.
        crate::connector_guard::validate_http_target(&url)
            .map_err(|rejection| rejection.to_string())?;

        let response = client.get(&url).send()
            .map_err(|e| {
                // #3177 — `reqwest::Error` can render the URL; never return it.
                log::warn!("connector test request failed: {e}");
                "Connection failed".to_string()
            })?;
        let status = response.status();
        // #2052 — 401/403 is an authentication failure, never a success: the
        // old code reported a read-only or unauthenticated connector as green.
        classify_probe_status(status.as_u16())?;
        Ok(format!("Connection successful (HTTP {status})"))
    }
}

impl ConnectorEngine {
    /// #2052/#2054 — the config used to make a real request: the row's
    /// non-secret fields plus the credential envelope from Vault, with an
    /// expired OAuth2 token refreshed (and the new grant written back).
    pub(super) fn request_config(
        conn: &mut PgConnection,
        id: Uuid,
    ) -> Result<ConnectorConfig, String> {
        let row: ConnectorRow = sql_query("SELECT * FROM connectors WHERE id = $1")
            .bind::<diesel::sql_types::Uuid, _>(id)
            .get_result(conn)
            .map_err(|e| format!("Connector not found: {e}"))?;
        let vault_path = row.secrets_vault_path.clone();
        let mut config = Self::row_to_config(conn, row)?;
        if let Some(path) = vault_path.as_deref() {
            merge_vault_secrets(&mut config.auth_config, path);
        }
        let refreshed = oauth2::ensure_fresh(&mut config.auth_config)?;
        if refreshed {
            if let Some(path) = vault_path.as_deref() {
                store_refreshed_grant(&config.auth_config, path);
            }
        }
        Ok(config)
    }
}

/// #2054 — splits the credential fields out of the auth config, stores them in
/// Vault and returns the sanitized config plus the path the row should keep.
fn vault_auth(
    bot_id: Uuid,
    connector_id: Uuid,
    auth: &AuthConfig,
) -> (AuthConfig, Option<String>) {
    let value = serde_json::to_value(auth).unwrap_or_else(|e| {
        log::warn!("Connector auth config serialization failed: {e}");
        serde_json::Value::Null
    });
    let (sanitized, secrets) = crate::connector_ops::split_sensitive_auth(&value);
    let sanitized_auth: AuthConfig =
        serde_json::from_value(sanitized).unwrap_or_else(|_| auth.clone());
    if secrets.is_empty() {
        return (sanitized_auth, None);
    }
    let path = crate::connector_ops::secrets_path(
        "default",
        &bot_id.to_string(),
        &connector_id.to_string(),
    );
    match botcoresecrets::SecretsManager::from_env() {
        Ok(manager) => crate::connector_ops::store_secrets(&manager, &path, &secrets),
        Err(_) => log::warn!("connector secrets for {path} not vaulted: Vault is not configured"),
    }
    (sanitized_auth, Some(path))
}

/// #2054 — merges the Vaulted envelope back into the in-memory auth config.
fn merge_vault_secrets(auth: &mut AuthConfig, path: &str) {
    let Ok(manager) = botcoresecrets::SecretsManager::from_env() else {
        log::warn!("connector secrets at {path} unavailable: Vault is not configured");
        return;
    };
    let secrets = crate::connector_ops::load_secrets(&manager, path);
    if secrets.is_empty() {
        return;
    }
    let mut value = serde_json::to_value(&*auth).unwrap_or_else(|e| {
        log::warn!("Connector auth config serialization for Vault merge failed: {e}");
        serde_json::Value::Null
    });
    if let Some(object) = value.as_object_mut() {
        for (key, secret) in secrets {
            object.insert(key, serde_json::json!(secret));
        }
    }
    if let Ok(merged) = serde_json::from_value::<AuthConfig>(value) {
        *auth = merged;
    }
}

/// #2052 — a rotated refresh token must not be lost: write the new grant back
/// to the same Vault entry.
fn store_refreshed_grant(auth: &AuthConfig, path: &str) {
    let Ok(manager) = botcoresecrets::SecretsManager::from_env() else {
        log::warn!("refreshed connector grant for {path} not persisted: Vault is not configured");
        return;
    };
    let value = serde_json::to_value(auth).unwrap_or_else(|e| {
        log::warn!("Connector auth config serialization failed: {e}");
        serde_json::Value::Null
    });
    let (_, secrets) = crate::connector_ops::split_sensitive_auth(&value);
    crate::connector_ops::store_secrets(&manager, path, &secrets);
}

/// #2052 — only a 2xx answer proves a connector can authenticate. 401/403 is
/// an auth failure with actionable text; anything else is a plain status.
fn classify_probe_status(status: u16) -> Result<(), String> {
    if (200..300).contains(&status) {
        return Ok(());
    }
    if status == 401 || status == 403 {
        return Err(format!(
            "authentication failed (HTTP {status}): the connector's grant is missing, expired or read-only — reconnect the account"
        ));
    }
    Err(format!("Connection returned status {status}"))
}

#[derive(diesel::QueryableByName)]
struct OwnerRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    bot_id: Uuid,
}

impl Default for ConnectorEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_2xx_probe_succeeds() {
        assert!(classify_probe_status(200).is_ok());
        assert!(classify_probe_status(204).is_ok());
    }

    #[test]
    fn unauthorized_and_forbidden_are_never_reported_as_success() {
        for status in [401, 403] {
            let error = classify_probe_status(status).expect_err("must fail");
            assert!(error.contains("authentication failed"), "{error}");
            assert!(error.contains("reconnect"), "{error}");
        }
    }

    #[test]
    fn other_statuses_report_the_code() {
        let error = classify_probe_status(500).expect_err("must fail");
        assert!(error.contains("500"), "{error}");
    }
}
