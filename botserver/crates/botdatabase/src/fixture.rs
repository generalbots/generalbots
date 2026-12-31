//! Deterministic, idempotent Database app fixture (#4736).
//!
//! The fixture creates a small sample table in the caller's bot database and
//! two read-only saved queries in the platform database. Every row id is
//! derived from the branch id and fixture key, and every insert uses
//! `ON CONFLICT (id) DO NOTHING`, so reruns never duplicate rows and two
//! branches never collide. Real tenants only receive the fixture when an
//! administrator explicitly calls `POST /api/database/fixture`.

use diesel::prelude::*;
use diesel::sql_types::{Bool, Integer, Nullable, Text, Uuid as SqlUuid};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Dedicated sample branch (mirrors `botsampledata::sample::SAMPLE_BRANCH_ID`).
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
/// Dedicated sample bot bound to the sample branch.
pub const SAMPLE_BOT_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004);
/// Primary demo user of the sample tenant.
pub const SAMPLE_USER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010);

/// Stable fixture version returned by the explicit seed action.
pub const FIXTURE_VERSION: &str = "database-mvp-v1";
/// Committed deterministic fixture document.
pub const FIXTURE_DOCUMENT: &str =
    include_str!("../fixtures/database_mvp_4736.json");

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseFixture {
    pub issue: u32,
    pub fixture: String,
    pub sample_table: String,
    pub columns: Vec<FixtureColumn>,
    pub rows: Vec<FixtureRow>,
    pub saved_queries: Vec<FixtureSavedQuery>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FixtureColumn {
    pub name: String,
    #[serde(rename = "type")]
    pub col_type: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FixtureRow {
    pub key: String,
    pub name: String,
    pub quantity: i32,
    pub status: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FixtureSavedQuery {
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    pub query_text: String,
    #[serde(default)]
    pub is_shared: Option<bool>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct SeedOutcome {
    pub fixture: String,
    pub branch_id: String,
    pub bot_id: String,
    pub table: String,
    pub inserted_rows: usize,
    pub saved_queries_inserted: usize,
}

impl SeedOutcome {
    pub fn total_inserted(&self) -> usize {
        self.inserted_rows + self.saved_queries_inserted
    }
}

/// Deterministic fixture UUID in the same `gb-sample` namespace as the other
/// app packs; includes the branch so two branches never collide.
pub fn fixture_id(branch: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:database:{key}").as_bytes(),
    )
}

pub fn fixture_row_id(branch: Uuid, key: &str) -> Uuid {
    fixture_id(branch, &format!("row:{key}"))
}

pub fn fixture_saved_query_id(branch: Uuid, key: &str) -> Uuid {
    fixture_id(branch, &format!("saved-query:{key}"))
}

pub fn load_fixture() -> Result<DatabaseFixture, String> {
    let fixture: DatabaseFixture =
        serde_json::from_str(FIXTURE_DOCUMENT).map_err(|error| error.to_string())?;
    if fixture.fixture != FIXTURE_VERSION {
        return Err(format!(
            "fixture version mismatch: expected {FIXTURE_VERSION}, found {}",
            fixture.fixture
        ));
    }
    if fixture.issue != 4736 {
        return Err(format!("fixture issue mismatch: {}", fixture.issue));
    }
    Ok(fixture)
}

fn safe_identifier(raw: &str, label: &str) -> Result<String, String> {
    let safe = botcore::shared::sql_guard::sanitize_identifier(raw);
    if safe.is_empty() || safe != raw {
        return Err(format!("invalid fixture {label}: {raw}"));
    }
    Ok(safe)
}

fn safe_type_fragment(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed.chars().all(|ch| {
            ch.is_ascii_alphanumeric()
                || matches!(ch, '_' | ' ' | '(' | ')' | ',' | '[' | ']')
        })
    {
        return Err(format!("invalid fixture column type: {raw}"));
    }
    Ok(trimmed.to_string())
}

fn create_table_sql(fixture: &DatabaseFixture) -> Result<String, String> {
    let table = safe_identifier(&fixture.sample_table, "table")?;
    if fixture.columns.is_empty() {
        return Err("fixture table needs at least one column".to_string());
    }
    let mut definitions = Vec::with_capacity(fixture.columns.len());
    for column in &fixture.columns {
        let name = safe_identifier(&column.name, "column")?;
        let data_type = safe_type_fragment(&column.col_type)?;
        definitions.push(format!("{name} {data_type}"));
    }
    Ok(format!(
        "CREATE TABLE IF NOT EXISTS {table} ({})",
        definitions.join(", ")
    ))
}

/// Seeds the deterministic sample table into the bot database and the sample
/// saved queries into the platform database.
///
/// Safe to call repeatedly: all inserts are keyed by branch-derived UUIDs with
/// `ON CONFLICT (id) DO NOTHING`.
pub fn ensure_rows(
    main_conn: &mut PgConnection,
    bot_conn: &mut PgConnection,
    branch: Uuid,
    bot_id: Uuid,
    user_id: Uuid,
) -> Result<SeedOutcome, String> {
    let fixture = load_fixture()?;
    let table = safe_identifier(&fixture.sample_table, "table")?;
    let create_sql = create_table_sql(&fixture)?;

    diesel::sql_query(create_sql)
        .execute(bot_conn)
        .map_err(|error| format!("create sample table: {error}"))?;
    // Existing branches may have created the sample table before the id
    // default was part of the fixture. Adding the default is idempotent and
    // lets the Database admin UI insert new rows without supplying a UUID.
    diesel::sql_query(format!(
        "ALTER TABLE {table} ALTER COLUMN id SET DEFAULT gen_random_uuid()"
    ))
    .execute(bot_conn)
    .map_err(|error| format!("set sample table id default: {error}"))?;

    let insert_row_sql = format!(
        "INSERT INTO {table} (id, name, quantity, status) \
         VALUES ($1, $2, $3, $4) ON CONFLICT (id) DO NOTHING"
    );
    let mut inserted_rows = 0usize;
    for row in &fixture.rows {
        let id = fixture_row_id(branch, &row.key);
        let affected = diesel::sql_query(&insert_row_sql)
            .bind::<SqlUuid, _>(id)
            .bind::<Text, _>(&row.name)
            .bind::<Integer, _>(row.quantity)
            .bind::<Text, _>(&row.status)
            .execute(bot_conn)
            .map_err(|error| format!("insert sample row {}: {error}", row.key))?;
        if affected > 0 {
            inserted_rows += 1;
        }
    }

    let insert_query_sql =
        "INSERT INTO database_saved_queries \
         (id, bot_id, user_id, name, query_text, description, is_shared, branch_id, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING";
    let mut saved_queries_inserted = 0usize;
    for query in &fixture.saved_queries {
        let id = fixture_saved_query_id(branch, &query.key);
        let affected = diesel::sql_query(insert_query_sql)
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(bot_id)
            .bind::<SqlUuid, _>(user_id)
            .bind::<Text, _>(&query.name)
            .bind::<Text, _>(&query.query_text)
            .bind::<Nullable<Text>, _>(query.description.as_deref())
            .bind::<Bool, _>(query.is_shared.unwrap_or(false))
            .bind::<SqlUuid, _>(branch)
            .execute(main_conn)
            .map_err(|error| format!("insert saved query {}: {error}", query.key))?;
        if affected > 0 {
            saved_queries_inserted += 1;
        }
    }

    Ok(SeedOutcome {
        fixture: FIXTURE_VERSION.to_string(),
        branch_id: branch.to_string(),
        bot_id: bot_id.to_string(),
        table,
        inserted_rows,
        saved_queries_inserted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_document_is_deterministic_and_read_only() {
        let fixture = match load_fixture() {
            Ok(value) => value,
            Err(error) => panic!("fixture must parse: {error}"),
        };
        assert_eq!(fixture.issue, 4736);
        assert_eq!(fixture.fixture, FIXTURE_VERSION);
        assert_eq!(fixture.sample_table, "database_sample_items");
        assert_eq!(fixture.rows.len(), 3);
        assert_eq!(fixture.saved_queries.len(), 2);
        for query in &fixture.saved_queries {
            let upper = query.query_text.to_ascii_uppercase();
            assert!(upper.starts_with("SELECT "), "{} must stay read-only", query.key);
            for keyword in ["INSERT", "UPDATE", "DELETE", "DROP", "ALTER", "TRUNCATE"] {
                assert!(
                    !upper.contains(keyword),
                    "{} must not contain {keyword}",
                    query.key
                );
            }
        }
    }

    #[test]
    fn fixture_ids_are_deterministic_and_branch_scoped() {
        let branch_a = Uuid::new_v4();
        let branch_b = Uuid::new_v4();
        assert_eq!(
            fixture_saved_query_id(branch_a, "all-sample-items"),
            fixture_saved_query_id(branch_a, "all-sample-items")
        );
        assert_ne!(
            fixture_saved_query_id(branch_a, "all-sample-items"),
            fixture_saved_query_id(branch_b, "all-sample-items")
        );
        assert_ne!(
            fixture_row_id(branch_a, "sample-widget"),
            fixture_saved_query_id(branch_a, "all-sample-items")
        );
    }

    #[test]
    fn create_table_sql_rejects_unsafe_fixture_identifiers() {
        let mut fixture = match load_fixture() {
            Ok(value) => value,
            Err(error) => panic!("fixture must parse: {error}"),
        };
        fixture.sample_table = "items; DROP TABLE users".to_string();
        assert!(create_table_sql(&fixture).is_err());
        fixture.sample_table = "database_sample_items".to_string();
        fixture.columns[0].col_type = "UUID); DROP TABLE users".to_string();
        assert!(create_table_sql(&fixture).is_err());
    }
}
