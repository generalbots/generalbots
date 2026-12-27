//! Database pool access for the retail mutation handlers.
//!
//! `pool`/`map_diesel_err` come from the shared implementation in `botcore`;
//! schema preparation and the sample fixture live in their own modules.

use axum::http::StatusCode;
use diesel::prelude::*;

pub use botcore::shared::utils::{map_diesel_err, pool};

pub use crate::schema::SAMPLE_BRANCH_ID;

/// Creates the tables backing the retail flows and seeds the sample tenant
/// fixture when the dedicated sample branch exists.
pub fn ensure_schema_sync() -> Result<(), (StatusCode, String)> {
    let pool = pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    crate::schema::ensure_schema(&mut conn).map_err(map_diesel_err)?;
    crate::fixtures::ensure_sample_fixture(&mut conn).map_err(map_diesel_err)?;
    Ok(())
}
