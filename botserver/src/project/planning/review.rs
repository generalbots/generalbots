//! Read-only planning queries and snapshot identity. Questions never mutate a
//! draft revision or committed project rows.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use super::calendar::WorkCalendar;
use super::roster::{add_assignment_workload, member_base_capacity};
use super::scheduler::{round2, task_work_hours};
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
            let member = roster
                .members
                .iter()
                .find(|item| item.id == assignment.resource_id);
            add_assignment_workload(assignment, member, &calendar, &mut workload);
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
            let member = roster.members.iter().find(|item| item.id == owner);
            let private_ranges = member
                .filter(|item| item.private_calendar && !item.availability.is_empty())
                .map(|item| item.availability.as_slice());
            let mut days: Vec<NaiveDate> = Vec::new();
            let mut cursor = entry.early_start;
            for _ in 0..20_000 {
                if cursor > entry.early_finish {
                    break;
                }
                let working = match private_ranges {
                    Some(ranges) => ranges
                        .iter()
                        .any(|range| cursor >= range.start && cursor <= range.end),
                    None => calendar.is_working(cursor),
                };
                if working {
                    days.push(cursor);
                }
                match cursor.succ_opt() {
                    Some(next) => cursor = next,
                    None => break,
                }
            }
            let hours = if entry.work_hours > 0.0 {
                entry.work_hours
            } else {
                task_work_hours(
                    task,
                    task.duration_days.unwrap_or(entry.duration_days.max(1)),
                    &calendar,
                )
            };
            let per_day = if days.is_empty() {
                0.0
            } else {
                hours / days.len() as f32
            };
            if per_day <= 0.0 {
                continue;
            }
            for day in days {
                *workload.entry((owner, day)).or_insert(0.0) += per_day;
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

pub fn answer_question_for(
    draft: &PlanningDraft,
    question: &str,
    include_cost: bool,
) -> QuestionAnswer {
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
        data = json!({
            "overloaded": rows,
            "revision": draft.revision,
            "unfilled": draft.allocations.unfilled,
            "vacancies": draft.allocations.vacancies,
            "total_unfilled_hours": draft.allocations.total_unfilled_hours,
            "resource_overload_hours": draft
                .schedule
                .as_ref()
                .map(|schedule| schedule.resource_overload_hours)
                .unwrap_or(0.0),
            "missing_questions": draft.missing_questions,
        });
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
        data = json!({
            "critical_path": critical,
            "finish": draft.schedule.as_ref().map(|s| s.project_finish),
            "shortfall_working_days": draft.schedule.as_ref().map(|s| s.shortfall_working_days).unwrap_or(0),
            "meets_target": draft.schedule.as_ref().map(|s| s.meets_target).unwrap_or(true),
            "revision": draft.revision,
        });
    } else if norm.contains("marco")
        || norm.contains("milestone")
        || norm.contains("gate")
        || norm.contains("portao")
        || norm.contains("driving")
        || norm.contains("cadeia")
        || norm.contains("trace")
    {
        let schedule = draft.schedule.as_ref();
        let selected = draft
            .tasks
            .iter()
            .filter(|task| {
                task.kind == PlanningTaskKind::Milestone || task.is_approval_gate
            })
            .find(|task| norm.contains(&normalize(&task.name)))
            .map(|task| task.id);
        let trace = selected
            .and_then(|id| {
                schedule.and_then(|value| {
                    value
                        .milestone_traces
                        .iter()
                        .find(|trace| trace.milestone_id == id)
                })
            })
            .or_else(|| schedule.and_then(|value| value.milestone_traces.first()));
        if let Some(trace) = trace {
            let chain_names: Vec<String> = trace
                .chain
                .iter()
                .rev()
                .filter_map(|id| {
                    draft
                        .tasks
                        .iter()
                        .find(|task| task.id == *id)
                        .map(|task| task.name.clone())
                })
                .collect();
            answer = format!(
                "Marco '{}' em {}; cadeia dirigente: {}.",
                trace.milestone_name,
                trace.date,
                if chain_names.is_empty() {
                    "restricao inicial".to_string()
                } else {
                    chain_names.join(" -> ")
                }
            );
            data = json!({
                "milestone_trace": trace,
                "chain": chain_names,
                "milestone_id": trace.milestone_id,
                "revision": draft.revision,
            });
        } else {
            answer = "Nenhuma trilha de marco registrada neste rascunho.".to_string();
            data = json!({ "milestone_trace": null, "revision": draft.revision });
        }
    } else if norm.contains("custo")
        || norm.contains("cost")
        || norm.contains("orcamento")
        || norm.contains("budget")
        || norm.contains("rate")
        || norm.contains("taxa")
        || norm.contains("preco")
        || norm.contains("price")
    {
        let schedule = draft.schedule.as_ref();
        if !include_cost {
            answer = "Custo restrito por permissao: o resumo nao expoe valores deste rascunho.".to_string();
            data = json!({
                "cost": null,
                "cost_restricted": true,
                "revision": draft.revision,
            });
        } else if let Some(value) = schedule {
            let cost = &value.cost;
            answer = format!(
                "Custo conhecido {:.2} {} (faixa {:.2}-{:.2}); {} h sem taxa; {} h sem alocacao; total {:.2} h; {}.",
                cost.known_cost,
                cost.currency,
                cost.low_cost,
                cost.high_cost,
                round2(cost.unrated_hours),
                round2(cost.unstaffed_hours),
                round2(cost.total_hours),
                if cost.approved_baseline {
                    "baseline aprovada"
                } else {
                    "estimativa proposta, nao baseline aprovada"
                }
            );
            data = json!({
                "cost": cost,
                "finish": value.project_finish,
                "revision": draft.revision,
            });
        } else {
            answer = "Ainda nao ha custo calculado para este rascunho.".to_string();
            data = json!({ "cost": null, "revision": draft.revision });
        }
    } else if norm.contains("faltando") || norm.contains("missing") || norm.contains("unknown") || norm.contains("precisa") {
        let missing: Vec<String> = draft.missing_questions.iter().map(|q| q.question.clone()).collect();
        let errors: Vec<String> = draft.validation.errors.iter().map(|e| e.message.clone()).collect();
        answer = format!(
            "Pendencias: {}. Erros de validacao: {}.",
            if missing.is_empty() { "nenhuma".to_string() } else { missing.join("; ") },
            if errors.is_empty() { "nenhum".to_string() } else { errors.join("; ") }
        );
        data = json!({ "missing_questions": missing, "validation_errors": errors });
    } else if norm.contains("atras")
        || norm.contains("delay")
        || norm.contains("prazo revisado")
        || norm.contains("revised deadline")
        || norm.contains("deadline")
        || norm.contains("prazo")
    {
        let schedule = draft.schedule.as_ref();
        let finish = schedule.map(|s| s.project_finish);
        let target = schedule.and_then(|s| s.target_finish);
        let shortfall = schedule.map(|s| s.shortfall_working_days).unwrap_or(0);
        let meets = schedule.map(|s| s.meets_target).unwrap_or(true);
        let blockers: Vec<String> = draft
            .tasks
            .iter()
            .filter(|task| task.is_approval_gate && draft.missing_questions.iter().any(|q| q.changes_outcome))
            .map(|task| task.name.clone())
            .collect();
        answer = if meets && target.is_none() {
            format!(
                "Previsao atual: {}. Nenhum prazo alvo foi definido; o atraso nao pode ser comparado a um alvo.",
                finish.map(|d| d.to_string()).unwrap_or_else(|| "?".to_string())
            )
        } else if meets {
            format!(
                "Previsao atual {} atende o prazo revisado {}.",
                finish.map(|d| d.to_string()).unwrap_or_else(|| "?".to_string()),
                target.map(|d| d.to_string()).unwrap_or_else(|| "?".to_string())
            )
        } else {
            format!(
                "Previsao atual {} contra o prazo revisado {}: atraso de {} dia(s) uteis. Bloqueios a verificar: {}.",
                finish.map(|d| d.to_string()).unwrap_or_else(|| "?".to_string()),
                target.map(|d| d.to_string()).unwrap_or_else(|| "?".to_string()),
                shortfall.max(0),
                if blockers.is_empty() {
                    "sem portoes adicionais".to_string()
                } else {
                    blockers.join(", ")
                }
            )
        };
        data = json!({
            "finish": finish,
            "target_finish": target,
            "shortfall_working_days": shortfall,
            "meets_target": meets,
            "blockers": blockers,
            "revision": draft.revision,
        });
    } else {
        let schedule = draft.schedule.as_ref();
        let finish = schedule.map(|s| s.project_finish.to_string()).unwrap_or_else(|| "?".to_string());
        let unfilled = draft.allocations.total_unfilled_hours;
        let (cost_text, cost_data) = if include_cost {
            match schedule {
                Some(value) => (
                    format!(
                        "custo conhecido {:.2} {} ({} h sem taxa, {} h sem alocacao, {})",
                        value.cost.known_cost,
                        value.cost.currency,
                        round2(value.cost.unrated_hours),
                        round2(value.cost.unstaffed_hours),
                        if value.cost.partial { "parcial" } else { "completo" }
                    ),
                    json!(value.cost),
                ),
                None => ("custo indisponivel".to_string(), Value::Null),
            }
        } else {
            (
                "custo restrito por permissao".to_string(),
                Value::Null,
            )
        };
        let deadline_text = match schedule.and_then(|s| s.target_finish.map(|t| (t, s))) {
            Some((target, value)) if value.meets_target => {
                format!(", alvo {} atendido", target)
            }
            Some((target, value)) => {
                format!(
                    ", alvo {} com atraso de {} dia(s) util(eis)",
                    target, value.shortfall_working_days
                )
            }
            None => String::new(),
        };
        answer = format!(
            "Rascunho '{}' (revisao {}): previsao {}{}, {}, {} h sem alocacao, {} tarefa(s), {} porta(oes) ilustrativa(s).",
            draft.name,
            draft.revision,
            finish,
            deadline_text,
            cost_text,
            round2(unfilled),
            draft.tasks.len(),
            draft.tasks.iter().filter(|t| t.is_approval_gate).count()
        );
        let mut data_value = json!({
            "draft_id": draft.id,
            "revision": draft.revision,
            "finish": schedule.map(|s| s.project_finish),
            "target_finish": schedule.and_then(|s| s.target_finish),
            "shortfall_working_days": schedule.map(|s| s.shortfall_working_days).unwrap_or(0),
            "meets_target": schedule.map(|s| s.meets_target).unwrap_or(true),
            "cost": cost_data,
            "tasks": draft.tasks.len(),
            "unfilled_hours": unfilled,
        });
        if !include_cost {
            if let Some(object) = data_value.as_object_mut() {
                object.insert("cost_restricted".to_string(), json!(true));
            }
        }
        data = data_value;
    }
    QuestionAnswer {
        question: question.to_string(),
        answer,
        read_only: true,
        changed_plan: false,
        data,
    }
}

pub fn answer_question(draft: &PlanningDraft, question: &str) -> QuestionAnswer {
    answer_question_for(draft, question, true)
}

pub fn task_ids_for_leaves(tasks: &[PlanningTask]) -> HashSet<Uuid> {
    tasks
        .iter()
        .filter(|t| t.kind != PlanningTaskKind::Summary)
        .map(|t| t.id)
        .collect()
}
