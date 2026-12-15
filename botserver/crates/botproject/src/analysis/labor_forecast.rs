use crate::{types::*, ProjectService};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

impl ProjectService {
    pub(crate) async fn labor_forecast(&self, project_id: Uuid) -> Option<LaborForecast> {
        let projects = self.projects.read().await;
        let project = projects.get(&project_id)?;
        let tasks = self.tasks.read().await;
        let resources = self.resources.read().await;
        let assignments = self.assignments.read().await;
        let tasks: HashMap<_, _> = tasks.values()
            .filter(|task| task.project_id == project_id && !task.is_summary)
            .map(|task| (task.id, task))
            .collect();
        let assignments: Vec<_> = assignments.values()
            .filter(|assignment| tasks.contains_key(&assignment.task_id))
            .collect();
        Some(calculate_forecast(project, &tasks, &resources, &assignments))
    }
}

fn calculate_forecast(
    project: &Project,
    tasks: &HashMap<Uuid, &ProjectTask>,
    resources: &HashMap<Uuid, Resource>,
    assignments: &[&ResourceAssignment],
) -> LaborForecast {
    let currency = normalize_labor_currency(&project.settings.currency);
    let fraction_digits = currency.as_deref().map_or(2, currency_fraction_digits);
    let mut forecast = ForecastBuilder { currency, fraction_digits, ..ForecastBuilder::default() };
    let scoped_resource = |assignment: &ResourceAssignment| {
        resources.get(&assignment.resource_id).filter(|resource| resource.project_id == project.id)
    };
    let mut actual_counts = HashMap::<Uuid, usize>::new();
    for assignment in assignments.iter().filter(|assignment| {
        scoped_resource(assignment).is_some_and(|resource| resource.resource_type == ResourceType::Work)
    }) {
        if let Some(labor) = &assignment.labor {
            for actual in &labor.approved_actuals {
                *actual_counts.entry(actual.id).or_default() += 1;
            }
        }
    }

    let mut assigned_tasks = HashSet::new();
    for assignment in assignments {
        let Some(task) = tasks.get(&assignment.task_id) else { continue };
        let resource = scoped_resource(assignment);
        let detail = AssignmentDetail { assignment, task, resource };
        match resource {
            Some(resource) if resource.resource_type == ResourceType::Work => {
                assigned_tasks.insert(task.id);
                forecast.add_work(&detail, resource, &actual_counts);
            }
            None => {
                assigned_tasks.insert(task.id);
                let mut line = detail.line(LaborSource::OutstandingEffort);
                line.issue = Some(LaborInputIssue::MissingAssignment);
                forecast.add(line, None);
            }
            Some(_) => {} // Materials, fees and other fixed costs belong to other budgets.
        }
    }

    for task in tasks.values().filter(|task| {
        !assigned_tasks.contains(&task.id)
            && !task.is_milestone
            && (!task.assigned_to.is_empty() || task.estimated_hours.is_some() || task.actual_hours.is_some())
    }) {
        let mut line = task_line(task, LaborSource::OutstandingEffort);
        line.issue = Some(LaborInputIssue::MissingAssignment);
        forecast.add(line, None);
    }

    forecast.finish(project.settings.labor_budget_minor)
}

struct AssignmentDetail<'a> {
    assignment: &'a ResourceAssignment,
    task: &'a ProjectTask,
    resource: Option<&'a Resource>,
}

impl AssignmentDetail<'_> {
    fn line(&self, source: LaborSource) -> LaborForecastLine {
        let mut line = task_line(self.task, source);
        line.assignment_id = Some(self.assignment.id);
        line.start_date = self.assignment.start_date;
        line.end_date = self.assignment.end_date;
        line.resource_name = self.resource.map_or_else(
            || self.assignment.resource_id.to_string(),
            |resource| resource.name.clone(),
        );
        line
    }
}

fn task_line(task: &ProjectTask, source: LaborSource) -> LaborForecastLine {
    LaborForecastLine {
        task_id: task.id,
        task_name: task.name.clone(),
        assignment_id: None,
        resource_name: String::new(),
        start_date: task.start_date,
        end_date: task.end_date,
        minutes: None,
        rate_kind: None,
        rate_amount: None,
        amount_minor: None,
        currency: None,
        source,
        source_reference: None,
        issue: None,
    }
}

#[derive(Default)]
struct ForecastBuilder {
    currency: Option<String>,
    fraction_digits: u32,
    actual_minor: i128,
    remaining_minor: i128,
    lines: Vec<LaborForecastLine>,
}

impl ForecastBuilder {
    fn add(&mut self, mut line: LaborForecastLine, amount: Option<u64>) {
        if let Some(amount) = amount {
            if line.source == LaborSource::ApprovedActual {
                self.actual_minor += i128::from(amount);
            } else {
                self.remaining_minor += i128::from(amount);
            }
            line.amount_minor = Some(amount.to_string());
        }
        self.lines.push(line);
    }

