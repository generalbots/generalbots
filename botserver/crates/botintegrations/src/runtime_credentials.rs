//! Runtime resolution of the provider keys `config.csv` used to hold (#3235).
//!
//! The Integrations app owns every provider credential: a value is written
//! through `PUT /api/bots/{bot}/integration-connections`, secrets land in the
//! connection's Vault entry and the non-secret settings (region, sender
//! number, ids) in the connection row's `configuration` object. The channel
//! adapters and the BASIC keywords still *ask* for the old key name
//! (`telegram-bot-token`, `whatsapp_api_key`, …), so this module is the single
//! translation table and reader between the two worlds.
//!
//! Rules:
//!
//! * a migrated key resolves from the active connection record and Vault only —
//!   never from `bot_configuration`, never from the environment, never from
//!   `config.csv`;
//! * no value ever leaves this module in a log line: only the key name does;
//! * a connection whose secret is missing answers `None`, so the caller fails
//!   closed exactly as it did before.

use std::time::Duration;

use diesel::prelude::*;
use diesel::sql_types::{Jsonb, Text, Uuid as SqlUuid};
use serde_json::Value;
use uuid::Uuid;

use botcore::shared::utils::DbPool;

/// One retired `config.csv` key and the catalog field that replaced it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyProviderKey {
    /// The key the old file used (and the adapters still ask for).
    pub key: &'static str,
    /// Catalog provider id (`integration_connections.provider_slug`).
    pub provider: &'static str,
    /// Accepted credential names, most specific first. The first entry is the
    /// catalog field the Integrations form writes; the others are older
    /// spellings already present in a Vault envelope (an OAuth exchange stores
    /// `token`, for instance).
    pub fields: &'static [&'static str],
}

impl LegacyProviderKey {
    /// The catalog field the Integrations form renders for this key.
    pub fn field(&self) -> &'static str {
        self.fields.first().copied().unwrap_or_default()
    }
}

const fn key(
    key: &'static str,
    provider: &'static str,
    fields: &'static [&'static str],
) -> LegacyProviderKey {
    LegacyProviderKey {
        key,
        provider,
        fields,
    }
}

/// WhatsApp Cloud API: the six `whatsapp_*` keys (#3235) and the hyphen
/// spelling `ConfigManager` was handed before the migration.
const WHATSAPP_KEY: &str = "whatsapp";
const WHATSAPP_FIELDS: &[&str] = &["api_key"];
const WHATSAPP_VERIFY: &[&str] = &["verify_token"];
const WHATSAPP_PHONE: &[&str] = &["phone_number_id"];
const WHATSAPP_WABA: &[&str] = &["business_account_id"];
const WHATSAPP_URL: &[&str] = &["api_url"];
const WHATSAPP_APP_SECRET: &[&str] = &["app_secret"];

/// Every `config.csv` provider key the Integrations connection now owns.
///
/// The order is the issue's order (#3235): WhatsApp, Telegram, Teams,
/// Instagram, Twilio, Vonage, MessageBird, AWS, Weather, OpenAI and Anthropic.
pub const LEGACY_PROVIDER_KEYS: &[LegacyProviderKey] = &[
    key("whatsapp_api_key", WHATSAPP_KEY, WHATSAPP_FIELDS),
    key("whatsapp_api_url", WHATSAPP_KEY, WHATSAPP_URL),
    key("whatsapp_app_secret", WHATSAPP_KEY, WHATSAPP_APP_SECRET),
    key(
        "whatsapp_business_account_id",
        WHATSAPP_KEY,
        WHATSAPP_WABA,
    ),
    key("whatsapp_phone_number_id", WHATSAPP_KEY, WHATSAPP_PHONE),
    key("whatsapp_verify_token", WHATSAPP_KEY, WHATSAPP_VERIFY),
    // Hyphen spellings: the shipped `config.csv` format and the adapter
    // closures used these names for the same four values.
    key("whatsapp-api-key", WHATSAPP_KEY, WHATSAPP_FIELDS),
    key("whatsapp-api-url", WHATSAPP_KEY, WHATSAPP_URL),
    key("whatsapp-app-secret", WHATSAPP_KEY, WHATSAPP_APP_SECRET),
    key("whatsapp-business-account-id", WHATSAPP_KEY, WHATSAPP_WABA),
    key("whatsapp-phone-number-id", WHATSAPP_KEY, WHATSAPP_PHONE),
    key("whatsapp-verify-token", WHATSAPP_KEY, WHATSAPP_VERIFY),
    key("telegram-bot-token", "telegram", &["bot_token"]),
    key("telegram-webhook-secret", "telegram", &["webhook_secret"]),
    key("teams-app-id", "msteams", &["app_id"]),
    key("teams-app-password", "msteams", &["app_password"]),
    key("teams-bot-id", "msteams", &["bot_id"]),
    key("teams-tenant-id", "msteams", &["tenant_id"]),
    key("teams-service-url", "msteams", &["service_url"]),
    key(
        "instagram-access-token",
        "instagram",
        &["access_token", "token"],
    ),
    key("instagram-account-id", "instagram", &["account_id"]),
    key("instagram-page-id", "instagram", &["page_id"]),
    key("instagram-app-secret", "instagram", &["app_secret"]),
    key("instagram-verify-token", "instagram", &["verify_token"]),
    key("twilio-account-sid", "twilio", &["account_sid"]),
    key("twilio-auth-token", "twilio", &["auth_token"]),
    key("twilio-from-number", "twilio", &["from_number"]),
    key("vonage-api-key", "vonage", &["api_key"]),
    key("vonage-api-secret", "vonage", &["api_secret"]),
    key("vonage-from-number", "vonage", &["from_number"]),
    key("messagebird-api-key", "messagebird", &["api_key"]),
    key("messagebird-originator", "messagebird", &["originator"]),
    key("aws-access-key", "aws", &["access_key_id"]),
    key("aws-secret-key", "aws", &["secret_access_key"]),
    key("aws-region", "aws", &["region"]),
    key("weather-api-key", "weather", &["api_key"]),
    key("openai-key", "openai", &["api_key"]),
    key("anthropic-key", "claude", &["api_key"]),
];

