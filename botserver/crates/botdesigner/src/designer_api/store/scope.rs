//! Designer store scope resolution and shared failure type (#4737).

use diesel::prelude::*;
use diesel::sql_types::Uuid as SqlUuid;
use diesel::OptionalExtension;
use uuid::Uuid;

use super::super::fixture;
use super::super::types::ValidationResult;
use crate::DesignerState;

#[derive(Debug, Clone)]
pub struct StoreFailure {
    pub code: &'static str,
    pub detail: Option<String>,
    pub validation: Option<ValidationResult>,
}

impl StoreFailure {
    pub fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: Some(detail.into()),
            validation: None,
        }
    }

    pub fn code_only(code: &'static str) -> Self {
        Self {
            code,
            detail: None,
            validation: None,
        }
    }

    pub fn with_validation(validation: ValidationResult) -> Self {
        Self {
            code: "validation_failed",
            detail: None,
            validation: Some(validation),
        }
    }
}

pub type StoreResult<T> = Result<T, StoreFailure>;

#[derive(Debug, Clone, Copy)]
pub struct DesignerScope {
    pub bot_id: Option<Uuid>,
    pub branch_id: Uuid,
}

#[derive(QueryableByName)]
struct BotScopeRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
}

pub fn resolve_scope(state: &DesignerState, conn: &mut PgConnection) -> DesignerScope {
    let primary = diesel::sql_query(
        "SELECT id, branch_id FROM bots WHERE is_default_for_branch = TRUE \
         ORDER BY created_at ASC LIMIT 1",
    )
    .get_result::<BotScopeRow>(conn)
    .optional();
    let row = match primary {
        Ok(Some(row)) => Some(row),
        _ => diesel::sql_query(
            "SELECT id, branch_id FROM bots ORDER BY created_at ASC LIMIT 1",
        )
        .get_result::<BotScopeRow>(conn)
        .optional()
        .ok()
        .flatten(),
    };
    match row {
        Some(row) => DesignerScope {
            bot_id: Some(row.id),
            branch_id: row.branch_id,
        },
        None => {
            let (branch_id, _) = (state.get_default_bot)(conn);
            DesignerScope {
                bot_id: None,
                branch_id,
            }
        }
    }
}

pub fn ensure_sample_fixture(state: &DesignerState, conn: &mut PgConnection) {
    let scope = resolve_scope(state, conn);
    if scope.branch_id != fixture::SAMPLE_BRANCH_ID {
        return;
    }
    match fixture::seed_fixture_for_state(state, conn, scope.branch_id, scope.bot_id) {
        Ok(report) => log::debug!(
            "Designer sample fixture ready: {} dialogs inserted, {} changes inserted",
            report.dialogs_inserted,
            report.changes_inserted
        ),
        Err(error) => log::warn!("Designer sample fixture skipped: {error}"),
    }
}

pub fn bot_id_text(scope: &DesignerScope) -> String {
    if scope.branch_id.is_nil() {
        "default".to_string()
    } else {
        scope.branch_id.to_string()
    }
}
