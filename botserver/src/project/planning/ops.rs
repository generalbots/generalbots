//! Draft lifecycle operations (#4287–#4293). Every mutation stays inside the
//! draft registry; committed Project rows are only written by `publish`.

use chrono::{NaiveDate, Utc};
use uuid::Uuid;

use super::brief::{default_relative_start, missing_questions, parse_brief, BriefOperation};
use super::calendar::{add_calendar_months, WorkCalendar};
use super::leveling::{apply_leveling_moves, level_resources};
use super::review::{availability_snapshot_id, answer_question, QuestionAnswer};
use super::roster::allocate_roster;
use super::scheduler::calculate_schedule;
use super::simulation::simulate_earlier;
use super::types::*;
use super::wbs::{
    refine_scope, rollup_summaries, stable_uuid, validate_wbs, DeterministicPlanProvider,
    WorkPlanProvider,
};

pub fn create_draft(
    organization_id: Uuid,
    owner_id: Uuid,
    request: CreatePlanningDraftRequest,
) -> PlanningDraft {
    let brief = request
        .brief
        .clone()
        .or_else(|| request.request.clone())
        .unwrap_or_default();
    let analysis = parse_brief(&brief);
    let id = Uuid::new_v4();
    let mut inputs = analysis.inputs.clone();
    if request.start_date.is_some() {
        inputs.start_date = request.start_date;
    }
    if request.horizon_months.is_some() {
        inputs.horizon_months = request.horizon_months;
    }
    if request.headcount_ceiling.is_some() {
        inputs.headcount_ceiling = request.headcount_ceiling;
    }
    if request.budget.is_some() {
        inputs.budget = request.budget;
    }
    if let Some(currency) = request.currency.clone() {
        inputs.currency = currency;
    }
    if request.target_finish.is_some() {
        inputs.target_finish = request.target_finish;
    }
    inputs.roster_supplied = request.roster.is_some();
    if inputs.currency.is_empty() {
        inputs.currency = "USD".to_string();
    }
    let calendar = request.calendar.unwrap_or_default();
    let mut assumptions = draft_assumptions(&inputs, &analysis.operation);
    if let Some(site) = &inputs.site_calendar {
        assumptions.push(format!(
            "Calendario de site '{}' assumido como segunda-sexta, 8h/dia, sujeito a edicao.",
            site
        ));
    }
    let seed = id.to_string();
    let provider = DeterministicPlanProvider;
    let mut tasks = provider.generate(&seed, &inputs);
    rollup_summaries(&mut tasks);
    let validation = validate_wbs(&tasks);
    let missing = missing_questions(&inputs);
    let mut draft = PlanningDraft {
        id,
        organization_id,
        owner_id,
        name: analysis.name.clone(),
        brief,
        inputs,
        status: DraftStatus::Draft,
        revision: 1,
        active_project_id: request.active_project_id,
        source_revision: None,
        calendar,
        assumptions,
        missing_questions: missing,
        tasks,
        roster: request.roster,
        allocations: AllocationPlan::default(),
        schedule: None,
        comparison: None,
        leveling: None,
        simulation: None,
        change_preview: None,
        validation,
        availability_snapshot_id: None,
        export_capabilities: ExportCapabilities {
            xml: true,
            mpp: false,
            mpp_label: "Project XML (.xml) export is supported; native Microsoft Project (.mpp) write is not supported yet. Review and approve the draft without waiting for native MPP export.".to_string(),
            source_uids_preserved: true,
        },
        published_project_id: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    };
    recalculate_draft(&mut draft);
    draft
}

fn draft_assumptions(inputs: &PlanningInputs, operation: &BriefOperation) -> Vec<String> {
    let mut out = Vec::new();
    let _ = operation;
    if inputs.start_date.is_none() {
        out.push(
            "Sem data de inicio: meses relativos a aprovacao (inicio no primeiro dia do mes corrente)."
                .to_string(),
        );
    }
    if inputs.headcount_ceiling.is_none() {
        out.push("Teto de pessoas nao informado: demanda planejada por papel.".to_string());
    }
    if !inputs.roster_supplied {
        out.push(
            "Nenhuma equipe informada: atribuicoes nominais indisponiveis; plano usa demanda por papel e vagas."
                .to_string(),
        );
    }
    if inputs.horizon_months.is_some() || inputs.target_finish.is_some() {
        out.push("Prazo solicitado tratado como alvo; a viabilidade e calculada, nao presumida.".to_string());
    }
    out.push(
        "Portoes de aprovacao sao ilustrativos e exigem revisao especializada; nenhuma aprovacao regulatoria e presumida."
            .to_string(),
    );
    out
}

