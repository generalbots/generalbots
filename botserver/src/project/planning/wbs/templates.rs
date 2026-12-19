//! Synthetic aircraft / construction / software WBS templates (#4289).

use std::collections::HashMap;

use uuid::Uuid;

use crate::project::DependencyType;

use super::structure::recalculate_wbs_codes;
use super::types::*;
use super::stable_uuid;

struct TemplateEntry {
    wbs: &'static str,
    name: &'static str,
    kind: PlanningTaskKind,
    duration_days: u32,
    lead_time_days: u32,
    disciplines: &'static [&'static str],
    deliverable: &'static str,
    predecessors: &'static [&'static str],
    gate: bool,
}

fn aircraft_template() -> Vec<TemplateEntry> {
    use PlanningTaskKind::{Milestone, Summary, Work};
    vec![
        TemplateEntry { wbs: "1", name: "Program definition", kind: Summary, duration_days: 0, lead_time_days: 0, disciplines: &[], deliverable: "Approved program brief", predecessors: &[], gate: false },
        TemplateEntry { wbs: "1.1", name: "Requirements baseline", kind: Work, duration_days: 20, lead_time_days: 0, disciplines: &["systems", "certification"], deliverable: "Requirements baseline", predecessors: &[], gate: false },
        TemplateEntry { wbs: "1.2", name: "Certification basis review", kind: Milestone, duration_days: 0, lead_time_days: 0, disciplines: &["certification"], deliverable: "Certification basis", predecessors: &["1.1"], gate: true },
        TemplateEntry { wbs: "2", name: "Design reviews", kind: Summary, duration_days: 0, lead_time_days: 0, disciplines: &[], deliverable: "Design maturity", predecessors: &[], gate: false },
        TemplateEntry { wbs: "2.1", name: "Preliminary design", kind: Work, duration_days: 60, lead_time_days: 0, disciplines: &["systems", "structures"], deliverable: "Preliminary design package", predecessors: &["1.2"], gate: false },
        TemplateEntry { wbs: "2.2", name: "Detailed design - structures", kind: Work, duration_days: 120, lead_time_days: 0, disciplines: &["structures"], deliverable: "Structural design release", predecessors: &["2.1"], gate: false },
        TemplateEntry { wbs: "2.3", name: "Detailed design - systems", kind: Work, duration_days: 120, lead_time_days: 0, disciplines: &["systems", "avionics"], deliverable: "Systems design release", predecessors: &["2.1"], gate: false },
        TemplateEntry { wbs: "2.4", name: "Design review gate", kind: Milestone, duration_days: 0, lead_time_days: 0, disciplines: &["systems"], deliverable: "Design review record", predecessors: &["2.2", "2.3"], gate: true },
        TemplateEntry { wbs: "3", name: "Supplier readiness", kind: Summary, duration_days: 0, lead_time_days: 0, disciplines: &[], deliverable: "Supplier readiness", predecessors: &[], gate: false },
        TemplateEntry { wbs: "3.1", name: "Long-lead supplier selection", kind: Work, duration_days: 40, lead_time_days: 10, disciplines: &["supply"], deliverable: "Supplier agreements", predecessors: &["1.2"], gate: false },
        TemplateEntry { wbs: "3.2", name: "Supplier readiness gate", kind: Milestone, duration_days: 0, lead_time_days: 0, disciplines: &["supply"], deliverable: "Supplier readiness record", predecessors: &["3.1"], gate: true },
        TemplateEntry { wbs: "4", name: "Integration", kind: Summary, duration_days: 0, lead_time_days: 0, disciplines: &[], deliverable: "Integrated aircraft", predecessors: &[], gate: false },
        TemplateEntry { wbs: "4.1", name: "Airframe integration", kind: Work, duration_days: 100, lead_time_days: 0, disciplines: &["structures", "manufacturing"], deliverable: "Integrated airframe", predecessors: &["2.2", "3.2"], gate: false },
        TemplateEntry { wbs: "4.2", name: "Systems integration", kind: Work, duration_days: 100, lead_time_days: 0, disciplines: &["systems", "avionics"], deliverable: "Integrated systems", predecessors: &["2.3", "3.2"], gate: false },
        TemplateEntry { wbs: "4.3", name: "Integration review gate", kind: Milestone, duration_days: 0, lead_time_days: 0, disciplines: &["systems"], deliverable: "Integration review record", predecessors: &["4.1", "4.2"], gate: true },
        TemplateEntry { wbs: "4.4", name: "Integration verification readiness", kind: Work, duration_days: 30, lead_time_days: 0, disciplines: &["systems", "certification"], deliverable: "Verification readiness package", predecessors: &["4.3"], gate: false },
        TemplateEntry { wbs: "5", name: "Verification", kind: Summary, duration_days: 0, lead_time_days: 0, disciplines: &[], deliverable: "Verification evidence", predecessors: &[], gate: false },
        TemplateEntry { wbs: "5.1", name: "Structural testing", kind: Work, duration_days: 80, lead_time_days: 0, disciplines: &["structures", "test"], deliverable: "Structural test reports", predecessors: &["4.4"], gate: false },
        TemplateEntry { wbs: "5.2", name: "Flight test campaign", kind: Work, duration_days: 90, lead_time_days: 0, disciplines: &["test", "operations"], deliverable: "Flight test reports", predecessors: &["4.4"], gate: false },
        TemplateEntry { wbs: "5.3", name: "Verification review gate", kind: Milestone, duration_days: 0, lead_time_days: 0, disciplines: &["certification"], deliverable: "Verification review record", predecessors: &["5.1", "5.2"], gate: true },
        TemplateEntry { wbs: "6", name: "Certification review", kind: Summary, duration_days: 0, lead_time_days: 0, disciplines: &[], deliverable: "Certification dossier", predecessors: &[], gate: false },
        TemplateEntry { wbs: "6.1", name: "Certification dossier", kind: Work, duration_days: 45, lead_time_days: 0, disciplines: &["certification"], deliverable: "Certification dossier", predecessors: &["5.3"], gate: false },
        TemplateEntry { wbs: "6.2", name: "Certification review gate", kind: Milestone, duration_days: 0, lead_time_days: 0, disciplines: &["certification"], deliverable: "Certification review record", predecessors: &["6.1"], gate: true },
        TemplateEntry { wbs: "7", name: "Handover", kind: Summary, duration_days: 0, lead_time_days: 0, disciplines: &[], deliverable: "Handover package", predecessors: &[], gate: false },
        TemplateEntry { wbs: "7.1", name: "Production readiness", kind: Work, duration_days: 50, lead_time_days: 0, disciplines: &["manufacturing", "supply"], deliverable: "Production readiness package", predecessors: &["6.2"], gate: false },
        TemplateEntry { wbs: "7.2", name: "Handover gate", kind: Milestone, duration_days: 0, lead_time_days: 0, disciplines: &["operations"], deliverable: "Handover record", predecessors: &["7.1"], gate: true },
    ]
}

