//! Read-only planning queries and snapshot identity. Questions never mutate a
//! draft revision or committed project rows.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use super::calendar::{add_days, WorkCalendar};
use super::roster::member_base_capacity;
use super::scheduler::round2;
use super::types::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestionAnswer {
    pub question: String,
    pub answer: String,
    pub read_only: bool,
    pub changed_plan: bool,
    pub data: Value,
}

pub fn availability_snapshot_id(draft: &PlanningDraft) -> String {
    let mut parts = Vec::new();
    parts.push(format!(
        "roster:{}:{}",
        draft.roster.as_ref().map(|r| r.revision.clone()).unwrap_or_default(),
        draft.roster.as_ref().map(|r| r.members.len()).unwrap_or(0)
    ));
    if let Some(roster) = &draft.roster {
        for member in &roster.members {
            parts.push(format!(
                "{}:{}:{:.1}:{}",
                member.id,
                member.name,
                member.capacity_percent,
                member.excluded
            ));
        }
    }
    let mut holidays: Vec<String> = draft.calendar.holidays.iter().map(|d| d.to_string()).collect();
    holidays.sort();
    parts.push(format!("cal:{:?}:{}", draft.calendar.working_days, holidays.join(",")));
    parts.push(format!("head:{}", draft.inputs.headcount_ceiling.unwrap_or(0)));
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in parts.join("|").bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("avail:{hash:016x}")
}

fn normalize(text: &str) -> String {
    let mut out = text.to_lowercase();
    for (from, to) in [
        ("á", "a"), ("à", "a"), ("ã", "a"), ("â", "a"), ("é", "e"), ("ê", "e"),
        ("í", "i"), ("ó", "o"), ("ô", "o"), ("õ", "o"), ("ú", "u"), ("ç", "c"),
    ] {
        out = out.replace(from, to);
    }
    out
}

fn overload_rows(draft: &PlanningDraft) -> Vec<Value> {
    let Some(roster) = &draft.roster else {
        return Vec::new();
    };
    let calendar = WorkCalendar::from_settings(&draft.calendar);
    let members: HashMap<Uuid, &RosterMember> = roster.members.iter().map(|m| (m.id, m)).collect();
    let mut workload: HashMap<(Uuid, NaiveDate), f32> = HashMap::new();
    let mut task_names: HashMap<Uuid, String> = HashMap::new();
    for task in &draft.tasks {
        task_names.insert(task.id, task.name.clone());
    }
    if let Some(schedule) = &draft.schedule {
        let entry_by_task: HashMap<Uuid, &TaskScheduleEntry> =
            schedule.tasks.iter().map(|e| (e.task_id, e)).collect();
        for assignment in &draft.allocations.assignments {
            for interval in &assignment.intervals {
                let mut cursor = interval.start;
                while cursor <= interval.end {
                    *workload.entry((assignment.resource_id, cursor)).or_insert(0.0) +=
                        interval.hours_per_day;
                    cursor = add_days(cursor, 1);
                }
            }
        }
        for task in &draft.tasks {
            if task.kind != PlanningTaskKind::Work || task.owner_id.is_none() {
                continue;
            }
            if draft.allocations.assignments.iter().any(|a| a.task_id == task.id) {
                continue;
            }
            let Some(entry) = entry_by_task.get(&task.id).copied() else {
                continue;
            };
            let owner = match task.owner_id {
                Some(owner) => owner,
                None => continue,
            };
            let mut cursor = entry.early_start;
            let mut count = 0usize;
            while cursor <= entry.early_finish && count < 20_000 {
                if calendar.is_working(cursor) {
                    count += 1;
                }
                match cursor.succ_opt() {
                    Some(next) => cursor = next,
                    None => break,
                }
            }
            let per_day = if count > 0 { entry.work_hours / count as f32 } else { 0.0 };
            if per_day <= 0.0 {
                continue;
            }
            let mut day = entry.early_start;
            while day <= entry.early_finish {
                *workload.entry((owner, day)).or_insert(0.0) += per_day;
                day = add_days(day, 1);
            }
        }
    }
    let mut grouped: HashMap<Uuid, (f32, Vec<NaiveDate>)> = HashMap::new();
    for ((resource_id, day), hours) in &workload {
        let Some(member) = members.get(resource_id).copied() else {
            continue;
        };
        if member.excluded {
            continue;
        }
        let capacity = member_base_capacity(member, &calendar, *day);
        let over = (*hours - capacity).max(0.0);
        if over > 0.001 {
            let entry = grouped.entry(*resource_id).or_insert((0.0, Vec::new()));
            entry.0 += over;
            entry.1.push(*day);
        }
    }
    let mut ids: Vec<Uuid> = grouped.keys().copied().collect();
    ids.sort();
    let mut rows = Vec::new();
    for id in ids {
        let Some(member) = members.get(&id).copied() else {
            continue;
        };
        let (hours, mut days) = grouped.remove(&id).unwrap_or((0.0, Vec::new()));
        days.sort();
        days.dedup();
        let assigned_tasks: Vec<String> = draft
            .allocations
            .assignments
            .iter()
            .filter(|a| a.resource_id == id)
            .filter_map(|a| task_names.get(&a.task_id).cloned())
            .collect();
        rows.push(json!({
            "resource_id": id,
            "name": member.name,
            "role": member.role,
            "overload_hours": round2(hours),
            "dates": days.iter().map(|d| d.to_string()).collect::<Vec<_>>(),
            "tasks": assigned_tasks,
        }));
    }
    rows
}

