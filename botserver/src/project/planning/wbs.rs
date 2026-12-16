//! #4289 — deterministic, editable WBS drafts. A provider trait lets tests
//! plug a deterministic provider without any model call; the built-in
//! provider produces the synthetic aircraft / construction / software plan.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use uuid::Uuid;

use crate::project::DependencyType;

use super::types::*;

pub const MAX_WBS_TASKS: usize = 2_000;
pub const WBS_BATCH_SIZE: u32 = 200;

pub fn stable_uuid(seed: &str, key: &str) -> Uuid {
    let mut lo: u64 = 0xcbf29ce484222325;
    let mut hi: u64 = 0x84222325cbf29ce4;
    for byte in seed.bytes().chain([0u8]).chain(key.bytes()) {
        lo ^= u64::from(byte);
        lo = lo.wrapping_mul(0x100000001b3);
        hi ^= u64::from(byte);
        hi = hi.wrapping_mul(0x100000001b3);
        hi = hi.rotate_left(13);
    }
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&lo.to_be_bytes());
    bytes[8..].copy_from_slice(&hi.to_be_bytes());
    Uuid::from_bytes(bytes)
}

pub trait WorkPlanProvider {
    fn generate(&self, seed: &str, inputs: &PlanningInputs) -> Vec<PlanningTask>;
}

#[derive(Debug, Default)]
pub struct DeterministicPlanProvider;

impl WorkPlanProvider for DeterministicPlanProvider {
    fn generate(&self, seed: &str, inputs: &PlanningInputs) -> Vec<PlanningTask> {
        generate_template(seed, inputs)
    }
}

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
    let label = if domain == "construction" {
        "Construction"
    } else if domain == "software" {
        "Software"
    } else {
        "Delivery"
    };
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
    let _ = label;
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
        if matches!(entry.kind, PlanningTaskKind::Work | PlanningTaskKind::Milestone) && entry.duration_days > 0 {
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
    let by_wbs_name: HashMap<&str, &str> = entries
        .iter()
        .map(|entry| (entry.name, entry.wbs))
        .collect();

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
            Some(EstimateRange {
                low_hours: (share * 0.85).round(),
                high_hours: (share * 1.2).round(),
                confidence: if inputs.domain == "generic" { 0.55 } else { 0.7 },
                provenance: if inputs.domain == "generic" {
                    EstimateProvenance::Illustrative
                } else {
                    EstimateProvenance::ModelInferred
                },
            })
        } else {
            None
        };
        let dependencies = entry
            .predecessors
            .iter()
            .filter_map(|pred| {
                let target = if let Some(id) = by_wbs.get(pred) {
                    *id
                } else if let Some(wbs) = by_wbs_name.get(pred) {
                    by_wbs.get(wbs).copied()?
                } else {
                    return None;
                };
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
            notes: None,
        });
    }
    recalculate_wbs_codes(&mut tasks);
    tasks
}

