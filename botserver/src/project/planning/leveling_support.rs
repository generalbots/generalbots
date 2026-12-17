//! #4292 — scope, lock, state and deadline helpers for automatic leveling.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use uuid::Uuid;

use super::scheduler::round2;
use super::types::*;

pub fn members_by_id(roster: Option<&RosterSnapshot>) -> HashMap<Uuid, RosterMember> {
    roster
        .map(|snapshot| {
            snapshot
                .members
                .iter()
                .map(|member| (member.id, member.clone()))
                .collect()
        })
        .unwrap_or_default()
}

pub fn package_scope(tasks: &[PlanningTask], root: Uuid) -> HashSet<Uuid> {
    let mut scope = HashSet::new();
    scope.insert(root);
    let mut changed = true;
    while changed {
        changed = false;
        for task in tasks {
            if let Some(parent) = task.parent_id {
                if scope.contains(&parent) && scope.insert(task.id) {
                    changed = true;
                }
            }
        }
    }
    scope
}

pub fn in_scope(
    task: &PlanningTask,
    entry: &TaskScheduleEntry,
    request: &LevelRequest,
    scope_ids: Option<&HashSet<Uuid>>,
) -> bool {
    if let Some(ids) = scope_ids {
        if !ids.contains(&task.id) {
            return false;
        }
    }
    if let Some(start) = request.interval_start {
        if entry.early_finish < start {
            return false;
        }
    }
    if let Some(end) = request.interval_end {
        if entry.early_start > end {
            return false;
        }
    }
    true
}

pub fn locked_tasks(tasks: &[PlanningTask], request: &LevelRequest) -> HashSet<Uuid> {
    let mut locked: HashSet<Uuid> = request.locked_task_ids.iter().copied().collect();
    for task in tasks {
        if task.locked
            || task.pinned
            || task.percent_complete > 0
            || task.actual_start.is_some()
            || task.actual_finish.is_some()
            || task.kind != PlanningTaskKind::Work
            || task.is_approval_gate
        {
            locked.insert(task.id);
        }
    }
    locked
}

pub fn downstream_milestones(task_id: Uuid, tasks: &[PlanningTask]) -> Vec<Uuid> {
    let mut outgoing: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for task in tasks {
        for dep in &task.dependencies {
            outgoing.entry(dep.predecessor_id).or_default().push(task.id);
        }
    }
    let kind_by_id: HashMap<Uuid, &PlanningTask> =
        tasks.iter().map(|task| (task.id, task)).collect();
    let mut stack = vec![task_id];
    let mut seen = HashSet::new();
    let mut milestones = Vec::new();
    while let Some(id) = stack.pop() {
        for succ in outgoing.get(&id).cloned().unwrap_or_default() {
            if !seen.insert(succ) {
                continue;
            }
            if kind_by_id
                .get(&succ)
                .map(|task| task.kind == PlanningTaskKind::Milestone || task.is_approval_gate)
                .unwrap_or(false)
            {
                milestones.push(succ);
            }
            stack.push(succ);
        }
    }
    milestones.sort();
    milestones
}

pub fn signature(tasks: &[PlanningTask]) -> String {
    let mut parts: Vec<String> = tasks
        .iter()
        .map(|task| {
            format!(
                "{}:{:?}:{:?}",
                task.id, task.owner_id, task.start_constraint
            )
        })
        .collect();
    parts.sort();
    parts.join("|")
}

pub fn deadlines_preserved(
    schedule: &ScheduleOutput,
    baseline_finish: NaiveDate,
    preserve_deadlines: bool,
    gate_ids: &HashSet<Uuid>,
    baseline_gates: &HashMap<Uuid, NaiveDate>,
) -> bool {
    if preserve_deadlines && schedule.project_finish > baseline_finish {
        return false;
    }
    for entry in &schedule.tasks {
        if gate_ids.contains(&entry.task_id) {
            if let Some(base) = baseline_gates.get(&entry.task_id) {
                if entry.early_finish > *base {
                    return false;
                }
            }
        }
    }
    true
}

pub fn collect_gate_ids(tasks: &[PlanningTask]) -> HashSet<Uuid> {
    tasks
        .iter()
        .filter(|task| {
            task.is_approval_gate
                || (task.kind == PlanningTaskKind::Milestone && task.goal_id.is_some())
        })
        .map(|task| task.id)
        .collect()
}

pub fn baseline_maps(
    schedule: &ScheduleOutput,
    gate_ids: &HashSet<Uuid>,
) -> (HashMap<Uuid, NaiveDate>, HashMap<Uuid, NaiveDate>) {
    let entries = schedule
        .tasks
        .iter()
        .map(|entry| (entry.task_id, entry.early_finish))
        .collect();
    let gates = schedule
        .tasks
        .iter()
        .filter(|entry| gate_ids.contains(&entry.task_id))
        .map(|entry| (entry.task_id, entry.early_finish))
        .collect();
    (entries, gates)
}

pub fn affected_milestones(
    schedule: &ScheduleOutput,
    gate_ids: &HashSet<Uuid>,
    initial_entries: &HashMap<Uuid, NaiveDate>,
    moves: &[LevelingMove],
    tasks: &[PlanningTask],
) -> Vec<Uuid> {
    let mut affected: Vec<Uuid> = Vec::new();
    for entry in &schedule.tasks {
        let is_gate = entry.is_milestone || gate_ids.contains(&entry.task_id);
        let changed = initial_entries
            .get(&entry.task_id)
            .map(|date| *date != entry.early_finish)
            .unwrap_or(true);
        if is_gate && changed && !affected.contains(&entry.task_id) {
            affected.push(entry.task_id);
        }
    }
    for item in moves {
        for id in downstream_milestones(item.task_id, tasks) {
            if !affected.contains(&id) {
                affected.push(id);
            }
        }
    }
    affected.sort();
    affected
}

pub fn explanation_text(
    before: f32,
    after: f32,
    moves: usize,
    unresolved: usize,
    stopped: bool,
) -> String {
    let before = round2(before);
    let after = round2(after);
    if unresolved == 0 {
        format!("Nivelamento concluido: {moves} movimento(s); sobrecarga {before} h -> {after} h.")
    } else if stopped {
        format!("Busca interrompida no limite de execucao: sobrecarga {before} h -> {after} h; {unresolved} gargalo(s) permanecem.")
    } else {
        format!("Sobrecarga {before} h -> {after} h; {unresolved} gargalo(s) permanecem sob restricoes rigidas (inviavel comprovado).")
    }
}
