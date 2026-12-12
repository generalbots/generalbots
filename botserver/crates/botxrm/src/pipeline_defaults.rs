//! #3328 — the seeded phase catalogue for the eleven XRM categories.
//! Split from `pipelines.rs` to keep every file under the 450-line budget.

use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use crate::models::XrmPipelineStage;
use crate::schema::{xrm_pipeline_stages, xrm_pipelines};
use crate::CrateState;

#[derive(Debug, Clone, Copy)]
pub struct DefaultPhase {
    pub key: &'static str,
    pub label: &'static str,
    pub probability: i32,
    pub is_won: bool,
    pub is_lost: bool,
}

const fn phase(key: &'static str, label: &'static str, probability: i32) -> DefaultPhase {
    DefaultPhase {
        key,
        label,
        probability,
        is_won: false,
        is_lost: false,
    }
}

const fn won(key: &'static str, label: &'static str) -> DefaultPhase {
    DefaultPhase {
        key,
        label,
        probability: 100,
        is_won: true,
        is_lost: false,
    }
}

const fn lost(key: &'static str, label: &'static str) -> DefaultPhase {
    DefaultPhase {
        key,
        label,
        probability: 0,
        is_won: false,
        is_lost: true,
    }
}

/// Phases from `ENTITIES.md` §1b, one default pipeline per category.
pub const DEFAULT_PIPELINES: &[(&str, &[DefaultPhase])] = &[
    (
        "investor_fund",
        &[
            phase("researching", "Researching", 10),
            phase("contacted", "Contacted", 20),
            phase("intro", "Intro", 30),
            phase("first_meeting", "First meeting", 45),
            phase("due_diligence", "Due diligence", 60),
            phase("term_sheet", "Term sheet", 80),
            won("committed", "Committed"),
            lost("passed", "Passed"),
        ],
    ),
    (
        "investor_angel",
        &[
            phase("target", "Target", 10),
            phase("intro", "Intro", 30),
            phase("pitch", "Pitch", 50),
            phase("diligence", "Diligence", 70),
            won("committed", "Committed"),
            lost("passed", "Passed"),
        ],
    ),
    (
        "accelerator",
        &[
            phase("target", "Target", 10),
            phase("applied", "Applied", 25),
            phase("screening", "Screening", 40),
            phase("interview", "Interview", 55),
            phase("offer", "Offer", 80),
            won("accepted", "Accepted"),
            lost("rejected", "Rejected"),
        ],
    ),
    (
        "partner",
        &[
            phase("prospect", "Prospect", 10),
            phase("intro", "Intro", 20),
            phase("evaluation", "Evaluation", 35),
            phase("pilot", "Pilot", 50),
            phase("agreement", "Agreement", 75),
            won("active", "Active"),
            phase("paused", "Paused", 50),
            lost("ended", "Ended"),
        ],
    ),
    (
        "customer",
        &[
            phase("lead", "Lead", 10),
            phase("qualified", "Qualified", 25),
            phase("proposal", "Proposal", 50),
            phase("negotiation", "Negotiation", 75),
            won("won", "Won"),
            lost("lost", "Lost"),
            phase("renewal", "Renewal", 60),
        ],
    ),
    (
        "media",
        &[
            phase("target", "Target", 10),
            phase("pitch", "Pitch", 35),
            phase("accepted", "Accepted", 60),
            phase("interview", "Interview", 80),
            won("published", "Published"),
            lost("declined", "Declined"),
        ],
    ),
    (
        "program",
        &[
            phase("target", "Target", 10),
            phase("eligibility", "Eligibility", 20),
            phase("applied", "Applied", 35),
            phase("screening", "Screening", 50),
            phase("interview", "Interview", 65),
            won("awarded", "Awarded"),
            lost("rejected", "Rejected"),
        ],
    ),
    (
        "platform",
        &[
            phase("target", "Target", 10),
            phase("submitted", "Submitted", 40),
            won("listed", "Listed"),
            lost("rejected", "Rejected"),
            phase("stale", "Stale", 10),
        ],
    ),
    (
        "lead",
        &[
            phase("new", "New", 10),
            phase("contacted", "Contacted", 30),
            phase("qualified", "Qualified", 60),
            won("converted", "Converted"),
            lost("disqualified", "Disqualified"),
        ],
    ),
    (
        "vendor",
        &[
            phase("prospect", "Prospect", 10),
            phase("evaluation", "Evaluation", 40),
            phase("contract", "Contract", 70),
            won("active", "Active"),
            lost("terminated", "Terminated"),
        ],
    ),
    (
        "other",
        &[
            phase("new", "New", 10),
            phase("in_progress", "In progress", 50),
            won("done", "Done"),
            lost("archived", "Archived"),
        ],
    ),
];

/// Required fields per category, enforced on stage entry by the editor/UI.
pub const REQUIRED_FIELDS: &[(&str, &[&str])] = &[
    ("investor_fund", &["cheque_min", "cheque_max", "stage_focus", "sector_focus", "thesis"]),
    ("investor_angel", &["ticket_min", "ticket_max", "sectors", "intro_path"]),
    ("accelerator", &["deadline", "cohort"]),
    ("partner", &["partnership_type", "territory", "agreement_url", "commission"]),
    ("customer", &["plan", "arr", "renewal", "invoice_email"]),
    ("media", &["outlet", "beat"]),
    ("program", &["deadline", "eligibility"]),
    ("platform", &["listing_url", "scrape_mode", "automation_status"]),
    ("lead", &["source", "score"]),
    ("vendor", &["contract_url", "renewal"]),
    ("other", &[]),
];

