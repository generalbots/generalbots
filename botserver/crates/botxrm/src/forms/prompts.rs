//! Versioned prompts from `xrm_prompts`. No prompt text is hard-coded in Rust;
//! the migration seeds short generic synthetic versions for `system`, `form`
//! and `hunt`, and operators may add versions later.

use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::schema::xrm_prompts;

#[derive(Debug, Clone, Queryable, Insertable, Serialize, Deserialize)]
#[diesel(table_name = xrm_prompts)]
pub struct XrmPrompt {
    pub id: Uuid,
    pub slug: String,
    pub version: i32,
    pub body: String,
    pub is_active: bool,
    pub metadata: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// The single active version for a slug. `None` when the slug was never
/// seeded or every version is inactive.
pub fn load_active(conn: &mut PgConnection, slug: &str) -> QueryResult<Option<XrmPrompt>> {
    xrm_prompts::table
        .filter(xrm_prompts::slug.eq(slug))
        .filter(xrm_prompts::is_active.eq(true))
        .order(xrm_prompts::version.desc())
        .first::<XrmPrompt>(conn)
        .optional()
}

/// Every retained version for one storage key, newest first. Old versions stay
/// in the table (only `is_active` changes), so this is the publication audit
/// trail an administrator can verify.
pub fn list_versions(conn: &mut PgConnection, slug: &str) -> QueryResult<Vec<XrmPrompt>> {
    xrm_prompts::table
        .filter(xrm_prompts::slug.eq(slug))
        .order(xrm_prompts::version.desc())
        .load::<XrmPrompt>(conn)
}