fn generic_template(domain: &str) -> Vec<TemplateEntry> {
    use PlanningTaskKind::{Milestone, Summary, Work};
    let completion_name = if domain == "construction" {
        "Construction completion gate"
    } else if domain == "software" {
        "Software completion gate"
    } else {
        "Delivery completion gate"
    };
    let disciplines: &'static [&'static str] = if domain == "construction" {
        &["civil", "site"]
    } else if domain == "software" {
        &["engineering", "qa"]
    } else {
        &["delivery"]
    };
    vec![
        TemplateEntry { wbs: "1", name: "Initiation", kind: Summary, duration_days: 0, lead_time_days: 0, disciplines: &[], deliverable: "Approved scope", predecessors: &[], gate: false },
        TemplateEntry { wbs: "1.1", name: "Scope and requirements", kind: Work, duration_days: 10, lead_time_days: 0, disciplines, deliverable: "Scope baseline", predecessors: &[], gate: false },
        TemplateEntry { wbs: "1.2", name: "Plan approval gate", kind: Milestone, duration_days: 0, lead_time_days: 0, disciplines, deliverable: "Approval record", predecessors: &["1.1"], gate: true },
        TemplateEntry { wbs: "2", name: "Delivery", kind: Summary, duration_days: 0, lead_time_days: 0, disciplines: &[], deliverable: "Delivered scope", predecessors: &[], gate: false },
        TemplateEntry { wbs: "2.1", name: "Workstream A", kind: Work, duration_days: 20, lead_time_days: 0, disciplines, deliverable: "Workstream A output", predecessors: &["1.2"], gate: false },
        TemplateEntry { wbs: "2.2", name: "Workstream B", kind: Work, duration_days: 15, lead_time_days: 0, disciplines, deliverable: "Workstream B output", predecessors: &["1.2"], gate: false },
        TemplateEntry { wbs: "2.3", name: "Delivery review gate", kind: Milestone, duration_days: 0, lead_time_days: 0, disciplines, deliverable: "Review record", predecessors: &["2.1", "2.2"], gate: true },
        TemplateEntry { wbs: "3", name: "Handover", kind: Summary, duration_days: 0, lead_time_days: 0, disciplines: &[], deliverable: "Handover package", predecessors: &[], gate: false },
        TemplateEntry { wbs: "3.1", name: if domain == "construction" { "Construction acceptance and handover" } else if domain == "software" { "Software acceptance and handover" } else { "Acceptance and handover" }, kind: Work, duration_days: 5, lead_time_days: 0, disciplines, deliverable: "Acceptance record", predecessors: &["2.3"], gate: false },
        TemplateEntry { wbs: "3.2", name: completion_name, kind: Milestone, duration_days: 0, lead_time_days: 0, disciplines, deliverable: "Completion record", predecessors: &["3.1"], gate: true },
    ]
}

