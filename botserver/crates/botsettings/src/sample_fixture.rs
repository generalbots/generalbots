//! Deterministic, idempotent Settings sample fixture (#4773).
//!
//! Seeds the three MVP use cases for the dedicated sample tenant:
//!   * `user_preferences` — theme, locale, wallpaper and regional formats;
//!   * RBAC — admin/user roles, groups, permissions and assignments;
//!   * a non-secret AI account state (expired, no credential fields),
//!     one active app permission grant and one personal memory note.
//!
//! Every insertion is guarded by an existence check and every id is derived
//! from the fixed sample UUID namespace, so rerunning never duplicates rows
//! and a real tenant's rows are never read or mutated. Callers pass the sample
//! tenant scope resolved by `botsampledata::ensure_sample_scope`; no real PII,
//! secrets, outbound sends or paid model calls are involved.

mod rbac;

use diesel::sql_types::{Bool, Text, Uuid as SqlUuid};
use diesel::{Connection, PgConnection, RunQueryDsl};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::settings_preferences;

/// Deterministic member user id matching `botsampledata`'s `alice@sample.com`.
pub const SAMPLE_MEMBER_USER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0011);
pub const SAMPLE_ORG_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002);
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
pub const SAMPLE_BOT_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004);
pub const SAMPLE_ADMIN_USER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010);

/// Sample preference values (ids/format codes, not prose).
pub const SAMPLE_LOCALE: &str = "en";
pub const SAMPLE_WALLPAPER: &str = "mountains";
pub const SAMPLE_DATE_FORMAT: &str = "YYYY-MM-DD";
pub const SAMPLE_TIME_FORMAT: &str = "24h";
pub const SAMPLE_FIRST_DAY: &str = "monday";
pub const SAMPLE_DISPLAY_NAME: &str = "Sample User";
pub const SAMPLE_AI_PROVIDER: &str = "claude-code";

/// Fixed tenant/branch scope plus the two users the fixture assigns roles to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SampleSettingsScope {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub admin_user_id: Uuid,
    pub member_user_id: Uuid,
}

impl SampleSettingsScope {
    /// Builds the fixture scope from the sample tenant's resolved ids. The
    /// member defaults to the deterministic `alice@sample.com` id.
    pub fn for_sample_tenant(
        org_id: Uuid,
        branch_id: Uuid,
        bot_id: Uuid,
        admin_user_id: Uuid,
    ) -> Self {
        Self {
            org_id,
            branch_id,
            bot_id,
            admin_user_id,
            member_user_id: SAMPLE_MEMBER_USER_ID,
        }
    }

    /// Rejects nil ids or one account used as both admin and member.
    pub fn validate(&self) -> Result<(), String> {
        for (name, value) in [
            ("org_id", self.org_id),
            ("branch_id", self.branch_id),
            ("bot_id", self.bot_id),
            ("admin_user_id", self.admin_user_id),
            ("member_user_id", self.member_user_id),
        ] {
            if value.is_nil() {
                return Err(format!("sample settings fixture: {name} is nil"));
            }
        }
        if self.admin_user_id == self.member_user_id {
            return Err("sample settings fixture: admin and member users must differ".to_string());
        }
        if self.org_id != SAMPLE_ORG_ID
            || self.branch_id != SAMPLE_BRANCH_ID
            || self.bot_id != SAMPLE_BOT_ID
            || self.admin_user_id != SAMPLE_ADMIN_USER_ID
            || self.member_user_id != SAMPLE_MEMBER_USER_ID
        {
            return Err("sample settings fixture: scope is not the dedicated sample tenant".to_string());
        }
        Ok(())
    }
}

fn sample_id(name: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_DNS,
        format!("gb-sample-settings:{name}").as_bytes(),
    )
}

#[derive(Debug, diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

#[derive(Debug, diesel::QueryableByName)]
struct BoolRow {
    #[diesel(sql_type = Bool)]
    present: bool,
}