/// The row for `key`, case-insensitively (the CSV lookup was case-insensitive).
pub fn legacy_provider_key(key: &str) -> Option<&'static LegacyProviderKey> {
    let trimmed = key.trim();
    LEGACY_PROVIDER_KEYS
        .iter()
        .find(|row| row.key.eq_ignore_ascii_case(trimmed))
}

/// True when `key` is owned by an Integrations connection, so no caller may
/// read it from the bot configuration, the environment or `config.csv`.
pub fn is_provider_credential(key: &str) -> bool {
    legacy_provider_key(key).is_some()
}

#[derive(Debug, QueryableByName)]
struct ActiveConnectionRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    owner_user_id: Uuid,
    #[diesel(sql_type = Text)]
    vault_path: String,
    #[diesel(sql_type = Jsonb)]
    configuration: Value,
}

/// Bot-only calls have no authenticated user to authorize private connections.
const ACTIVE_CONNECTION_SQL: &str = "SELECT c.id, c.org_id, c.owner_user_id, c.vault_path, c.configuration \
     FROM integration_connections c JOIN bots b ON b.id = c.bot_id \
       AND b.org_id = c.org_id AND b.branch_id = c.branch_id AND b.is_active \
     WHERE c.bot_id = $1 AND c.provider_slug = $2 AND c.status = 'active' \
       AND c.visibility = 'branch' ORDER BY c.updated_at DESC LIMIT 1";

fn resolve_active_vault_path(
    conn: &mut diesel::PgConnection,
    row: &ActiveConnectionRow,
) -> Result<String, crate::error::IntegrationError> {
    use crate::error::IntegrationError;
    let Some(item_id) = crate::credential_ref::checked_vault_item_id(&row.configuration)? else {
        return Ok(row.vault_path.clone());
    };
    // A personal share does not delegate access to the whole bot.
    let item = crate::credential_store::find_vault_item_by_id(conn, row.org_id, item_id)?
        .filter(|item| item.owner_user_id == row.owner_user_id && item.secret_present)
        .ok_or(IntegrationError::NotFound)?;
    Ok(item.vault_path)
}

#[derive(Debug, QueryableByName)]
struct BotOwnerRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
}

