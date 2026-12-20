//! migrations - extracted from bootstrap.rs

use diesel::migration::{MigrationSource, MigrationVersion};
use diesel::prelude::*;
use diesel::sql_query;
use diesel_migrations::{embed_migrations, EmbeddedMigrations, MigrationHarness};

const MIGRATIONS: EmbeddedMigrations = embed_migrations!("migrations/");

/// Diesel 2.x computes a migration's version by stripping dashes from the
/// directory name (`version_from_string`). Databases migrated by older diesel
/// releases stored the full directory name (e.g. `6.0.0-01-core`), so those
/// rows never match the embedded versions and every migration is treated as
/// pending again — the very first one then fails with "relation already exists".
/// Normalize legacy version strings once so `run_pending_migrations` sees the
/// already-applied migrations and only runs genuinely new ones.
pub fn run_diesel_migrations(
    conn: &mut PgConnection,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    if let Err(e) =
        sql_query("UPDATE __diesel_schema_migrations SET version = replace(version, '-', '')")
            .execute(conn)
    {
        log::warn!("Failed to normalize migration versions (continuing): {}", e);
    }

    // Diesel sorts migration versions as strings. That makes `6.10.x` run
    // before `6.9.x`, even when the latter creates tables and indexes required
    // by the former. Keep the on-disk names stable and apply pending work in
    // numeric component order instead.
    let result = (|| {
        let applied: std::collections::HashSet<String> = conn
            .applied_migrations()?
            .into_iter()
            .map(|version| version.to_string())
            .collect();
        let mut pending =
            <EmbeddedMigrations as MigrationSource<diesel::pg::Pg>>::migrations(&MIGRATIONS)?
                .into_iter()
                .filter(|migration| !applied.contains(&migration.name().version().to_string()))
                .collect::<Vec<_>>();
        pending.sort_by_key(|migration| semantic_migration_key(&migration.name().to_string()));

        let mut applied_versions = Vec::with_capacity(pending.len());
        for migration in pending {
            applied_versions.push(conn.run_migration(&*migration)?);
        }
        Ok::<Vec<MigrationVersion<'static>>, Box<dyn std::error::Error + Send + Sync>>(
            applied_versions,
        )
    })();

    match result {
        Ok(applied) => {
            if applied.is_empty() {
                log::info!("All migrations already applied");
            } else {
                log::info!("Applied {} migration(s)", applied.len());
            }
            Ok(())
        }
        Err(e) => {
            log::error!(
                "Migration pipeline failed; refusing to continue with a partial schema: {}",
                e
            );
            Err(e)
        }
    }
}

fn semantic_migration_key(name: &str) -> Vec<u64> {
    // The historical product extension predates its base tables numerically.
    // Keep deployed migration IDs intact, but apply it immediately after the
    // products and product_variants definitions on new installations.
    if name == "6.0.2-01-core" {
        return vec![6, 0, 10, 1];
    }
    name.split_once('-')
        .map(|(version, _)| version)
        .unwrap_or(name)
        .split('.')
        .map(|part| part.parse::<u64>().unwrap_or(u64::MAX))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{semantic_migration_key, MIGRATIONS};

    #[test]
    fn product_tables_precede_their_extensions() {
        assert!(semantic_migration_key("6.0.10-01-products") < semantic_migration_key("6.0.2-01-core"));
    }
    use diesel::migration::MigrationSource;
    use diesel_migrations::EmbeddedMigrations;

    /// #3631 — the tenant backfill must ship inside the binary, otherwise the
    /// runtime runner can never mark legacy dashboards as pending.
    #[test]
    fn dashboard_branch_backfill_is_embedded() {
        let migrations =
            <EmbeddedMigrations as MigrationSource<diesel::pg::Pg>>::migrations(&MIGRATIONS)
                .expect("embedded migrations load");
        assert!(
            migrations
                .iter()
                .any(|m| m.name().to_string() == "6.9.60-dashboard-branch-backfill"),
            "6.9.60-dashboard-branch-backfill is missing from embedded migrations"
        );
    }

    #[test]
    fn semantic_order_places_nine_before_ten() {
        assert!(
            semantic_migration_key("6.9.100-saas-providers-and-accounts").as_slice()
                < semantic_migration_key("6.10.0-provider-commercial-workspace").as_slice()
        );
    }
}