pub fn recalculate_wbs_codes(tasks: &mut [PlanningTask]) {
    let ids: HashSet<Uuid> = tasks.iter().map(|t| t.id).collect();
    let mut by_parent: HashMap<Option<Uuid>, Vec<usize>> = HashMap::new();
    for (index, task) in tasks.iter().enumerate() {
        let parent = task.parent_id.filter(|id| ids.contains(id));
        by_parent.entry(parent).or_default().push(index);
    }
    let mut ordered: Vec<(Option<Uuid>, Vec<usize>)> = by_parent.into_iter().collect();
    ordered.sort_by_key(|(parent, _)| parent.map(|id| id.to_string()));
    for (_, mut indexes) in ordered {
        indexes.sort_by_key(|i| (tasks[*i].sibling_order, tasks[*i].id));
        for (position, index) in indexes.into_iter().enumerate() {
            tasks[index].sibling_order = position as u32;
        }
    }
    let mut children: HashMap<Option<Uuid>, Vec<Uuid>> = HashMap::new();
    for task in tasks.iter() {
        let parent = task.parent_id.filter(|id| ids.contains(id));
        children.entry(parent).or_default().push(task.id);
    }
    for list in children.values_mut() {
        list.sort_by_key(|id| {
            tasks
                .iter()
                .find(|t| t.id == *id)
                .map(|t| (t.sibling_order, t.id))
                .unwrap_or((0, *id))
        });
    }
    let roots = children.get(&None).cloned().unwrap_or_default();
    let mut wbs_by_id: HashMap<Uuid, (String, u32)> = HashMap::new();
    let mut stack: Vec<(Uuid, String, u32)> = roots
        .into_iter()
        .enumerate()
        .rev()
        .map(|(i, id)| (id, format!("{}", i + 1), 1))
        .collect();
    while let Some((id, code, level)) = stack.pop() {
        wbs_by_id.insert(id, (code.clone(), level));
        let kids = children.get(&Some(id)).cloned().unwrap_or_default();
        for (i, child) in kids.into_iter().enumerate().rev() {
            stack.push((child, format!("{code}.{}", i + 1), level + 1));
        }
    }
    for task in tasks.iter_mut() {
        if let Some((code, level)) = wbs_by_id.get(&task.id) {
            task.wbs = code.clone();
            task.outline_level = *level;
        }
    }
}

pub fn validate_wbs(tasks: &[PlanningTask]) -> WbsValidation {
    let mut errors = Vec::new();
    let mut seen: HashSet<Uuid> = HashSet::new();
    for task in tasks {
        if !seen.insert(task.id) {
            errors.push(WbsValidationError {
                code: "duplicate_id".to_string(),
                message: format!("Duplicate task id {} at {}", task.id, task.name),
                task_id: Some(task.id),
            });
        }
    }
    let ids: HashSet<Uuid> = tasks.iter().map(|t| t.id).collect();
    let parents: HashMap<Uuid, Option<Uuid>> = tasks.iter().map(|t| (t.id, t.parent_id)).collect();
    for task in tasks {
        if let Some(parent) = task.parent_id {
            if !ids.contains(&parent) {
                errors.push(WbsValidationError {
                    code: "missing_parent".to_string(),
                    message: format!("Task {} references missing parent {}", task.name, parent),
                    task_id: Some(task.id),
                });
            } else {
                let mut cursor = parent;
                let mut visited = HashSet::new();
                while let Some(next) = parents.get(&cursor).copied().flatten() {
                    if !visited.insert(cursor) || next == task.id {
                        errors.push(WbsValidationError {
                            code: "cyclic_hierarchy".to_string(),
                            message: format!("Task {} has a cyclic hierarchy", task.name),
                            task_id: Some(task.id),
                        });
                        break;
                    }
                    cursor = next;
                }
            }
        }
        if let Some(effort) = &task.effort {
            if !effort.low_hours.is_finite()
                || !effort.high_hours.is_finite()
                || effort.low_hours <= 0.0
                || effort.high_hours < effort.low_hours
            {
                errors.push(WbsValidationError {
                    code: "invalid_estimate".to_string(),
                    message: format!("Task {} has an invalid effort range", task.name),
                    task_id: Some(task.id),
                });
            }
        }
        for dependency in &task.dependencies {
            if dependency.predecessor_id == task.id {
                errors.push(WbsValidationError {
                    code: "self_dependency".to_string(),
                    message: format!("Task {} depends on itself", task.name),
                    task_id: Some(task.id),
                });
            } else if !ids.contains(&dependency.predecessor_id) {
                errors.push(WbsValidationError {
                    code: "missing_predecessor".to_string(),
                    message: format!("Task {} references missing predecessor {}", task.name, dependency.predecessor_id),
                    task_id: Some(task.id),
                });
            }
        }
        if (task.is_approval_gate || task.kind == PlanningTaskKind::Milestone)
            && task.dependencies.is_empty()
            && task.outline_level > 1
        {
            errors.push(WbsValidationError {
                code: "orphan_gate".to_string(),
                message: format!("Gate {} has no predecessor", task.name),
                task_id: Some(task.id),
            });
        }
    }
    // Dependency cycles (DFS with colouring).
    let mut graph: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for task in tasks {
        graph.insert(
            task.id,
            task.dependencies.iter().map(|d| d.predecessor_id).collect(),
        );
    }
    let mut state: HashMap<Uuid, u8> = HashMap::new();
    for task in tasks {
        let mut stack = vec![(task.id, 0usize)];
        while let Some((id, idx)) = stack.pop() {
            let state_id = state.get(&id).copied().unwrap_or(0);
            if state_id == 2 {
                continue;
            }
            let preds = graph.get(&id).cloned().unwrap_or_default();
            if idx == 0 {
                state.insert(id, 1);
            }
            if idx < preds.len() {
                let pred = preds[idx];
                stack.push((id, idx + 1));
                let pred_state = state.get(&pred).copied().unwrap_or(0);
                if pred_state == 1 {
                    errors.push(WbsValidationError {
                        code: "cyclic_dependency".to_string(),
                        message: format!("Dependency cycle at task {pred}"),
                        task_id: Some(pred),
                    });
                } else if pred_state == 0 {
                    stack.push((pred, 0));
                }
            } else {
                state.insert(id, 2);
            }
        }
    }
    if tasks.len() > MAX_WBS_TASKS {
        errors.push(WbsValidationError {
            code: "oversized_response".to_string(),
            message: format!("WBS has {} rows; limit is {MAX_WBS_TASKS}", tasks.len()),
            task_id: None,
        });
    }
    WbsValidation {
        valid: errors.is_empty(),
        errors,
        unresolved_questions: Vec::new(),
        batch_size: WBS_BATCH_SIZE,
        resumable: tasks.len() > WBS_BATCH_SIZE as usize,
    }
}