/// Resolves one catalog field of a bot's active connection for `provider`.
///
/// The Vault envelope answers first (that is where every secret-shaped field
/// was routed); a non-secret field is then read from the connection row's
/// `configuration` object.
pub fn provider_field(pool: &DbPool, bot_id: &Uuid, provider: &str, field: &str) -> Option<String> {
    let mut conn = pool.get_timeout(Duration::from_secs(2)).ok()?;
    let row: Option<ActiveConnectionRow> = diesel::sql_query(ACTIVE_CONNECTION_SQL)
        .bind::<SqlUuid, _>(bot_id)
        .bind::<Text, _>(provider)
        .get_result(&mut conn)
        .optional()
        .map_err(|error| {
            log::warn!("integration credentials: connection lookup failed for {provider}: {error}");
        })
        .ok()?;
    let row = row?;
    let now = chrono::Utc::now().timestamp();
    if crate::banking_core::is_banking_provider(provider)
        && crate::banking::active_consent_for_connection(&mut conn, row.id, now)
            .ok()
            .flatten()
            .is_none()
    {
        return None;
    }
    let vault_path = resolve_active_vault_path(&mut conn, &row).ok()?;
    if let Some(value) = read_vault_value(&vault_path, field) {
        return Some(value);
    }
    if crate::request::key_is_secretish(field) {
        return None;
    }
    row.configuration
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// Resolves a retired `config.csv` key from the Integrations connection.
///
/// Returns `None` for a key the Integrations app does not own, so a caller can
/// keep its own resolution path for everything else.
pub fn read_legacy_key(pool: &DbPool, bot_id: &Uuid, legacy_key: &str) -> Option<String> {
    let row = legacy_provider_key(legacy_key)?;
    for field in row.fields {
        if let Some(value) = provider_field(pool, bot_id, row.provider, field) {
            return Some(value);
        }
    }
    log::debug!(
        "integration credentials: '{}' is not configured on the '{}' connection",
        row.key,
        row.provider
    );
    None
}

/// The bot that owns an inbound webhook, matched on a non-secret connection
/// field (the WhatsApp `phone_number_id`).
///
/// Replaces the `bot_configuration` lookup the WhatsApp router used: the
/// routing value now lives on the connection row only.
pub fn find_bot_by_connection_field(
    pool: &DbPool,
    provider: &str,
    field: &str,
    value: &str,
) -> Option<(Uuid, String)> {
    let mut conn = pool.get_timeout(Duration::from_secs(2)).ok()?;
    let row: Option<BotOwnerRow> = diesel::sql_query(
        "SELECT b.id, b.name FROM bots b \
         JOIN integration_connections c ON c.bot_id = b.id \
         WHERE c.provider_slug = $1 AND c.status = 'active' \
         AND c.configuration ->> $2 = $3 AND b.is_active = true \
         AND c.visibility = 'branch' AND c.org_id = b.org_id AND c.branch_id = b.branch_id ORDER BY c.updated_at DESC \
         LIMIT 1",
    )
    .bind::<Text, _>(provider)
    .bind::<Text, _>(field)
    .bind::<Text, _>(value)
    .get_result(&mut conn)
    .optional()
    .map_err(|error| {
        log::debug!("integration credentials: webhook owner lookup failed for {provider}: {error}");
    })
    .ok()?;
    row.map(|row| (row.id, row.name))
}

/// Reads one field of a connection Vault envelope.
///
/// The channel adapters and the BASIC keywords call credentials from
/// synchronous code, so the async Vault round trip is bridged the same way
/// `ConfigManager` does it. A Vault outage answers `None` (fail closed) and
/// never falls back to a different source.
fn read_vault_value(path: &str, field: &str) -> Option<String> {
    let manager = match botcoresecrets::manager::SecretsManager::get_clone() {
        Ok(manager) if manager.is_enabled() => manager,
        Ok(_) => return None,
        Err(error) => {
            log::debug!("integration credentials: vault unavailable: {error}");
            return None;
        }
    };
    let path = path.to_string();
    let field = field.to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let result = match runtime {
            Ok(runtime) => runtime.block_on(async move { manager.get_value(&path, &field).await.ok() }),
            Err(error) => {
                log::warn!("integration credentials: vault runtime failed: {error}");
                None
            }
        };
        if let Err(error) = tx.send(result) {
            log::warn!("integration credentials: vault result not delivered: {error}");
        }
    });
    rx.recv_timeout(Duration::from_secs(5))
        .ok()
        .flatten()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Creates or replaces a bot's provider connection from server-side code that