enum FixtureTxError {
    Database(diesel::result::Error),
    Fixture(String),
}

impl From<diesel::result::Error> for FixtureTxError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Database(error)
    }
}

impl FixtureTxError {
    fn into_message(self) -> String {
        match self {
            Self::Database(error) => format!("sample settings fixture transaction failed: {error}"),
            Self::Fixture(message) => message,
        }
    }
}

fn table_exists(conn: &mut PgConnection, name: &str) -> Result<bool, String> {
    diesel::sql_query("SELECT to_regclass($1) IS NOT NULL AS present")
        .bind::<Text, _>(name)
        .get_result::<BoolRow>(conn)
        .map(|row| row.present)
        .map_err(|error| format!("sample settings fixture: to_regclass failed: {error}"))
}

fn user_exists(conn: &mut PgConnection, user_id: Uuid) -> Result<bool, String> {
    diesel::sql_query("SELECT EXISTS(SELECT 1 FROM users WHERE id = $1) AS present")
        .bind::<SqlUuid, _>(user_id)
        .get_result::<BoolRow>(conn)
        .map(|row| row.present)
        .map_err(|error| format!("sample settings fixture: user probe failed: {error}"))
}

fn user_is_sample_member(conn: &mut PgConnection, user_id: Uuid) -> Result<bool, String> {
    diesel::sql_query(
        "SELECT EXISTS(SELECT 1 FROM user_organizations \
         WHERE user_id = $1 AND org_id = $2) AS present",
    )
    .bind::<SqlUuid, _>(user_id)
    .bind::<SqlUuid, _>(SAMPLE_ORG_ID)
    .get_result::<BoolRow>(conn)
    .map(|row| row.present)
    .map_err(|error| format!("sample settings fixture: membership probe failed: {error}"))
}

fn include_member_assignment(user_exists: bool, is_sample_member: bool) -> bool {
    user_exists && is_sample_member
}

fn seed_preference(
    conn: &mut PgConnection,
    user_id: Uuid,
    key: &str,
    value: &Value,
) -> Result<(), String> {
    let encoded = value.to_string();
    diesel::sql_query(
        "INSERT INTO user_preferences \
            (id, user_id, preference_key, preference_value, created_at, updated_at) \
         SELECT $1, $2, $3, $4::jsonb, NOW(), NOW() \
         WHERE NOT EXISTS ( \
           SELECT 1 FROM user_preferences WHERE user_id = $2 AND preference_key = $3)",
    )
    .bind::<SqlUuid, _>(sample_id(&format!("pref:{user_id}:{key}")))
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(key)
    .bind::<Text, _>(&encoded)
    .execute(conn)
    .map(|_| ())
    .map_err(|error| format!("sample settings fixture: preference {key} failed: {error}"))
}

fn seed_preferences(conn: &mut PgConnection, user_id: Uuid) -> Result<(), String> {
    let theme = json!({"scheme": "light", "accent": "default", "custom": null});
    let checked_theme = settings_preferences::normalize_theme(&theme)
        .map_err(|_| "sample settings fixture: sample theme is invalid".to_string())?;
    for (key, value) in [
        ("theme", checked_theme),
        ("locale", json!(SAMPLE_LOCALE)),
        ("wallpaper", json!(SAMPLE_WALLPAPER)),
        ("date_format", json!(SAMPLE_DATE_FORMAT)),
        ("time_format", json!(SAMPLE_TIME_FORMAT)),
        ("first_day", json!(SAMPLE_FIRST_DAY)),
        ("display_name", json!(SAMPLE_DISPLAY_NAME)),
    ] {
        seed_preference(conn, user_id, key, &value)?;
    }
    Ok(())
}