pub fn effective_project_start(draft: &PlanningDraft) -> NaiveDate {
    draft
        .inputs
        .start_date
        .unwrap_or_else(default_relative_start)
}

pub fn effective_target_finish(draft: &PlanningDraft) -> Option<NaiveDate> {
    if let Some(target) = draft.inputs.target_finish {
        return Some(target);
    }
    draft.inputs.horizon_months.map(|months| {
        add_calendar_months(effective_project_start(draft), months as i32)
    })
}

pub fn recalculate_draft(draft: &mut PlanningDraft) {
    rollup_summaries(&mut draft.tasks);
    draft.validation = validate_wbs(&draft.tasks);
    draft.validation.unresolved_questions = draft
        .missing_questions
        .iter()
        .filter(|q| q.changes_outcome)
        .map(|q| q.question.clone())
        .collect();
    let start = effective_project_start(draft);
    let target = effective_target_finish(draft);
    let base_schedule = calculate_schedule(
        &draft.tasks,
        &draft.calendar,
        start,
        target,
        draft.roster.as_ref(),
        None,
        draft.revision,
    );
    let pinned: Vec<ProposedAssignment> = draft
        .allocations
        .assignments
        .iter()
        .filter(|a| a.locked)
        .cloned()
        .collect();
    let calendar = WorkCalendar::from_settings(&draft.calendar);
    let mut plan = allocate_roster(
        &draft.tasks,
        &base_schedule.tasks,
        &calendar,
        draft.roster.as_ref(),
        None,
        &[],
        &pinned,
        &[],
        draft.revision,
    );
    if !pinned.is_empty() {
        for pin in &pinned {
            if !plan.assignments.iter().any(|a| a.id == pin.id || (a.task_id == pin.task_id && a.resource_id == pin.resource_id)) {
                plan.assignments.push(pin.clone());
            }
        }
    }
    let schedule = calculate_schedule(
        &draft.tasks,
        &draft.calendar,
        start,
        target,
        draft.roster.as_ref(),
        Some(&plan),
        draft.revision,
    );
    draft.allocations = plan;
    draft.schedule = Some(schedule);
    draft.missing_questions = missing_questions(&draft.inputs);
    draft.availability_snapshot_id = Some(availability_snapshot_id(draft));
}

pub fn update_draft_fields(
    draft: &mut PlanningDraft,
    request: UpdateDraftRequest,
) -> Result<(), String> {
    if let Some(name) = request.name {
        if !name.trim().is_empty() {
            draft.name = name;
        }
    }
    if let Some(start) = request.start_date {
        draft.inputs.start_date = Some(start);
    }
    if let Some(target) = request.target_finish {
        draft.inputs.target_finish = Some(target);
    }
    if let Some(horizon) = request.horizon_months {
        if horizon == 0 || horizon > 600 {
            return Err("horizon_months must be between 1 and 600".to_string());
        }
        draft.inputs.horizon_months = Some(horizon);
    }
    if let Some(headcount) = request.headcount_ceiling {
        if headcount == 0 {
            return Err("headcount_ceiling must be greater than zero".to_string());
        }
        draft.inputs.headcount_ceiling = Some(headcount);
    }
    if let Some(budget) = request.budget {
        if !budget.is_finite() || budget < 0.0 {
            return Err("budget must be a non-negative number".to_string());
        }
        draft.inputs.budget = Some(budget);
    }
    if let Some(currency) = request.currency {
        if !currency.trim().is_empty() {
            draft.inputs.currency = currency;
        }
    }
    if let Some(calendar) = request.calendar {
        draft.calendar = calendar;
    }
    if let Some(roster) = request.roster {
        draft.inputs.roster_supplied = true;
        draft.roster = Some(roster);
    }
    draft.revision = draft.revision.saturating_add(1);
    draft.missing_questions = missing_questions(&draft.inputs);
    recalculate_draft(draft);
    draft.updated_at = Utc::now();
    Ok(())
}

