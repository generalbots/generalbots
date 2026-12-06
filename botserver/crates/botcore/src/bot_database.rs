//! Bot Database Management Module
//!
//! This module handles per-bot database management, including:
//! - Getting bot database names from the bots table
//! - Creating connection pools to bot-specific databases
//! - Ensuring bot databases exist and are properly initialized
//! - Syncing bot databases on server startup
//!
//! #3281 — a tenant pool is admitted through the deployment-wide
//! [`ConnectionBudget`]: requesting a pool the budget cannot hold is refused
//! with `db_connection_budget_exhausted` instead of silently opening more
//! connections, and the pool cache is LRU-bounded so inactive tenants hand
//! their connections back.

use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use log::info;
use std::sync::Arc;

use crate::db_budget::{ConnectionBudget, PoolCache};

mod naming;

/// Cache for bot database connection pools
pub struct BotDatabaseManager {
    /// Main database pool (for accessing bots table)
    main_pool: DbPool,
    /// Budget-aware, LRU-bounded cache of per-bot pools (#3281)
    pools: Arc<PoolCache<Uuid>>,
    /// Deployment-wide connection ledger this manager charges against
    budget: Arc<ConnectionBudget>,
    /// Base connection URL (without database name)
    base_url: String,
}

#[derive(QueryableByName, Debug)]
pub struct BotDatabaseInfo {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Varchar)]
    pub name: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
    pub database_name: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
    pub branch_slug: Option<String>,
}

#[derive(QueryableByName)]
struct DbExists {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    exists: bool,
}

impl BotDatabaseManager {
    /// Create a new BotDatabaseManager charged against the process-wide
    /// connection budget.
    pub fn new(main_pool: DbPool, database_url: &str) -> Self {
        Self::with_budget(main_pool, database_url, Arc::clone(crate::db_budget::global()))
    }

    /// Create a manager charged against a specific budget (tests and
    /// non-default deployments).
    pub fn with_budget(
        main_pool: DbPool,
        database_url: &str,
        budget: Arc<ConnectionBudget>,
    ) -> Self {
        let base_url = Self::extract_base_url(database_url);
        Self {
            main_pool,
            pools: Arc::new(PoolCache::new(Arc::clone(&budget), "bot")),
            budget,
            base_url,
        }
    }

    /// The ledger this manager charges tenant pools against.
    pub fn budget(&self) -> &Arc<ConnectionBudget> {
        &self.budget
    }

    /// Number of tenant pools currently cached.
    pub fn cached_pool_count(&self) -> usize {
        self.pools.len()
    }

    /// Get the database name for a specific bot
    pub fn get_bot_database_name(
        &self,
        bot_id: Uuid,
    ) -> Result<Option<String>, Box<dyn std::error::Error + Send + Sync>> {
        let mut conn = self.main_pool.get()?;

        let result: Option<BotDatabaseInfo> = sql_query(
            "SELECT b.id, b.name, b.database_name, br.slug AS branch_slug \
             FROM bots b LEFT JOIN branches br ON b.branch_id = br.id \
             WHERE b.id = $1 AND b.is_active = true",
        )
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .get_result(&mut conn)
        .optional()?;

        Ok(result.and_then(|info| info.database_name))
    }

    /// Get or create a connection pool to a bot's specific database.
    ///
    /// A pool the deployment budget cannot hold is refused with the typed
    /// [`crate::db_budget::ConnectionBudgetError`] (reachable through
    /// `db_connection_budget_exhausted`), after the cache has had one chance
    /// to reclaim an idle pool.
    pub fn get_bot_pool(
        &self,
        bot_id: Uuid,
    ) -> Result<DbPool, Box<dyn std::error::Error + Send + Sync>> {
        if let Some(pool) = self.pools.get(&bot_id) {
            return Ok(pool);
        }

        let db_name = self.resolve_database_name(bot_id)?;
        let connections = self.budget.policy().tenant_pool_connections;
        let pool = self.pools.get_or_create(bot_id, connections, || {
            self.create_pool_for_database(&db_name)
                .map_err(|error| error.to_string())
        })?;

        Ok(pool)
    }

