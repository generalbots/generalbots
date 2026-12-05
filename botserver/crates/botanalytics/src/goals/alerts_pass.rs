//! Background alert pass for goals (#3217).

use super::alerts_eval::evaluate_branch;
use super::*;

/// How often the background pass runs.
const PASS_INTERVAL_SECS: u64 = 900;
/// Delay before the first background pass, so boot is never blocked.
const PASS_INITIAL_DELAY_SECS: u64 = 60;

pub(crate) fn evaluate_all_branches(pool: &DbPool) {
    let Ok(mut conn) = pool.get() else {
        log::warn!("goals alert pass skipped: no database connection");
        return;
    };
    let scopes = match okr_objectives::table
        .select((
            okr_objectives::org_id,
            okr_objectives::bot_id,
            okr_objectives::branch_id,
        ))
        .distinct()
        .load::<(Uuid, Uuid, Uuid)>(&mut conn)
    {
        Ok(scopes) => scopes,
        Err(error) => {
            log::warn!("goals alert pass could not list branches: {error}");
            return;
        }
    };
    for (org_id, bot_id, branch_id) in scopes {
        match evaluate_branch(&mut conn, org_id, bot_id, branch_id, Utc::now()) {
            Ok(summary) => {
                if summary.inserted > 0 || summary.resolved > 0 {
                    log::info!(
                        "goals alert pass: branch {branch_id} inserted {} resolved {}",
                        summary.inserted,
                        summary.resolved
                    );
                }
            }
            Err(error) => log::warn!("goals alert pass failed for branch {branch_id}: {error}"),
        }
    }
}

/// Background loop. Safe to call once at router construction: a missing Tokio
/// runtime only logs, and a `Once` keeps a single loop alive.
pub fn spawn_alert_pass(pool: Arc<DbPool>) {
    use std::sync::Once;
    static STARTED: Once = Once::new();
    STARTED.call_once(move || {
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            log::warn!("goals alert pass not started: no Tokio runtime");
            return;
        };
        handle.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(PASS_INITIAL_DELAY_SECS)).await;
            loop {
                let pool_for_pass = pool.clone();
                let result = tokio::task::spawn_blocking(move || {
                    evaluate_all_branches(&pool_for_pass);
                })
                .await;
                if let Err(error) = result {
                    log::warn!("goals alert pass task failed: {error}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(PASS_INTERVAL_SECS)).await;
            }
        });
    });
}