fn normalize_scope(scope: &str) -> String {
    let mut value = scope.trim().to_lowercase();
    for (from, to) in [("ç", "c"), ("ã", "a"), ("á", "a"), ("é", "e"), ("í", "i"), ("ó", "o"), ("ú", "u")] {
        value = value.replace(from, to);
    }
    value
}

fn scope_root(tasks: &[PlanningTask], scope: &str) -> Option<Uuid> {
    let needle = normalize_scope(scope);
    if needle == "all" || needle.is_empty() {
        return tasks
            .iter()
            .find(|t| t.parent_id.is_none())
            .map(|t| t.id);
    }
    tasks
        .iter()
        .find(|t| normalize_scope(&t.name).contains(&needle) || normalize_scope(&t.wbs) == needle)
        .map(|t| t.id)
        .or_else(|| {
            tasks
                .iter()
                .find(|t| {
                    t.parent_id.is_none()
                        && (normalize_scope(&t.name).contains(&needle)
                            || needle.contains(&normalize_scope(&t.name)))
                })
                .map(|t| t.id)
        })
}

fn next_sibling_order(tasks: &[PlanningTask], parent: Uuid) -> u32 {
    tasks
        .iter()
        .filter(|t| t.parent_id == Some(parent))
        .map(|t| t.sibling_order)
        .max()
        .map(|m| m + 1)
        .unwrap_or(0)
}