/// has no signed-in owner — the bot template provisioner that stores a
/// BotFather token during deployment.
///
/// It writes exactly what the Integrations form writes (secret envelope at the
/// connection path, non-secret values in the connection row), so the runtime
/// resolver sees one source. Blocking because the provisioning call site is
/// synchronous; the async work is bridged on a short-lived runtime.
pub fn upsert_connection_blocking(
    pool: &DbPool,
    bot_id: Uuid,
    provider: &str,
    auth_kind: &str,
    display_name: &str,
    secrets: &Value,
    configuration: &Value,
) -> Result<Uuid, String> {
    let manager = botcoresecrets::manager::SecretsManager::get_clone()
        .map_err(|error| format!("vault unavailable: {error}"))?;
    let vault = crate::secrets::ConnectionVault::new(manager);
    let pool = pool.clone();
    let provider = provider.to_string();
    let auth_kind = auth_kind.to_string();
    let display_name = display_name.to_string();
    let secrets = secrets.clone();
    let configuration = configuration.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        let result = match runtime {
            Ok(runtime) => runtime.block_on(async move {
                upsert_connection(
                    &pool,
                    &vault,
                    bot_id,
                    &provider,
                    &auth_kind,
                    &display_name,
                    &secrets,
                    &configuration,
                )
                .await
            }),
            Err(error) => Err(crate::error::IntegrationError::Storage(format!(
                "runtime unavailable: {error}"
            ))),
        };
        if let Err(error) = tx.send(result) {
            log::warn!("integration credentials: provisioning result not delivered: {error}");
        }
    });
    rx.recv_timeout(Duration::from_secs(10))
        .map_err(|_| "connection provisioning timed out".to_string())?
        .map_err(|error| error.to_string())
}