fn seed_ai_account(conn: &mut PgConnection, scope: &SampleSettingsScope) -> Result<(), String> {
    if !table_exists(conn, "user_llm_accounts")? {
        log::warn!(
            "sample settings fixture: user_llm_accounts table absent; AI account state skipped"
        );
        return Ok(());
    }
    // Expired, with no e-mail, token, vault path or VM name: an honest state
    // that shows the provider without pretending it is connected.
    diesel::sql_query(
        "INSERT INTO user_llm_accounts \
            (id, user_id, provider, status, account_email, plan, vm_name, vault_path, metadata, created_at, updated_at) \
         SELECT $1, $2, $3, 'expired', NULL, 'sample', NULL, NULL, \
                jsonb_build_object('sample_fixture', true), NOW(), NOW() \
         WHERE EXISTS (SELECT 1 FROM users WHERE id = $2) \
           AND NOT EXISTS ( \
             SELECT 1 FROM user_llm_accounts WHERE user_id = $2 AND provider = $3)",
    )
    .bind::<SqlUuid, _>(sample_id(&format!(
        "ai-account:{}:{SAMPLE_AI_PROVIDER}",
        scope.admin_user_id
    )))
    .bind::<SqlUuid, _>(scope.admin_user_id)
    .bind::<Text, _>(SAMPLE_AI_PROVIDER)
    .execute(conn)
    .map_err(|error| format!("sample settings fixture: AI account failed: {error}"))?;
    Ok(())
}