pub fn refine_scope(
    tasks: &mut Vec<PlanningTask>,
    scope: &str,
    seed: &str,
    new_tasks: &[PlanningTask],
) -> WbsChangePreview {
    let mut preview = WbsChangePreview {
        scope: scope.to_string(),
        ..WbsChangePreview::default()
    };
    let Some(root_id) = scope_root(tasks, scope) else {
        preview.summary = format!("Escopo '{}' nao encontrado; nada foi alterado.", scope);
        preview.preserved = tasks.iter().map(|t| t.id).collect();
        return preview;
    };
    if let Some(root) = tasks.iter().find(|t| t.id == root_id) {
        if root.locked || root.manual {
            preview.summary = "Escopo bloqueado ou manual preservado.".to_string();
            preview.preserved = tasks.iter().map(|t| t.id).collect();
            return preview;
        }
    }
    let normalized = normalize_scope(scope);
    let existing_refinement: Vec<Uuid> = tasks
        .iter()
        .filter(|t| {
            t.source_uid
                .as_deref()
                .map(|uid| uid.starts_with(&format!("refine:{normalized}:")))
                .unwrap_or(false)
        })
        .map(|t| t.id)
        .collect();
    let parent_id = if existing_refinement.is_empty() {
        root_id
    } else {
        let with_children: HashSet<Uuid> = tasks
            .iter()
            .filter_map(|t| t.parent_id)
            .collect();
        let deepest = tasks
            .iter()
            .filter(|t| existing_refinement.contains(&t.id))
            .filter(|t| t.kind == PlanningTaskKind::Work)
            .filter(|t| !with_children.contains(&t.id) || t.source_uid.as_deref().map(|u| u.matches(":leaf:").count() > 0).unwrap_or(false))
            .max_by_key(|t| (t.outline_level, t.wbs.clone()))
            .map(|t| t.id);
        deepest.unwrap_or_else(|| {
            tasks
                .iter()
                .filter(|t| existing_refinement.contains(&t.id))
                .filter(|t| t.kind == PlanningTaskKind::Work)
                .max_by_key(|t| (t.outline_level, t.wbs.clone()))
                .map(|t| t.id)
                .unwrap_or(root_id)
        })
    };
    let parent_level = tasks
        .iter()
        .find(|t| t.id == parent_id)
        .map(|t| t.outline_level)
        .unwrap_or(1);
    let expansion = tasks
        .iter()
        .filter(|t| t.source_uid.as_deref().map(|u| u.starts_with(&format!("refine:{normalized}:"))).unwrap_or(false))
        .count()
        + 1;
    let mut order = next_sibling_order(tasks, parent_id);
    let parent_name = tasks
        .iter()
        .find(|t| t.id == parent_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| scope.to_string());
    let templates: Vec<PlanningTask> = if new_tasks.is_empty() {
        vec![
            PlanningTask {
                id: stable_uuid(seed, &format!("refine:{normalized}:{expansion}:a")),
                parent_id: Some(parent_id),
                sibling_order: order,
                wbs: String::new(),
                outline_level: parent_level + 1,
                name: format!("{parent_name} - work package A"),
                description: Some("Generated scoped refinement; review estimate.".to_string()),
                deliverable: Some(format!("{parent_name} work package A")),
                acceptance_criteria: vec!["Package acceptance reviewed".to_string()],
                kind: PlanningTaskKind::Work,
                effort: Some(EstimateRange { low_hours: 80.0, high_hours: 160.0, confidence: 0.55, provenance: EstimateProvenance::ModelInferred }),
                required_disciplines: vec!["integration".to_string()],
                required_qualifications: Vec::new(),
                resource_demand: vec![RoleDemand { discipline: "integration".to_string(), headcount: 2, hours: 120.0 }],
                duration_days: Some(15),
                lead_time_days: 0,
                dependencies: Vec::new(),
                source_uid: Some(format!("refine:{normalized}:{expansion}:a")),
                owner_id: None,
                milestone_owner: None,
                goal_id: None,
                is_approval_gate: false,
                illustrative_gate: false,
                locked: false,
                manual: false,
                pinned: false,
                allow_overlap: false,
                start_constraint: None,
                actual_start: None,
                actual_finish: None,
                percent_complete: 0,
                notes: None,
            },
            PlanningTask {
                id: stable_uuid(seed, &format!("refine:{normalized}:{expansion}:b")),
                parent_id: Some(parent_id),
                sibling_order: order + 1,
                wbs: String::new(),
                outline_level: parent_level + 1,
                name: format!("{parent_name} - work package B"),
                description: Some("Generated scoped refinement; review estimate.".to_string()),
                deliverable: Some(format!("{parent_name} work package B")),
                acceptance_criteria: vec!["Package acceptance reviewed".to_string()],
                kind: PlanningTaskKind::Work,
                effort: Some(EstimateRange { low_hours: 60.0, high_hours: 120.0, confidence: 0.55, provenance: EstimateProvenance::ModelInferred }),
                required_disciplines: vec!["integration".to_string()],
                required_qualifications: Vec::new(),
                resource_demand: vec![RoleDemand { discipline: "integration".to_string(), headcount: 1, hours: 80.0 }],
                duration_days: Some(10),
                lead_time_days: 0,
                dependencies: Vec::new(),
                source_uid: Some(format!("refine:{normalized}:{expansion}:b")),
                owner_id: None,
                milestone_owner: None,
                goal_id: None,
                is_approval_gate: false,
                illustrative_gate: false,
                locked: false,
                manual: false,
                pinned: false,
                allow_overlap: false,
                start_constraint: None,
                actual_start: None,
                actual_finish: None,
                percent_complete: 0,
                notes: None,
            },
        ]
    } else {
        let mut injected: Vec<PlanningTask> = new_tasks.to_vec();
        for task in &mut injected {
            if task.parent_id.is_none() {
                task.parent_id = Some(parent_id);
            }
            task.sibling_order = order;
            order += 1;
            task.outline_level = parent_level + 1;
        }
        injected
    };
    let mut now_order = order.max(next_sibling_order(tasks, parent_id));
    let mut template_iter = templates.into_iter();
    while let Some(mut child) = template_iter.next() {
        child.sibling_order = now_order;
        now_order += 1;
        preview.added.push(child.id);
        tasks.push(child);
    }
    recalculate_wbs_codes(tasks);
    preview.updated.push(root_id);
    preview.preserved = tasks
        .iter()
        .map(|t| t.id)
        .filter(|id| !preview.added.contains(id))
        .collect();
    preview.summary = format!("Escopo '{}': {} tarefa(s) adicionada(s); IDs existentes preservados.", scope, preview.added.len());
    preview
}