pub fn apply_turn(
    draft: &mut PlanningDraft,
    message: &str,
    roster_update: Option<RosterSnapshot>,
) -> Result<Option<QuestionAnswer>, String> {
    let analysis = parse_brief(message);
    if analysis.operation == BriefOperation::ReadOnlyQuestion {
        let answer = answer_question(draft, message);
        return Ok(Some(answer));
    }
    if let Some(roster) = roster_update {
        draft.inputs.roster_supplied = true;
        draft.roster = Some(roster);
        draft.revision = draft.revision.saturating_add(1);
    }
    match &analysis.operation {
        BriefOperation::ReadOnlyQuestion => Ok(None),
        BriefOperation::CreateOrUpdateDraft => {
            if analysis.inputs.start_date.is_some() {
                draft.inputs.start_date = analysis.inputs.start_date;
            }
            if analysis.inputs.horizon_months.is_some() {
                draft.inputs.horizon_months = analysis.inputs.horizon_months;
            }
            if analysis.inputs.headcount_ceiling.is_some() {
                draft.inputs.headcount_ceiling = analysis.inputs.headcount_ceiling;
            }
            if analysis.inputs.budget.is_some() {
                draft.inputs.budget = analysis.inputs.budget;
            }
            if !message.trim().is_empty() {
                if draft.brief.trim().is_empty() {
                    draft.brief = message.trim().to_string();
                } else if !draft.brief.contains(message.trim()) {
                    draft.brief.push_str("\n");
                    draft.brief.push_str(message.trim());
                }
            }
            if draft.tasks.is_empty() {
                let seed = draft.id.to_string();
                let provider = DeterministicPlanProvider;
                draft.tasks = provider.generate(&seed, &draft.inputs);
            }
            draft.revision = draft.revision.saturating_add(1);
            draft.missing_questions = missing_questions(&draft.inputs);
            recalculate_draft(draft);
            draft.updated_at = Utc::now();
            Ok(None)
        }
        BriefOperation::AllocateRoster => {
            let request = AllocateRosterRequest::default();
            allocate_draft(draft, request)?;
            Ok(None)
        }
        BriefOperation::LevelResources => {
            let request = LevelRequest {
                scope: Some("project".to_string()),
                ..LevelRequest::default()
            };
            level_draft(draft, request)?;
            Ok(None)
        }
        BriefOperation::SimulateEarlier { months } => {
            let request = SimulateEarlierRequest {
                months: Some(*months),
                ..SimulateEarlierRequest::default()
            };
            simulate_draft(draft, request)?;
            Ok(None)
        }
        BriefOperation::RefineScope { scope } => {
            let seed = draft.id.to_string();
            let preview = refine_scope(&mut draft.tasks, scope, &seed, &[]);
            draft.change_preview = Some(preview);
            draft.revision = draft.revision.saturating_add(1);
            recalculate_draft(draft);
            draft.updated_at = Utc::now();
            Ok(None)
        }
    }
}