    /// Resolves the bot's database name, creating the database on demand.
    fn resolve_database_name(
        &self,
        bot_id: Uuid,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let mut conn = self.main_pool.get()?;
        let bot_info: Option<BotDatabaseInfo> = sql_query(
            "SELECT b.id, b.name, b.database_name, br.slug AS branch_slug \
             FROM bots b LEFT JOIN branches br ON b.branch_id = br.id \
             WHERE b.id = $1 AND b.is_active = true",
        )
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .get_result(&mut conn)
        .optional()?;

        let bot_info = bot_info.ok_or_else(|| format!("Bot {} not found or not active", bot_id))?;
        drop(conn);

        let branch_slug = bot_info.branch_slug.as_deref().unwrap_or("default");
        match bot_info.database_name {
            Some(name) => Ok(name),
            None => {
                info!(
                    "Bot {} ({}) has no database, creating now",
                    bot_info.name, bot_id
                );
                self.ensure_bot_has_database(bot_id, &bot_info.name, branch_slug)
            }
        }
    }

    /// Create a connection pool for a specific database.
    ///
    /// `max_size` comes from the same policy that charges the budget, so a
    /// pool can never reserve fewer connections than it is able to open.
    fn create_pool_for_database(
        &self,
        database_name: &str,
    ) -> Result<DbPool, Box<dyn std::error::Error + Send + Sync>> {
        let database_url = format!("{}/{}", self.base_url, database_name);
        let manager = ConnectionManager::<PgConnection>::new(&database_url);

        let max_size = u32::try_from(self.budget.policy().tenant_pool_connections)
            .unwrap_or(5)
            .max(1);

        Pool::builder()
            .max_size(max_size)
            .min_idle(Some(0))
            .connection_timeout(std::time::Duration::from_secs(5))
            .idle_timeout(Some(std::time::Duration::from_secs(300)))
            .max_lifetime(Some(std::time::Duration::from_secs(1800)))
            .build(manager)
            .map_err(|e| format!("Failed to create pool for database {}: {}", database_name, e).into())
    }

    /// Create a database if it doesn't exist
    pub fn ensure_database_exists(
        &self,
        database_name: &str,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        // #1447 S1 — the sanitized name is interpolated into pg_database
        // text and DDL below; the strict ASCII allowlist replaces the
        // unicode-permissive `is_alphanumeric` filter (unicode digits would
        // pass it and still interpolate into SQL).
        let safe_db_name: String = database_name
            .chars()
            .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
            .collect();

        if safe_db_name.is_empty() || safe_db_name.len() > 63 {
            return Err("Invalid database name".into());
        }
        if let Err(bad) = crate::project_db::assert_safe_db_name(&safe_db_name) {
            return Err(bad.into());
        }

        let mut conn = self.main_pool.get()?;

        // Check if database exists
        let check_query = format!(
            "SELECT EXISTS (SELECT 1 FROM pg_database WHERE datname = '{}') as exists",
            safe_db_name
        );

        let exists = sql_query(&check_query)
            .get_result::<DbExists>(&mut conn)
            .map(|r| r.exists)
            .unwrap_or(false);

        if exists {
            info!("Database {} already exists", safe_db_name);
            return Ok(false); // Already existed
        }

        // Create database
        let create_query = format!("CREATE DATABASE {}", safe_db_name);
        if let Err(e) = sql_query(&create_query).execute(&mut conn) {
            let err_str = e.to_string();
            if err_str.contains("already exists") {
                info!("Database {} already exists (concurrent creation)", safe_db_name);
                return Ok(false);
            }
            return Err(format!("Failed to create database: {}", e).into());
        }

        info!("Created database: {}", safe_db_name);
        Ok(true) // Newly created
    }

    /// Ensure a bot has a database and update the bots table if needed
    pub fn ensure_bot_has_database(
        &self,
        bot_id: Uuid,
        bot_name: &str,
        branch_slug: &str,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        // Check if bot already has a database_name
        let existing_db_name = self.get_bot_database_name(bot_id)?;

        let db_name = if let Some(name) = existing_db_name {
            name
        } else {
            // Generate and set database name
            let new_db_name = Self::generate_database_name(branch_slug, bot_name);
            let mut conn = self.main_pool.get()?;

            sql_query("UPDATE bots SET database_name = $1 WHERE id = $2")
                .bind::<diesel::sql_types::Varchar, _>(&new_db_name)
                .bind::<diesel::sql_types::Uuid, _>(bot_id)
                .execute(&mut conn)?;

            info!("Set database_name for bot {} to {}", bot_id, new_db_name);
            new_db_name
        };

        // Ensure the database exists
        self.ensure_database_exists(&db_name)?;

        Ok(db_name)
    }