    fn add_work(
        &mut self,
        detail: &AssignmentDetail<'_>,
        resource: &Resource,
        actual_counts: &HashMap<Uuid, usize>,
    ) {
        if let Some(labor) = &detail.assignment.labor {
            for actual in &labor.approved_actuals {
                self.add_actual(detail, actual, actual_counts.get(&actual.id).copied() != Some(1));
            }
            for (minutes, kind) in [
                (labor.remaining_standard_minutes, LaborRateKind::Standard),
                (labor.remaining_overtime_minutes, LaborRateKind::Overtime),
            ] {
                self.add_remaining(detail, resource, minutes, kind, LaborSource::OutstandingEffort);
            }
            return;
        }

        // The legacy total work value only represents outstanding effort before
        // work starts. Task progress and task cost are not approvals or labor.
        let unstarted = detail.task.status == TaskStatus::NotStarted
            && detail.task.percent_complete == 0
            && detail.task.actual_hours.unwrap_or_default() == 0.0;
        if unstarted {
            let minutes = (f64::from(detail.assignment.work_hours) * 60.0).round();
            let minutes = (minutes > 0.0 && minutes <= f64::from(u32::MAX)).then_some(minutes as u32);
            self.add_remaining(detail, resource, minutes, LaborRateKind::Standard, LaborSource::PlannedEffort);
        } else {
            let mut line = detail.line(LaborSource::ApprovedActual);
            line.issue = Some(LaborInputIssue::MissingActuals);
            self.add(line, None);
            if !matches!(detail.task.status, TaskStatus::Completed | TaskStatus::Cancelled) {
                self.add_remaining(detail, resource, None, LaborRateKind::Standard, LaborSource::OutstandingEffort);
            }
        }
    }

    fn add_actual(&mut self, detail: &AssignmentDetail<'_>, actual: &ApprovedLaborActual, duplicate: bool) {
        let mut line = detail.line(LaborSource::ApprovedActual);
        line.start_date = actual.date;
        line.end_date = actual.date;
        line.minutes = Some(actual.minutes);
        line.rate_kind = Some(actual.rate_kind);
        line.source_reference = Some(actual.source.clone());
        line.currency = normalize_labor_currency(&actual.currency);
        if let Some(currency) = line.currency.as_deref() {
            line.rate_amount = actual.rate_minor.map(|rate| decimal_minor(rate, currency_fraction_digits(currency)));
        }
        line.issue = if duplicate {
            Some(LaborInputIssue::DuplicateActual)
        } else if line.currency.is_none() || line.currency != self.currency {
            Some(LaborInputIssue::IncompatibleCurrency)
        } else {
            None
        };
        let amount = line.issue.is_none().then_some(actual.amount_minor);
        self.add(line, amount);
    }

    fn add_remaining(
        &mut self,
        detail: &AssignmentDetail<'_>,
        resource: &Resource,
        minutes: Option<u32>,
        kind: LaborRateKind,
        source: LaborSource,
    ) {
        if minutes == Some(0) {
            return;
        }
        let mut line = detail.line(source);
        line.minutes = minutes;
        line.rate_kind = Some(kind);
        line.currency = match &resource.rate_currency {
            Some(currency) => normalize_labor_currency(currency),
            None => self.currency.clone(),
        };
        let rate = match kind {
            LaborRateKind::Standard => resource.standard_rate,
            LaborRateKind::Overtime => resource.overtime_rate,
        };
        line.rate_amount = rate.filter(|rate| rate.is_finite() && *rate >= 0.0)
            .map(|rate| if rate == 0.0 { "0".to_string() } else { rate.to_string() });
        let amount = match (minutes, line.rate_amount.as_deref()) {
            (None, _) => Err(LaborInputIssue::MissingEffort),
            (_, None) => Err(LaborInputIssue::MissingRate),
            (Some(_), Some(_)) if line.currency.is_none() || line.currency != self.currency => {
                Err(LaborInputIssue::IncompatibleCurrency)
            }
            (Some(minutes), Some(rate)) => estimate_minor(rate, minutes, self.fraction_digits)
                .ok_or(LaborInputIssue::InvalidAmount),
        };
        match amount {
            Ok(amount) => self.add(line, Some(amount)),
            Err(issue) => {
                line.issue = Some(issue);
                self.add(line, None);
            }
        }
    }

    fn finish(mut self, budget: Option<u64>) -> LaborForecast {
        self.lines.sort_by(|a, b| {
            (&a.task_name, a.task_id, a.assignment_id, a.start_date, a.end_date, &a.source_reference)
                .cmp(&(&b.task_name, b.task_id, b.assignment_id, b.start_date, b.end_date, &b.source_reference))
        });
        let partial = self.currency.is_none() || self.lines.iter().any(|line| line.issue.is_some());
        let total = self.actual_minor + self.remaining_minor;
        LaborForecast {
            currency: self.currency,
            fraction_digits: self.fraction_digits,
            budget_minor: budget.map(|budget| budget.to_string()),
            actual_minor: self.actual_minor.to_string(),
            remaining_minor: self.remaining_minor.to_string(),
            known_minor: total.to_string(),
            forecast_minor: (!partial).then(|| total.to_string()),
            variance_minor: budget.filter(|_| !partial).map(|budget| (total - i128::from(budget)).to_string()),
            partial,
            lines: self.lines,
        }
    }
}

// Rates are stored as floats for older callers. Parse their decimal text at
// the boundary and round once, after multiplying by explicit working minutes.
fn estimate_minor(rate: &str, minutes: u32, fraction_digits: u32) -> Option<u64> {
    let (whole, fraction) = rate.split_once('.').unwrap_or((rate, ""));
    let fraction = fraction.trim_end_matches('0');
    let units: u128 = format!("{whole}{fraction}").parse().ok()?;
    let numerator = units.checked_mul(u128::from(minutes))?
        .checked_mul(10_u128.checked_pow(fraction_digits)?)?;
    let denominator = 60_u128.checked_mul(10_u128.checked_pow(u32::try_from(fraction.len()).ok()?)?)?;
    let rounded = numerator.checked_add(denominator / 2)? / denominator;
    u64::try_from(rounded).ok()
}

fn decimal_minor(minor: u64, fraction_digits: u32) -> String {
    if fraction_digits == 0 {
        return minor.to_string();
    }
    let scale = 10_u64.pow(fraction_digits);
    let width = fraction_digits as usize;
    format!("{}.{:0width$}", minor / scale, minor % scale)
}

#[cfg(test)]
#[path = "labor_forecast_tests.rs"]
mod tests;