pub fn edit_task(draft: &mut PlanningDraft, request: TaskEditRequest) -> Result<(), String> {
    let task_id = request
        .task_id
        .or_else(|| {
            request
                .name
                .as_ref()
                .and_then(|name| draft.tasks.iter().find(|t| t.name == *name).map(|t| t.id))
        })
        .ok_or_else(|| "task_id is required".to_string())?;
    let Some(task) = draft.tasks.iter().find(|t| t.id == task_id) else {
        return Err(format!("task {task_id} not found"));
    };
    let mut copy = task.clone();
    if let Some(name) = request.name.clone() {
        if request.task_id.is_some() || copy.name == name {
            if name.trim().is_empty() {
                return Err("task name cannot be empty".to_string());
            }
            copy.name = name;
        }
    }
    if let Some(duration) = request.duration_days {
        if duration > 36_500 {
            return Err("duration_days is out of range".to_string());
        }
        copy.duration_days = Some(duration);
    }
    if request.effort_low_hours.is_some() || request.effort_high_hours.is_some() {
        let low = request
            .effort_low_hours
            .or_else(|| copy.effort.as_ref().map(|e| e.low_hours))
            .unwrap_or(1.0);
        let high = request
            .effort_high_hours
            .or_else(|| copy.effort.as_ref().map(|e| e.high_hours))
            .unwrap_or(low);
        if !low.is_finite() || !high.is_finite() || low <= 0.0 || high < low {
            return Err("effort range must be positive with high >= low".to_string());
        }
        copy.effort = Some(EstimateRange {
            low_hours: low,
            high_hours: high,
            confidence: 0.9,
            provenance: EstimateProvenance::User,
        });
    }
    if let Some(owner) = request.owner_id {
        copy.owner_id = Some(owner);
    }
    if let Some(start) = request.start_constraint {
        copy.start_constraint = Some(start);
    }
    if let Some(pinned) = request.pinned {
        copy.pinned = pinned;
    }
    if let Some(locked) = request.locked {
        copy.locked = locked;
    }
    if let Some(remove) = request.remove_dependency {
        copy.dependencies.retain(|d| d.predecessor_id != remove);
    }
    if let Some(pred) = request.add_predecessor {
        if pred == copy.id {
            return Err("task cannot depend on itself".to_string());
        }
        let dep = PlanningDependency {
            predecessor_id: pred,
            dependency_type: request
                .dependency_type
                .unwrap_or(crate::project::DependencyType::FinishToStart),
            lag_days: request.lag_days.unwrap_or(0),
            hard: true,
            allow_overlap: false,
        };
        if let Some(existing) = copy
            .dependencies
            .iter_mut()
            .find(|d| d.predecessor_id == pred)
        {
            *existing = dep;
        } else {
            copy.dependencies.push(dep);
        }
    }
    copy.manual = true;
    if let Some(slot) = draft.tasks.iter_mut().find(|t| t.id == task_id) {
        *slot = copy;
    }
    draft.revision = draft.revision.saturating_add(1);
    recalculate_draft(draft);
    if draft.validation.errors.iter().any(|e| e.task_id == Some(task_id)) {
        let messages: Vec<String> = draft
            .validation
            .errors
            .iter()
            .filter(|e| e.task_id == Some(task_id))
            .map(|e| e.message.clone())
            .collect();
        return Err(messages.join("; "));
    }
    draft.updated_at = Utc::now();
    Ok(())
}

pub fn allocate_draft(
    draft: &mut PlanningDraft,
    request: AllocateRosterRequest,
) -> Result<(), String> {
    if let Some(roster) = request.roster {
        draft.inputs.roster_supplied = true;
        draft.roster = Some(roster);
        draft.missing_questions = missing_questions(&draft.inputs);
    }
    draft.revision = draft.revision.saturating_add(1);
    let start = effective_project_start(draft);
    let target = effective_target_finish(draft);
    let schedule = calculate_schedule(
        &draft.tasks,
        &draft.calendar,
        start,
        target,
        draft.roster.as_ref(),
        None,
        draft.revision,
    );
    let calendar = WorkCalendar::from_settings(&draft.calendar);
    let mut pinned: Vec<ProposedAssignment> = draft
        .allocations
        .assignments
        .iter()
        .filter(|a| a.locked)
        .cloned()
        .collect();
    for pin in request.pinned_assignments {
        if !pinned.iter().any(|p| p.id == pin.id) {
            let mut pin = pin;
            pin.locked = true;
            pinned.push(pin);
        }
    }
    let mut plan = allocate_roster(
        &draft.tasks,
        &schedule.tasks,
        &calendar,
        draft.roster.as_ref(),
        Some(&draft.allocations),
        &request.excluded_resource_ids,
        &pinned,
        &request.rerun_task_ids,
        draft.revision,
    );
    for pin in &pinned {
        if !plan.assignments.iter().any(|a| a.id == pin.id || (a.task_id == pin.task_id && a.resource_id == pin.resource_id)) {
            plan.assignments.push(pin.clone());
        }
    }
    let final_schedule = calculate_schedule(
        &draft.tasks,
        &draft.calendar,
        start,
        target,
        draft.roster.as_ref(),
        Some(&plan),
        draft.revision,
    );
    draft.allocations = plan;
    draft.schedule = Some(final_schedule);
    draft.availability_snapshot_id = Some(availability_snapshot_id(draft));
    draft.updated_at = Utc::now();
    Ok(())
}