async fn upsert_connection(
    pool: &DbPool,
    vault: &crate::secrets::ConnectionVault,
    bot_id: Uuid,
    provider: &str,
    auth_kind: &str,
    display_name: &str,
    secrets: &Value,
    configuration: &Value,
) -> Result<Uuid, crate::error::IntegrationError> {
    let scope = crate::scope::resolve_scope_parts(pool, Uuid::nil(), bot_id)?;
    let existing = {
        let mut conn = pool.get()?;
        let row = diesel::sql_query(ACTIVE_CONNECTION_SQL)
            .bind::<SqlUuid, _>(bot_id)
            .bind::<Text, _>(provider)
            .get_result::<ActiveConnectionRow>(&mut conn)
            .optional()?;
        match row {
            Some(row) => {
                if row.owner_user_id != scope.owner_user_id() {
                    return Err(crate::error::IntegrationError::UnauthorizedScope);
                }
                let vault_path = resolve_active_vault_path(&mut conn, &row)?;
                Some((row, vault_path))
            }
            None => None,
        }
    };
    match existing {
        Some((row, vault_path)) => {
            let mut envelope = match vault.load_strict(&vault_path).await {
                Ok(value) if value.is_object() => value,
                Ok(_) | Err(_) => Value::Object(serde_json::Map::new()),
            };
            if let (Some(envelope), Some(new_secrets)) = (envelope.as_object_mut(), secrets.as_object())
            {
                for (key, value) in new_secrets {
                    envelope.insert(key.clone(), value.clone());
                }
            } else if !secrets.is_null() {
                envelope = secrets.clone();
            }
            vault.store_at(&vault_path, &envelope).await?;
            let mut conn = pool.get()?;
            diesel::sql_query(
                "UPDATE integration_connections \
                 SET configuration = configuration || $2::jsonb, updated_at = NOW() \
                 WHERE id = $1",
            )
            .bind::<SqlUuid, _>(row.id)
            .bind::<Jsonb, _>(configuration)
            .execute(&mut conn)?;
            log::info!("integration credentials: refreshed '{provider}' connection for bot {bot_id}");
            Ok(row.id)
        }
        None => {
            let connection_id = Uuid::new_v4();
            let legacy_vault_path =
                crate::secrets::build_connection_path(&scope, connection_id);
            let item_id = Uuid::new_v4();
            let item_path = vault.store_vault_item_secret(item_id, secrets).await?;
            let item_name = crate::credential_ref::credential_item_name(display_name, provider);
            let secret_present = secrets
                .as_object()
                .map(|envelope| !envelope.is_empty())
                .unwrap_or(false);
            let mut conn = pool.get()?;
            if let Err(error) = crate::credential_store::insert_integration_vault_item(
                &mut conn,
                &scope,
                item_id,
                &item_name,
                provider,
                &item_path,
                secret_present,
            ) {
                drop(conn);
                if let Err(cleanup) = vault.delete_vault_item_secret(item_id).await {
                    log::error!("integration credentials: orphan item cleanup failed: {cleanup:?}");
                }
                return Err(error);
            }
            crate::credential_store::audit_vault_event(
                &mut conn,
                crate::credential_store::VaultAuditEvent {
                    org_id: scope.org_id,
                    item_id: Some(item_id),
                    actor_user_id: Some(scope.owner_user_id()),
                    actor_email: None,
                    action: "create",
                    allowed: true,
                    reason: Some("runtime_provisioning"),
                    metadata: serde_json::json!({
                        "source": "integration_runtime",
                        "provider": provider,
                        "connection_id": connection_id.to_string(),
                    }),
                },
            );
            let config = crate::credential_ref::with_vault_reference(configuration, item_id);
            let status = crate::repository::insert(
                &mut conn,
                &scope,
                &crate::repository::NewConnectionInsert {
                    connection_id,
                    provider_slug: provider,
                    display_name,
                    auth_kind,
                    vault_path: &legacy_vault_path,
                    granted_scopes: &Value::Array(Vec::new()),
                    configuration: &config,
                    visibility: "branch",
                    expires_at: None,
                },
            );
            if let Err(error) = status {
                let removed = crate::credential_store::delete_vault_item_record(
                    &mut conn,
                    scope.org_id,
                    item_id,
                );
                drop(conn);
                match removed {
                    Ok(true) => {
                        if let Err(cleanup) = vault.delete_vault_item_secret(item_id).await {
                            log::error!("integration credentials: orphan item cleanup failed: {cleanup:?}");
                        }
                    }
                    Ok(false) => {}
                    Err(cleanup) => log::error!("Vault metadata cleanup failed: {cleanup:?}"),
                }
                return Err(error);
            }
            log::info!("integration credentials: created '{provider}' connection for bot {bot_id}");
            Ok(connection_id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// The 29 keys the issue names, in its own grouping (#3235).
    const ISSUE_KEYS: [&str; 29] = [
        "whatsapp_api_key",
        "whatsapp_api_url",
        "whatsapp_app_secret",
        "whatsapp_business_account_id",
        "whatsapp_phone_number_id",
        "whatsapp_verify_token",
        "telegram-bot-token",
        "teams-app-id",
        "teams-app-password",
        "teams-bot-id",
        "teams-tenant-id",
        "teams-service-url",
        "instagram-access-token",
        "instagram-account-id",
        "instagram-page-id",
        "twilio-account-sid",
        "twilio-auth-token",
        "twilio-from-number",
        "vonage-api-key",
        "vonage-api-secret",
        "vonage-from-number",
        "messagebird-api-key",
        "messagebird-originator",
        "aws-access-key",
        "aws-secret-key",
        "aws-region",
        "weather-api-key",
        "openai-key",
        "anthropic-key",
    ];

    #[test]
    fn every_issue_key_maps_to_a_provider_field() {
        for issue_key in ISSUE_KEYS {
            let row = legacy_provider_key(issue_key)
                .unwrap_or_else(|| panic!("{issue_key} has no provider field"));
            assert!(!row.provider.is_empty(), "{issue_key} provider");
            assert!(!row.field().is_empty(), "{issue_key} field");
            assert!(is_provider_credential(issue_key));
        }
    }

    #[test]
    fn the_table_is_lowercase_unique_and_case_insensitive() {
        let mut seen = HashSet::new();
        for row in LEGACY_PROVIDER_KEYS {
            assert_eq!(row.key, row.key.to_lowercase(), "{} must be lowercase", row.key);
            assert!(seen.insert(row.key), "{} is listed twice", row.key);
            assert!(!row.fields.is_empty(), "{} needs a field", row.key);
            assert_eq!(
                legacy_provider_key(&row.key.to_uppercase()).map(|found| found.key),
                Some(row.key),
                "{} must resolve case-insensitively",
                row.key
            );
        }
    }

    #[test]
    fn aliases_point_at_the_canonical_field() {
        let canonical = legacy_provider_key("whatsapp_api_key").expect("canonical row");
        let alias = legacy_provider_key("whatsapp-api-key").expect("alias row");
        assert_eq!(canonical.provider, alias.provider);
        assert_eq!(canonical.field(), alias.field());
        assert_eq!(canonical.field(), "api_key");
        // An OAuth exchange stores `token`; the alias list keeps that readable.
        let instagram = legacy_provider_key("instagram-access-token").expect("instagram row");
        assert!(instagram.fields.contains(&"token"));
        // Anthropic is served by the `claude` catalog provider.
        assert_eq!(
            legacy_provider_key("anthropic-key").map(|row| row.provider),
            Some("claude")
        );
    }

    #[test]
    fn keys_owned_by_other_surfaces_are_not_provider_credentials() {
        for key in ["llm-model", "history-limit", "locale", "bot-name", ""] {
            assert!(!is_provider_credential(key), "{key} is not a provider key");
            assert!(legacy_provider_key(key).is_none());
        }
    }
}