fn required_fields(category: &str) -> serde_json::Value {
    let fields = REQUIRED_FIELDS
        .iter()
        .find(|(slug, _)| *slug == category)
        .map(|(_, fields)| *fields)
        .unwrap_or(&[]);
    serde_json::json!(fields)
}

pub fn phases_for(category: &str) -> Option<&'static [DefaultPhase]> {
    DEFAULT_PIPELINES
        .iter()
        .find(|(slug, _)| *slug == category)
        .map(|(_, phases)| *phases)
}

#[derive(Debug, QueryableByName)]
struct SeedBranch {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    bot_id: Uuid,
}

#[derive(Debug, Queryable)]
struct PipelineRef {
    id: Uuid,
    category_slug: String,
}

/// Seeds the category pipeline stages for every branch that has an active bot.
/// Idempotent: a `(branch_id, pipeline_id)` that already owns stages is left
/// untouched, so an admin's reordering is never overwritten.
pub fn seed_category_pipelines(state: &Arc<CrateState>) {
    let Ok(mut conn) = state.db_pool.get() else {
        log::warn!("[xrm-pipelines] pool unavailable; category pipeline seeding skipped");
        return;
    };

    let branches: Vec<SeedBranch> = diesel::sql_query(
        "SELECT b.id AS branch_id, b.org_id, \
         (SELECT bt.id FROM bots bt WHERE bt.branch_id = b.id AND bt.is_active = true \
          ORDER BY bt.is_default_for_branch DESC LIMIT 1) AS bot_id \
         FROM branches b \
         WHERE EXISTS (SELECT 1 FROM bots bt \
                       WHERE bt.branch_id = b.id AND bt.is_active = true)",
    )
    .load::<SeedBranch>(&mut conn)
    .unwrap_or_else(|e| {
        log::warn!("[xrm-pipelines] branch query failed: {e}");
        Vec::new()
    });
    if branches.is_empty() {
        log::info!("[xrm-pipelines] no branch with an active bot; nothing to seed");
        return;
    }

    let pipelines: Vec<PipelineRef> = xrm_pipelines::table
        .filter(xrm_pipelines::branch_id.eq(Uuid::nil()))
        .filter(xrm_pipelines::is_default.eq(true))
        .select((xrm_pipelines::id, xrm_pipelines::category_slug))
        .load::<PipelineRef>(&mut conn)
        .unwrap_or_else(|e| {
            log::warn!("[xrm-pipelines] pipeline query failed: {e}");
            Vec::new()
        });

    let now = chrono::Utc::now();
    let mut seeded = 0usize;
    for branch in &branches {
        for pipeline in &pipelines {
            let existing: i64 = xrm_pipeline_stages::table
                .filter(xrm_pipeline_stages::branch_id.eq(branch.branch_id))
                .filter(xrm_pipeline_stages::pipeline_id.eq(pipeline.id))
                .count()
                .get_result(&mut conn)
                .unwrap_or(0);
            if existing > 0 {
                continue;
            }
            let phases = match phases_for(&pipeline.category_slug) {
                Some(phases) => phases,
                None => continue,
            };
            let required = required_fields(&pipeline.category_slug);
            for (order, phase) in phases.iter().enumerate() {
                let row = XrmPipelineStage {
                    id: Uuid::new_v4(),
                    org_id: branch.org_id,
                    bot_id: branch.bot_id,
                    name: phase.key.to_string(),
                    stage_order: order as i32 + 1,
                    probability: phase.probability,
                    is_won: phase.is_won,
                    is_lost: phase.is_lost,
                    color: None,
                    created_at: now,
                    branch_id: branch.branch_id,
                    pipeline_id: Some(pipeline.id),
                    key: Some(phase.key.to_string()),
                    label: Some(phase.label.to_string()),
                    required_fields: required.clone(),
                    sla_days: None,
                    metadata: serde_json::json!({}),
                };
                match diesel::insert_into(xrm_pipeline_stages::table)
                    .values(&row)
                    .execute(&mut conn)
                {
                    Ok(_) => seeded += 1,
                    Err(e) => log::warn!(
                        "[xrm-pipelines] stage insert failed for branch {} pipeline {}: {e}",
                        branch.branch_id,
                        pipeline.category_slug
                    ),
                }
            }
        }
    }
    log::info!("[xrm-pipelines] seeded {seeded} category pipeline stage rows");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_one_default_pipeline_per_category() {
        assert_eq!(DEFAULT_PIPELINES.len(), 11);
        for (slug, _) in DEFAULT_PIPELINES {
            assert!(crate::categories::CANONICAL_CATEGORIES.contains(slug));
        }
    }

    #[test]
    fn test_every_pipeline_has_phases() {
        for (slug, phases) in DEFAULT_PIPELINES {
            assert!(phases.len() >= 4, "{slug} must have a real phase list");
            assert!(phases.iter().any(|p| p.is_won), "{slug} needs a won stage");
            assert!(phases.iter().any(|p| p.is_lost), "{slug} needs a lost stage");
            let mut keys: Vec<&str> = phases.iter().map(|p| p.key).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), phases.len(), "{slug} keys must be unique");
        }
    }

    #[test]
    fn test_required_fields_cover_every_category() {
        assert_eq!(REQUIRED_FIELDS.len(), 11);
        for (slug, fields) in REQUIRED_FIELDS {
            assert!(crate::categories::CANONICAL_CATEGORIES.contains(slug));
            assert!(fields.iter().all(|field| !field.is_empty()));
        }
    }

    #[test]
    fn test_phases_for_unknown_category_is_none() {
        assert!(phases_for("does-not-exist").is_none());
        assert!(phases_for("investor_fund").is_some());
    }
}