pub fn level_draft(
    draft: &mut PlanningDraft,
    mut request: LevelRequest,
) -> Result<LevelingResult, String> {
    if let Some(previous) = &draft.leveling {
        for rejected in &request.rejected_move_ids {
            if let Some(found) = previous.moves.iter().find(|m| m.id == *rejected) {
                if !request.locked_task_ids.contains(&found.task_id) {
                    request.locked_task_ids.push(found.task_id);
                }
            }
        }
    }
    draft.revision = draft.revision.saturating_add(1);
    let start = effective_project_start(draft);
    let target = effective_target_finish(draft);
    let result = level_resources(
        &draft.tasks,
        &draft.calendar,
        start,
        target,
        draft.roster.as_ref(),
        Some(&draft.allocations),
        &request,
        draft.revision,
    );
    if request.apply.unwrap_or(false) {
        draft.tasks = apply_leveling_moves(&draft.tasks, &result.moves);
        recalculate_draft(draft);
    }
    draft.leveling = Some(result.clone());
    draft.updated_at = Utc::now();
    Ok(result)
}

pub fn simulate_draft(
    draft: &mut PlanningDraft,
    mut request: SimulateEarlierRequest,
) -> Result<SimulationResult, String> {
    if let Some(roster) = request.roster.take() {
        draft.inputs.roster_supplied = true;
        draft.roster = Some(roster);
        draft.missing_questions = missing_questions(&draft.inputs);
    }
    let start = effective_project_start(draft);
    let result = simulate_earlier(
        &draft.tasks,
        &draft.calendar,
        start,
        draft.roster.as_ref(),
        Some(&draft.allocations),
        &request,
        draft.revision,
    );
    if let Some(selected) = result.selected_alternative_id.clone() {
        if let Some(alternative) = result
            .alternatives
            .iter()
            .find(|a| a.id == selected && a.feasible && !a.proposed_tasks.is_empty())
        {
            draft.tasks = alternative.proposed_tasks.clone();
            draft.revision = draft.revision.saturating_add(1);
            recalculate_draft(draft);
        }
    }
    draft.simulation = Some(result.clone());
    draft.availability_snapshot_id = Some(availability_snapshot_id(draft));
    draft.updated_at = Utc::now();
    Ok(result)
}

pub fn comparison_with_project(
    draft: &PlanningDraft,
    before_finish: Option<NaiveDate>,
    before_cost: f64,
    before_tasks: &[crate::project::ProjectTask],
) -> ComparisonSummary {
    let after = draft.schedule.as_ref();
    let after_finish = after.map(|s| s.project_finish);
    let after_cost = after.map(|s| s.cost.known_cost).unwrap_or(0.0);
    let names_before: std::collections::HashSet<String> = before_tasks
        .iter()
        .map(|t| t.name.clone())
        .collect();
    let names_after: std::collections::HashSet<String> = draft
        .tasks
        .iter()
        .filter(|t| t.kind == PlanningTaskKind::Work)
        .map(|t| t.name.clone())
        .collect();
    let added = names_after.difference(&names_before).count();
    let removed = names_before.difference(&names_after).count();
    let changed = draft
        .tasks
        .iter()
        .filter(|t| t.kind == PlanningTaskKind::Work)
        .filter(|t| {
            before_tasks
                .iter()
                .any(|b| b.name == t.name && b.duration_days != t.duration_days.unwrap_or(b.duration_days))
        })
        .count();
    ComparisonSummary {
        project_id: draft.active_project_id,
        before_finish,
        after_finish,
        before_cost: super::scheduler::round2_f64(before_cost),
        after_cost: super::scheduler::round2_f64(after_cost),
        added_tasks: added,
        removed_tasks: removed,
        changed_tasks: changed,
        summary: format!(
            "Antes: {:?} / {:.2}; depois: {:?} / {:.2}; +{} -{} ~{} tarefas.",
            before_finish, before_cost, after_finish, after_cost, added, removed, changed
        ),
    }
}

pub fn deterministic_task_id(draft_id: Uuid, task_id: Uuid, suffix: &str) -> Uuid {
    stable_uuid(&draft_id.to_string(), &format!("{task_id}:{suffix}"))
}