fn phase_duration_hint(entries: &[TemplateEntry]) -> u32 {
    let mut duration: HashMap<&str, u32> = HashMap::new();
    for entry in entries {
        if matches!(entry.kind, PlanningTaskKind::Work | PlanningTaskKind::Milestone)
            && entry.duration_days > 0
        {
            duration.insert(entry.wbs, entry.duration_days + entry.lead_time_days);
        }
    }
    let mut longest: HashMap<&str, u32> = HashMap::new();
    for entry in entries {
        let own = duration.get(entry.wbs).copied().unwrap_or(0);
        let pred_max = entry
            .predecessors
            .iter()
            .filter_map(|p| longest.get(p).copied())
            .max()
            .unwrap_or(0);
        longest.insert(entry.wbs, pred_max + own);
    }
    longest.values().copied().max().unwrap_or(1)
}

fn resolve_predecessor(
    predecessor: &str,
    by_wbs: &HashMap<&str, Uuid>,
    unique_name_to_wbs: &HashMap<&str, &str>,
) -> Option<Uuid> {
    if let Some(id) = by_wbs.get(predecessor) {
        return Some(*id);
    }
    let wbs = unique_name_to_wbs.get(predecessor)?;
    by_wbs.get(wbs).copied()
}

pub fn generate_template(seed: &str, inputs: &PlanningInputs) -> Vec<PlanningTask> {
    let entries = if inputs.domain == "aircraft" {
        aircraft_template()
    } else {
        generic_template(&inputs.domain)
    };
    let template_span = phase_duration_hint(&entries).max(1);
    let target_days = if let Some(months) = inputs.horizon_months {
        let months_days = ((f64::from(months) * 30.4375) as f32 * 5.0 / 7.0).max(1.0);
        months_days.round() as u32
    } else {
        template_span
    };
    let scale = (target_days as f32 / template_span as f32).clamp(0.25, 6.0);
    let ceiling = inputs.headcount_ceiling.unwrap_or(12).max(1);
    let hours_per_day = 8.0_f32;

    let by_wbs: HashMap<&str, Uuid> = entries
        .iter()
        .map(|entry| (entry.wbs, stable_uuid(seed, &format!("wbs:{}", entry.wbs))))
        .collect();
    // Repeated names are deliberately ambiguous: only an exact WBS key or a
    // unique name can resolve, so dependencies stay bound to stable IDs.
    let mut unique_name_to_wbs: HashMap<&str, Option<&str>> = HashMap::new();
    for entry in &entries {
        unique_name_to_wbs
            .entry(entry.name)
            .and_modify(|slot| *slot = None)
            .or_insert(Some(entry.wbs));
    }
    let unique_name_to_wbs: HashMap<&str, &str> = unique_name_to_wbs
        .into_iter()
        .filter_map(|(name, wbs)| wbs.map(|wbs| (name, wbs)))
        .collect();

    let provenance = if inputs.horizon_months.is_none() && inputs.headcount_ceiling.is_none() {
        EstimateProvenance::Template
    } else if inputs.domain == "generic" {
        EstimateProvenance::Illustrative
    } else {
        EstimateProvenance::ModelInferred
    };

    let mut tasks = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let outline_level = entry.wbs.matches('.').count() as u32 + 1;
        let parent_id = if outline_level > 1 {
            let parent_wbs = match entry.wbs.rfind('.') {
                Some(pos) => &entry.wbs[..pos],
                None => "",
            };
            by_wbs.get(parent_wbs).copied()
        } else {
            None
        };
        let scaled_duration = if entry.duration_days > 0 {
            ((entry.duration_days as f32 * scale).ceil() as u32).max(1)
        } else {
            0
        };
        let total_hours = scaled_duration as f32 * hours_per_day;
        let share = if entry.kind == PlanningTaskKind::Work {
            let discipline_share = 1.0 / (entry.disciplines.len().max(1) as f32);
            let headcount_share = (ceiling as f32 * 0.6).max(1.0) * discipline_share;
            (total_hours * headcount_share).max(1.0)
        } else {
            0.0
        };
        let effort = if entry.kind == PlanningTaskKind::Work {
            let confidence = if inputs.domain == "generic" { 0.55 } else { 0.7 };
            Some(EstimateRange {
                low_hours: (share * 0.85).round(),
                high_hours: (share * 1.2).round(),
                confidence,
                provenance,
            })
        } else {
            None
        };
        let dependencies = entry
            .predecessors
            .iter()
            .filter_map(|pred| {
                let target = resolve_predecessor(pred, &by_wbs, &unique_name_to_wbs)?;
                Some(PlanningDependency {
                    predecessor_id: target,
                    dependency_type: DependencyType::FinishToStart,
                    lag_days: 0,
                    hard: true,
                    allow_overlap: false,
                })
            })
            .collect();
        let required_disciplines = entry.disciplines.iter().map(|s| (*s).to_string()).collect();
        let demand: Vec<RoleDemand> = if entry.kind == PlanningTaskKind::Work {
            entry
                .disciplines
                .iter()
                .map(|discipline| RoleDemand {
                    discipline: (*discipline).to_string(),
                    headcount: ((ceiling as f32 * 0.6) / entry.disciplines.len().max(1) as f32).ceil() as u32,
                    hours: share / entry.disciplines.len().max(1) as f32,
                })
                .collect()
        } else {
            Vec::new()
        };
        let acceptance = if entry.gate {
            vec![
                "Illustrative gate - specialist review required".to_string(),
                "No regulatory acceptance or completed approval is implied".to_string(),
            ]
        } else if entry.kind == PlanningTaskKind::Work {
            vec![format!("Deliverable available: {}", entry.deliverable)]
        } else {
            Vec::new()
        };
        let notes = effort.as_ref().map(|range| range.uncertainty_explanation());
        tasks.push(PlanningTask {
            id: by_wbs.get(entry.wbs).copied().unwrap_or_else(Uuid::nil),
            parent_id,
            sibling_order: index as u32,
            wbs: entry.wbs.to_string(),
            outline_level,
            name: entry.name.to_string(),
            description: if entry.gate {
                Some("Illustrative approval milestone; evaluate with the specialist before reliance.".to_string())
            } else {
                None
            },
            deliverable: if entry.deliverable.is_empty() {
                None
            } else {
                Some(entry.deliverable.to_string())
            },
            acceptance_criteria: acceptance,
            kind: entry.kind,
            effort,
            required_disciplines,
            required_qualifications: Vec::new(),
            resource_demand: demand,
            duration_days: if entry.kind == PlanningTaskKind::Work {
                Some(scaled_duration)
            } else if entry.gate {
                Some(0)
            } else {
                None
            },
            lead_time_days: entry.lead_time_days,
            dependencies,
            source_uid: Some(format!("plan:{}", entry.wbs)),
            owner_id: None,
            milestone_owner: None,
            goal_id: None,
            is_approval_gate: entry.gate,
            illustrative_gate: entry.gate,
            locked: false,
            manual: false,
            pinned: false,
            allow_overlap: false,
            start_constraint: None,
            actual_start: None,
            actual_finish: None,
            percent_complete: 0,
            notes,
        });
    }
    recalculate_wbs_codes(&mut tasks);
    tasks
}
