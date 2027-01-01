//! Fresh, tenant-scoped Project candidates for Goals initiative matching.

use super::types::ExistingProjectRef;
use diesel::sql_types::{Jsonb, Text, Uuid as SqlUuid};
use diesel::{prelude::*, QueryableByName};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(QueryableByName)]
struct SnapshotRow {
    #[diesel(sql_type = Jsonb)]
    payload: serde_json::Value,
}

#[derive(QueryableByName)]
struct UnitScope {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = Text)]
    kind: String,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    slug: String,
}

#[derive(serde::Deserialize)]
#[serde(default)]
struct SnapshotProject {
    id: Option<Uuid>,
    organization_id: Option<Uuid>,
    name: String,
    description: Option<String>,
    start_date: Option<chrono::NaiveDate>,
    end_date: Option<chrono::NaiveDate>,
    status: String,
    settings: serde_json::Value,
}

impl Default for SnapshotProject {
    fn default() -> Self {
        Self {
            id: None,
            organization_id: None,
            name: String::new(),
            description: None,
            start_date: None,
            end_date: None,
            status: String::new(),
            settings: serde_json::Value::Null,
        }
    }
}

pub(super) fn load_existing_projects(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<ExistingProjectRef>, super::types::GrowthPlanError> {
    let snapshots = diesel::sql_query(
        "SELECT payload FROM project_snapshots WHERE org_id = $1",
    )
    .bind::<SqlUuid, _>(org_id)
    .load::<SnapshotRow>(conn)
    .map_err(super::types::GrowthPlanError::database)?;
    let unit_scopes = diesel::sql_query(
        "SELECT id, org_id, kind, name, slug FROM okr_org_units
         WHERE org_id = $1 AND branch_id = $2 AND kind = 'department'",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .load::<UnitScope>(conn)
    .map_err(super::types::GrowthPlanError::database)?;
    #[derive(QueryableByName)]
    struct DraftIdRow {
        #[diesel(sql_type = Text)]
        draft_id: String,
    }
    let branch_drafts: HashSet<Uuid> = diesel::sql_query(
        "SELECT metadata->>'draft_id' AS draft_id FROM okr_activity_log
         WHERE org_id = $1 AND branch_id = $2 AND activity_type = 'growth_plan_draft'",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .load::<DraftIdRow>(conn)
    .map_err(super::types::GrowthPlanError::database)?
    .into_iter().filter_map(|row| Uuid::parse_str(&row.draft_id).ok()).collect();
    let mut projects: Vec<_> = snapshots.into_iter()
        .flat_map(|snapshot| candidates_from_snapshot(&snapshot.payload, org_id, &unit_scopes, &branch_drafts))
        .collect();
    // Prefer exact published team and key-result IDs over title matching.
    let mut published = super::store::load_published_projects(conn, org_id, branch_id)?;
    published.append(&mut projects);
    let mut projects = published;
    projects.sort_by_key(|project| project.id);
    projects.dedup_by_key(|project| project.id);
    Ok(projects)
}

/// Confirm every included reused project still has the dates captured in the
/// approved proposal. A missing project or missing legacy baseline is unsafe.
pub(super) fn reused_project_dates_valid(
    conn: &mut PgConnection,
    draft: &super::types::GrowthPlanDraft,
) -> Result<bool, super::types::GrowthPlanError> {
    if !draft.initiatives.iter().any(|initiative| {
        initiative.included
            && initiative.excluded_reason.is_none()
            && initiative.existing_project_id.is_some()
    }) {
        return Ok(true);
    }
    let live = load_existing_projects(conn, draft.org_id, draft.branch_id)?;
    Ok(reused_project_dates_match(&draft.initiatives, &live))
}

fn reused_project_dates_match(
    initiatives: &[super::types::InitiativeProposal],
    live_projects: &[ExistingProjectRef],
) -> bool {
    initiatives
        .iter()
        .filter(|initiative| initiative.included && initiative.excluded_reason.is_none())
        .all(|initiative| {
            let Some(project_id) = initiative.existing_project_id else {
                return true;
            };
            let Some(snapshot) = initiative.existing_project_dates.as_ref() else {
                return false;
            };
            live_projects
                .iter()
                .find(|project| project.id == project_id)
                .is_some_and(|project| {
                    snapshot.start_date == project.start_date
                        && snapshot.end_date == project.end_date
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reused_project_dates_require_matching_live_dates_and_baseline() {
        use super::super::types::{ExistingProjectDateSnapshot, InitiativeProposal};
        let id = Uuid::from_u128(801);
        let date = |day| chrono::NaiveDate::from_ymd_opt(2026, 4, day).unwrap();
        let proposal = InitiativeProposal {
            item_key: "initiative:test".into(),
            initiative_id: Uuid::from_u128(802),
            title: "Test initiative".into(),
            why_needed: String::new(),
            kind: "reuse_existing".into(),
            existing_project_id: Some(id),
            existing_project_dates: Some(ExistingProjectDateSnapshot {
                start_date: Some(date(6)),
                end_date: Some(date(30)),
            }),
            match_explanation: String::new(),
            key_result_keys: vec![],
            accountable_sponsor_id: None,
            sponsor_missing: false,
            expected_impact_low: None,
            expected_impact_high: None,
            assumptions: vec![],
            scope: String::new(),
            deliverables: vec![],
            dependencies: vec![],
            milestones: vec![],
            budget: None,
            team_ids: vec![],
            start_date: None,
            finish_date: None,
            financial_attribution_key: None,
            attribution_once: false,
            included: true,
            pinned: false,
            excluded_reason: None,
            infeasible_reason: None,
            wbs: vec![],
            return_deep_link: String::new(),
            project_deep_link: None,
        };
        let live = ExistingProjectRef {
            id, start_date: Some(date(6)), end_date: Some(date(30)), ..Default::default()
        };
        assert!(reused_project_dates_match(
            std::slice::from_ref(&proposal),
            std::slice::from_ref(&live)
        ));

        let mut moved = live.clone();
        moved.end_date = Some(date(29));
        assert!(!reused_project_dates_match(
            std::slice::from_ref(&proposal),
            &[moved]
        ));
        assert!(!reused_project_dates_match(std::slice::from_ref(&proposal), &[]));

        let mut legacy = proposal;
        legacy.existing_project_dates = None;
        assert!(!reused_project_dates_match(
            std::slice::from_ref(&legacy),
            std::slice::from_ref(&live)
        ));
    }

    #[test]
    fn snapshot_candidates_require_current_tenant_active_status_and_known_scope() {
        let org = Uuid::from_u128(10);
        let other_org = Uuid::from_u128(11);
        let unit = Uuid::from_u128(30);
        let branch_draft = Uuid::from_u128(40);
        let unit_scopes = [UnitScope { id: unit, org_id: org, kind: "department".into(),
            name: "Customer Success".into(), slug: "customer-success".into() }];
        let payload = serde_json::json!({"projects": [
            {"id": Uuid::from_u128(1), "organization_id": org, "name":"Renewals", "status":"active", "owner_id":Uuid::from_u128(99)},
            {"id": Uuid::from_u128(2), "organization_id": other_org, "name":"Renewals", "status":"active"},
            {"id": Uuid::from_u128(3), "organization_id": org, "name":"Renewals", "status":"completed"},
            {"id": Uuid::from_u128(4), "organization_id": org, "name":"Renewals", "status":"active",
             "settings":{"source_kind":"growth_plan","source_plan_id":Uuid::from_u128(41).to_string()}},
            {"id": Uuid::from_u128(5), "organization_id": org, "name":"Pricing review", "status":"active"},
            {"id": Uuid::from_u128(6), "organization_id": org, "name":"Renewals", "status":"active",
             "settings":{"source_kind":"growth_plan","source_plan_id":branch_draft.to_string()}},
            {"id": Uuid::from_u128(7), "organization_id": org, "name":"Renewals", "status":"on_hold"}
        ]});
        let scoped = candidates_from_snapshot(&payload, org, &unit_scopes, &HashSet::from([branch_draft]));
        assert_eq!(scoped.len(), 2);
        assert_eq!(scoped[0].name, "Renewals");
        assert_eq!(scoped[0].unit_ids, vec![unit]);
        assert_eq!(scoped[0].id, Uuid::from_u128(1));
        assert_eq!(scoped[1].id, Uuid::from_u128(6));
    }

    #[test]
    fn project_owner_does_not_define_department_scope() {
        let org = Uuid::from_u128(50);
        let sales = Uuid::from_u128(51);
        let marketing = Uuid::from_u128(52);
        let scopes = [
            UnitScope { id: sales, org_id: org, kind: "department".into(), name: "Sales".into(), slug: "sales".into() },
            UnitScope { id: marketing, org_id: org, kind: "department".into(), name: "Marketing".into(), slug: "marketing".into() },
        ];
        let payload = serde_json::json!({"projects": [{
            "id": Uuid::from_u128(53), "organization_id": org, "owner_id": Uuid::from_u128(99),
            "name": "Qualified pipeline", "status": "active"
        }]});
        let candidates = candidates_from_snapshot(&payload, org, &scopes, &HashSet::new());
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].unit_ids, vec![sales, marketing]);
    }
}

fn candidates_from_snapshot(
    payload: &serde_json::Value,
    org_id: Uuid,
    unit_scopes: &[UnitScope],
    branch_drafts: &HashSet<Uuid>,
) -> Vec<ExistingProjectRef> {
    payload.get("projects").and_then(serde_json::Value::as_array)
        .into_iter().flatten().filter_map(|value| {
            let project = serde_json::from_value::<SnapshotProject>(value.clone()).ok()?;
            let id = project.id?;
            if project.organization_id != Some(org_id)
                || !matches!(project.status.to_ascii_lowercase().as_str(), "active" | "planning") {
                return None;
            }
            let text = format!("{} {}", project.name, project.description.as_deref().unwrap_or("")).to_lowercase();
            let unit_ids: Vec<Uuid> = unit_scopes.iter()
                .filter(|unit| unit.org_id == org_id && unit.kind == "department"
                    && project_text_matches_scope(&text, &unit.name, &unit.slug))
                .map(|unit| unit.id).collect();
            if unit_ids.is_empty() || !growth_plan_project_is_branch_scoped(&project, branch_drafts) { return None; }
            let mut unit_ids = unit_ids;
            unit_ids.dedup();
            Some(ExistingProjectRef { id, name: project.name, description: project.description,
                unit_ids, start_date: project.start_date, end_date: project.end_date,
                status: project.status, supported_key_result_keys: Vec::new(), tags: Vec::new() })
        }).collect()
}

fn project_text_matches_scope(text: &str, name: &str, slug: &str) -> bool {
    if text.contains(&name.to_lowercase()) || text.contains(&slug.replace('-', " ")) {
        return true;
    }
    let name = name.to_ascii_lowercase();
    let keywords: &[&str] = if name.contains("customer success") || name.contains("expansion") || name.contains("sucesso") {
        &["renewal", "renew", "retention", "renov", "expansion"]
    } else if name.contains("marketing") {
        &["pipeline", "qualified", "campaign", "lead"]
    } else if name.contains("sales") || name.contains("vendas") || name.contains("comercial") {
        &["pipeline", "qualified", "sales", "vendas"]
    } else if name.contains("pricing") || name.contains("preço") || name.contains("precifica") {
        &["pricing", "price", "precifica"]
    } else if name.contains("finance") || name.contains("financ") {
        &["reconciliation", "reconcili", "finance", "close"]
    } else { &[] };
    keywords.iter().any(|word| text.contains(word))
}

// Projects are org-shared in Project. A project created from a Growth Plan
// additionally needs its source draft to exist in this exact Goals branch.
fn growth_plan_project_is_branch_scoped(project: &SnapshotProject, branch_drafts: &HashSet<Uuid>) -> bool {
    let settings = &project.settings;
    let import_key = settings.get("import_key").and_then(serde_json::Value::as_str).unwrap_or("");
    let source_kind = settings.get("source_kind").and_then(serde_json::Value::as_str).unwrap_or("");
    let growth_plan_owned = source_kind.eq_ignore_ascii_case("growth_plan")
        || import_key.starts_with("growth-plan:");
    if !growth_plan_owned { return true; }
    let source_id = settings.get("source_plan_id").and_then(serde_json::Value::as_str)
        .and_then(|value| Uuid::parse_str(value).ok())
        .or_else(|| import_key.split(':').nth(1).and_then(|value| Uuid::parse_str(value).ok()));
    source_id.is_some_and(|draft_id| branch_drafts.contains(&draft_id))
}