    /// Get all active bots and their database info
    pub fn get_all_bots(&self) -> Result<Vec<BotDatabaseInfo>, Box<dyn std::error::Error + Send + Sync>> {
        let mut conn = self.main_pool.get()?;

        let bots: Vec<BotDatabaseInfo> = sql_query(
            "SELECT b.id, b.name, b.database_name, br.slug AS branch_slug \
             FROM bots b LEFT JOIN branches br ON b.branch_id = br.id \
             WHERE b.is_active = true",
        )
        .get_results(&mut conn)?;

        Ok(bots)
    }

    /// Sync all bot databases - ensures each bot has a database
    /// Call this during server startup
    pub fn sync_all_bot_databases(&self) -> Result<SyncResult, Box<dyn std::error::Error + Send + Sync>> {
        let bots = self.get_all_bots()?;
        let mut result = SyncResult::default();

        for bot in bots {
            let branch_slug = bot.branch_slug.as_deref().unwrap_or("default");
            match self.ensure_bot_has_database(bot.id, &bot.name, branch_slug) {
                Ok(db_name) => {
                    if bot.database_name.is_none() {
                        result.databases_created += 1;
                        info!("Created database for bot {}: {}", bot.name, db_name);
                    } else {
                        result.databases_verified += 1;
                    }
                }
                Err(e) => {
                    log::error!("Failed to ensure database for bot {}: {}", bot.name, e);
                    result.errors.push(format!("Bot {}: {}", bot.name, e));
                }
            }
        }

        info!(
            "Bot database sync complete: {} created, {} verified, {} errors",
            result.databases_created,
            result.databases_verified,
            result.errors.len()
        );

        Ok(result)
    }

    /// Execute a table creation SQL in a bot's database
    pub fn create_table_in_bot_database(
        &self,
        bot_id: Uuid,
        create_sql: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let pool = self.get_bot_pool(bot_id).map_err(|e| format!("No database pool for bot {bot_id}: {e}"))?;
        let mut conn = pool.get()?;

        sql_query(create_sql).execute(&mut conn)?;

        Ok(())
    }

    /// Clear cached pool for a bot (useful when database is recreated).
    /// Dropping the pool returns its connections to the deployment budget.
    pub fn clear_bot_pool_cache(&self, bot_id: Uuid) {
        self.pools.remove(&bot_id);
    }

    /// Clear all cached pools, returning every connection to the budget.
    pub fn clear_all_pool_caches(&self) {
        self.pools.clear();
    }

}

/// Result of syncing bot databases
#[derive(Default, Debug)]
pub struct SyncResult {
    pub databases_created: usize,
    pub databases_verified: usize,
    pub errors: Vec<String>,
}

/// Helper function to create a bot database manager from AppState
pub fn create_bot_database_manager(pool: DbPool, database_url: &str) -> BotDatabaseManager {
    BotDatabaseManager::new(pool, database_url)
}

impl std::fmt::Debug for BotDatabaseManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BotDatabaseManager")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl botlib::traits::BotDatabaseService for BotDatabaseManager {
    fn get_bot_pool(&self, bot_id: uuid::Uuid) -> Option<crate::shared::utils::DbPool> {
        self.get_bot_pool(bot_id).ok()
    }

    fn create_table_in_bot_database(&self, bot_id: uuid::Uuid, sql: &str) -> Result<(), String> {
        BotDatabaseManager::create_table_in_bot_database(self, bot_id, sql)
            .map_err(|e| e.to_string())
    }

    fn sync_all_bot_databases(&self) -> Result<(), String> {
        self.sync_all_bot_databases().map(|_| ()).map_err(|e| e.to_string())
    }
}

use diesel::sql_query;
use diesel::PgConnection;
use uuid::Uuid;
use crate::shared::utils::DbPool;