pub fn answer_question(draft: &PlanningDraft, question: &str) -> QuestionAnswer {
    let norm = normalize(question);
    let data;
    let answer;
    if norm.contains("sobrecarregad") || norm.contains("overload") || norm.contains("who is") || norm.contains("quem") || norm.contains("capacity") {
        let rows = overload_rows(draft);
        if rows.is_empty() {
            answer = "Ninguem esta sobrecarregado no rascunho atual (ou nao ha equipe nominal para verificar).".to_string();
        } else {
            let parts: Vec<String> = rows
                .iter()
                .map(|row| {
                    format!(
                        "{} ({}) com {} h excedentes",
                        row["name"].as_str().unwrap_or("?"),
                        row["role"].as_str().unwrap_or("?"),
                        row["overload_hours"].as_f64().unwrap_or(0.0)
                    )
                })
                .collect();
            answer = format!("Sobrecarregados: {}.", parts.join("; "));
        }
        data = json!({ "overloaded": rows, "revision": draft.revision });
    } else if norm.contains("por que nao") || norm.contains("why not") || norm.contains("antecipar mais") || norm.contains("earlier") {
        if let Some(sim) = &draft.simulation {
            let bottleneck = sim
                .alternatives
                .iter()
                .filter(|a| !a.feasible)
                .filter_map(|a| a.bottleneck.as_ref())
                .map(|b| b.reason.clone())
                .next()
                .unwrap_or_else(|| "Nenhum gargalo adicional registrado.".to_string());
            answer = format!("{} {}", sim.explanation, bottleneck);
            data = json!(sim);
        } else {
            answer = "Nenhuma simulacao de antecipacao foi executada neste rascunho.".to_string();
            data = json!({ "simulation": null });
        }
    } else if norm.contains("caminho critico") || norm.contains("critical path") {
        let critical: Vec<String> = draft
            .schedule
            .as_ref()
            .map(|s| {
                s.tasks
                    .iter()
                    .filter(|e| e.is_critical && !e.is_milestone)
                    .map(|e| e.name.clone())
                    .collect()
            })
            .unwrap_or_default();
        answer = format!("Caminho critico: {}.", critical.join(" -> "));
        data = json!({ "critical_path": critical });
    } else if norm.contains("faltando") || norm.contains("missing") || norm.contains("unknown") || norm.contains("precisa") {
        let missing: Vec<String> = draft.missing_questions.iter().map(|q| q.question.clone()).collect();
        let errors: Vec<String> = draft.validation.errors.iter().map(|e| e.message.clone()).collect();
        answer = format!(
            "Pendencias: {}. Erros de validacao: {}.",
            if missing.is_empty() { "nenhuma".to_string() } else { missing.join("; ") },
            if errors.is_empty() { "nenhum".to_string() } else { errors.join("; ") }
        );
        data = json!({ "missing_questions": missing, "validation_errors": errors });
    } else {
        let schedule = draft.schedule.as_ref();
        let finish = schedule.map(|s| s.project_finish.to_string()).unwrap_or_else(|| "?".to_string());
        let cost = schedule.map(|s| s.cost.known_cost).unwrap_or(0.0);
        let unfilled = draft.allocations.total_unfilled_hours;
        answer = format!(
            "Rascunho '{}' (revisao {}): previsao {}, custo conhecido {:.2} {}, {} h sem alocacao, {} tarefa(s), {} porta(oes) ilustrativa(s).",
            draft.name,
            draft.revision,
            finish,
            cost,
            draft.inputs.currency,
            round2(unfilled),
            draft.tasks.len(),
            draft.tasks.iter().filter(|t| t.is_approval_gate).count()
        );
        data = json!({
            "draft_id": draft.id,
            "revision": draft.revision,
            "finish": schedule.map(|s| s.project_finish),
            "cost": schedule.map(|s| s.cost.clone()),
            "tasks": draft.tasks.len(),
            "unfilled_hours": unfilled,
        });
    }
    QuestionAnswer {
        question: question.to_string(),
        answer,
        read_only: true,
        changed_plan: false,
        data,
    }
}

pub fn task_ids_for_leaves(tasks: &[PlanningTask]) -> HashSet<Uuid> {
    tasks
        .iter()
        .filter(|t| t.kind != PlanningTaskKind::Summary)
        .map(|t| t.id)
        .collect()
}