pub fn rollup_summaries(tasks: &mut [PlanningTask]) {
    let parents: HashMap<Uuid, Option<Uuid>> = tasks.iter().map(|t| (t.id, t.parent_id)).collect();
    let leaf_effort: HashMap<Uuid, (f32, f32)> = tasks
        .iter()
        .filter(|t| t.kind == PlanningTaskKind::Work)
        .map(|t| {
            let (low, high) = match &t.effort {
                Some(range) => (range.low_hours, range.high_hours),
                None => {
                    let hours = f32::from(t.duration_days.unwrap_or(1)) * 8.0;
                    (hours, hours)
                }
            };
            (t.id, (low, high))
        })
        .collect();
    let mut totals: HashMap<Uuid, (f32, f32)> = HashMap::new();
    for (leaf_id, effort) in &leaf_effort {
        let mut cursor = parents.get(leaf_id).copied().flatten();
        let mut visited = HashSet::new();
        while let Some(parent) = cursor {
            if !visited.insert(parent) {
                break;
            }
            let entry = totals.entry(parent).or_insert((0.0, 0.0));
            entry.0 += effort.0;
            entry.1 += effort.1;
            cursor = parents.get(&parent).copied().flatten();
        }
    }
    for task in tasks.iter_mut() {
        if task.kind == PlanningTaskKind::Summary {
            if let Some((low, high)) = totals.get(&task.id) {
                task.effort = Some(EstimateRange {
                    low_hours: *low,
                    high_hours: *high,
                    confidence: 0.6,
                    provenance: EstimateProvenance::ModelInferred,
                });
            }
        }
    }
}

pub fn summary_task_ids(tasks: &[PlanningTask]) -> HashSet<Uuid> {
    tasks
        .iter()
        .filter(|t| t.kind == PlanningTaskKind::Summary)
        .map(|t| t.id)
        .collect()
}

pub fn default_plan_name(inputs: &PlanningInputs, brief: &str) -> String {
    let trimmed = brief.trim();
    if !trimmed.is_empty() {
        let short: String = trimmed.chars().take(72).collect();
        return short;
    }
    match inputs.domain.as_str() {
        "aircraft" => "Commercial aircraft development".to_string(),
        "construction" => "Construction project".to_string(),
        "software" => "Software project".to_string(),
        _ => "Project schedule".to_string(),
    }
}

pub fn date_or_none(year: i32, month: u32, day: u32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(year, month, day)
}