fn seed_app_permission(conn: &mut PgConnection, scope: &SampleSettingsScope) -> Result<(), String> {
    if !table_exists(conn, "app_permissions")? {
        log::warn!("sample settings fixture: app_permissions table absent; grant skipped");
        return Ok(());
    }
    diesel::sql_query(
        "INSERT INTO app_permissions \
            (id, user_id, org_id, branch_id, app_id, action_class, scope, granted, granted_via, expires_at, granted_at) \
         SELECT $1, $2, $3, $4, 'tickets', 'read', '{\"kind\":\"always\"}'::jsonb, \
                true, 'sample', NULL, NOW() \
         WHERE EXISTS (SELECT 1 FROM users WHERE id = $2) \
           AND NOT EXISTS ( \
             SELECT 1 FROM app_permissions \
             WHERE user_id = $2 AND app_id = 'tickets' AND action_class = 'read')",
    )
    .bind::<SqlUuid, _>(sample_id(&format!(
        "app-grant:{}:tickets:read",
        scope.admin_user_id
    )))
    .bind::<SqlUuid, _>(scope.admin_user_id)
    .bind::<SqlUuid, _>(scope.org_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .execute(conn)
    .map_err(|error| format!("sample settings fixture: app grant failed: {error}"))?;
    Ok(())
}

fn seed_memory(conn: &mut PgConnection, scope: &SampleSettingsScope) -> Result<(), String> {
    if !table_exists(conn, "chat_preferences")? {
        log::warn!("sample settings fixture: chat_preferences table absent; memory skipped");
        return Ok(());
    }
    let present: BoolRow = diesel::sql_query(
        "SELECT EXISTS( \
           SELECT 1 FROM chat_preferences \
           WHERE user_id = $1 AND memory_key = 'sample-note' AND bot_id = $2 \
         ) AS present",
    )
    .bind::<SqlUuid, _>(scope.admin_user_id)
    .bind::<SqlUuid, _>(scope.bot_id)
    .get_result(conn)
    .map_err(|error| format!("sample settings fixture: memory probe failed: {error}"))?;
    if present.present {
        return Ok(());
    }
    match crate::memory_store::save(
        conn,
        scope.admin_user_id,
        Some(scope.bot_id),
        "sample-note",
        "Sample workspace: prefers concise answers and ISO dates.",
    ) {
        Ok(_) => Ok(()),
        Err(error) => Err(format!("sample settings fixture: memory note failed: {error}")),
    }
}

/// Seed every Settings MVP fixture row for the sample tenant. Idempotent:
/// rerunning leaves existing rows untouched and never creates duplicates. All
/// fixture writes commit together; any collision or write error rolls them
/// back as one transaction.
pub fn seed_sample_fixture(
    conn: &mut PgConnection,
    scope: &SampleSettingsScope,
) -> Result<(), String> {
    scope.validate()?;
    conn.transaction::<(), FixtureTxError, _>(|conn| {
        if !user_exists(conn, scope.admin_user_id).map_err(FixtureTxError::Fixture)?
            || !user_is_sample_member(conn, scope.admin_user_id)
                .map_err(FixtureTxError::Fixture)?
        {
            return Err(FixtureTxError::Fixture(
                "sample settings fixture: admin is not a member of the sample organization"
                    .to_string(),
            ));
        }
        let member_exists = user_exists(conn, scope.member_user_id)
            .map_err(FixtureTxError::Fixture)?;
        let member_in_sample_org = if member_exists {
            user_is_sample_member(conn, scope.member_user_id).map_err(FixtureTxError::Fixture)?
        } else {
            false
        };
        let include_member = include_member_assignment(member_exists, member_in_sample_org);

        seed_preferences(conn, scope.admin_user_id).map_err(FixtureTxError::Fixture)?;
        rbac::seed_rbac(conn, scope, include_member).map_err(FixtureTxError::Fixture)?;
        seed_ai_account(conn, scope).map_err(FixtureTxError::Fixture)?;
        seed_app_permission(conn, scope).map_err(FixtureTxError::Fixture)?;
        seed_memory(conn, scope).map_err(FixtureTxError::Fixture)?;
        Ok(())
    })
    .map_err(FixtureTxError::into_message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_scope() -> SampleSettingsScope {
        SampleSettingsScope::for_sample_tenant(
            Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002),
            Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003),
            Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004),
            Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010),
        )
    }

    #[test]
    fn sample_scope_is_complete_and_distinct() {
        let scope = valid_scope();
        assert!(scope.validate().is_ok());
        assert_ne!(scope.admin_user_id, scope.member_user_id);
        assert!(!scope.org_id.is_nil());
        assert!(!scope.branch_id.is_nil());
    }

    #[test]
    fn missing_or_out_of_scope_member_is_not_assigned() {
        assert!(!include_member_assignment(false, false));
        assert!(!include_member_assignment(true, false));
        assert!(include_member_assignment(true, true));
    }

    #[test]
    fn nil_and_same_user_scopes_are_rejected() {
        let mut scope = valid_scope();
        scope.branch_id = Uuid::nil();
        assert!(scope.validate().is_err());
        let mut scope = valid_scope();
        scope.member_user_id = scope.admin_user_id;
        assert!(scope.validate().is_err());
    }

    #[test]
    fn non_sample_tenant_scope_is_rejected() {
        let mut scope = valid_scope();
        scope.org_id = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0099);
        assert!(scope.validate().is_err());
    }

    #[test]
    fn sample_preference_values_pass_validation() {
        for (key, value) in [
            ("locale", json!(SAMPLE_LOCALE)),
            ("wallpaper", json!(SAMPLE_WALLPAPER)),
            ("date_format", json!(SAMPLE_DATE_FORMAT)),
            ("time_format", json!(SAMPLE_TIME_FORMAT)),
            ("first_day", json!(SAMPLE_FIRST_DAY)),
        ] {
            let text = value.as_str().unwrap_or_default();
            assert!(!text.is_empty(), "{key} sample value must not be empty");
        }
        assert!(settings_preferences::LOCALES.contains(&SAMPLE_LOCALE));
        assert!(settings_preferences::WALLPAPERS.contains(&SAMPLE_WALLPAPER));
    }

    #[test]
    fn sample_ids_are_deterministic_and_distinct() {
        let a = sample_id("role:admin");
        let b = sample_id("group:sample-team");
        assert_eq!(a, sample_id("role:admin"));
        assert_ne!(a, b);
        assert_ne!(a, SAMPLE_MEMBER_USER_ID);
    }
}
