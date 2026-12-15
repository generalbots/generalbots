use super::*;
use chrono::{NaiveDate, Utc};

struct Fixture {
    project: Project,
    task: ProjectTask,
    resources: HashMap<Uuid, Resource>,
    assignments: Vec<ResourceAssignment>,
}

impl Fixture {
    fn new() -> Self {
        let date = NaiveDate::from_ymd_opt(2026, 6, 8).unwrap_or(NaiveDate::MIN);
        let now = Utc::now();
        let project = Project {
            id: Uuid::from_u128(1),
            organization_id: Uuid::from_u128(2),
            owner_id: Uuid::from_u128(3),
            name: "Labor fixture".into(),
            description: None,
            start_date: date,
            end_date: None,
            status: ProjectStatus::Active,
            created_at: now,
            updated_at: now,
            settings: ProjectSettings {
                currency: "BRL".into(),
                labor_budget_minor: Some(50_000),
                ..ProjectSettings::default()
            },
        };
        let task = ProjectTask {
            id: Uuid::from_u128(4),
            project_id: project.id,
            parent_id: None,
            name: "Install shelving".into(),
            description: None,
            task_type: TaskType::Task,
            start_date: date,
            end_date: date,
            duration_days: 1,
            duration_working_minutes: None,
            percent_complete: 30,
            status: TaskStatus::InProgress,
            priority: TaskPriority::Normal,
            assigned_to: Vec::new(),
            dependencies: Vec::new(),
            estimated_hours: None,
            actual_hours: Some(4.0),
            cost: Some(999.0), // A fixed task charge must not affect labor.
            notes: None,
            wbs: "1".into(),
            outline_level: 1,
            is_milestone: false,
            is_summary: false,
            is_critical: false,
            created_at: now,
            updated_at: now,
        };
        let mut resources = HashMap::new();
        let mut assignments = Vec::new();
        for (id, rate, minutes, kind) in [
            (5, 60.0, 180, ResourceType::Work),
            (6, 80.0, 120, ResourceType::Work),
            (7, 999.0, 120, ResourceType::Material),
        ] {
            let resource = Resource {
                id: Uuid::from_u128(id),
                project_id: project.id,
                user_id: None,
                name: format!("Resource {id}"),
                resource_type: kind,
                email: None,
                max_units: 100.0,
                standard_rate: Some(rate),
                overtime_rate: None,
                rate_currency: Some("BRL".into()),
                cost_per_use: Some(999.0),
                calendar_id: None,
                created_at: now,
            };
            assignments.push(ResourceAssignment {
                id: Uuid::from_u128(id + 10),
                task_id: task.id,
                resource_id: resource.id,
                units: 1.0,
                work_hours: 99.0, // Explicit outstanding effort takes precedence.
                start_date: date,
                end_date: date,
                cost: 999.0,
                labor: Some(AssignmentLabor {
                    remaining_standard_minutes: Some(minutes),
                    remaining_overtime_minutes: Some(0),
                    approved_actuals: Vec::new(),
                }),
            });
            resources.insert(resource.id, resource);
        }
        if let Some(labor) = assignments[0].labor.as_mut() {
            labor.approved_actuals.push(actual(date, 100, 240, 20_000));
        }
        Self { project, task, resources, assignments }
    }

    fn forecast(&self) -> LaborForecast {
        let tasks = HashMap::from([(self.task.id, &self.task)]);
        let assignments: Vec<_> = self.assignments.iter().collect();
        calculate_forecast(&self.project, &tasks, &self.resources, &assignments)
    }
}

fn actual(date: NaiveDate, id: u128, minutes: u32, amount_minor: u64) -> ApprovedLaborActual {
    ApprovedLaborActual {
        id: Uuid::from_u128(id),
        date,
        minutes,
        rate_kind: LaborRateKind::Standard,
        rate_minor: None,
        amount_minor,
        currency: "BRL".into(),
        source: format!("Approved timesheet {id}"),
    }
}

#[test]
fn reconciles_the_budget_and_moves_approved_work_out_of_remaining_effort() {
    let mut fixture = Fixture::new();
    let forecast = fixture.forecast();
    assert_eq!(forecast.actual_minor, "20000");
    assert_eq!(forecast.remaining_minor, "34000");
    assert_eq!(forecast.forecast_minor.as_deref(), Some("54000"));
    assert_eq!(forecast.variance_minor.as_deref(), Some("4000"));
    assert_eq!(forecast.lines.len(), 3);
    assert_eq!(forecast.lines.iter().filter_map(|line| line.amount_minor.as_deref())
        .map(|amount| amount.parse::<u64>().unwrap_or_default()).sum::<u64>(), 54_000);

    let date = fixture.task.start_date;
    if let Some(labor) = fixture.assignments[0].labor.as_mut() {
        labor.remaining_standard_minutes = Some(0);
        labor.approved_actuals.push(actual(date, 101, 180, 18_000));
    }
    let forecast = fixture.forecast();
    assert_eq!(forecast.actual_minor, "38000");
    assert_eq!(forecast.remaining_minor, "16000");
    assert_eq!(forecast.forecast_minor.as_deref(), Some("54000"));
}

#[test]
fn distinguishes_a_rate_clear_a_zero_rate_a_currency_mismatch_and_an_unset_budget() {
    let mut fixture = Fixture::new();
    let resource_id = fixture.assignments[1].resource_id;
    fixture.resources.entry(resource_id).and_modify(|resource| resource.standard_rate = None);
    let forecast = fixture.forecast();
    assert!(forecast.partial);
    assert_eq!(forecast.known_minor, "38000");
    assert_eq!(forecast.variance_minor, None);
    assert_eq!(forecast.lines.iter().filter(|line| line.issue == Some(LaborInputIssue::MissingRate)).count(), 1);

    fixture.resources.entry(resource_id).and_modify(|resource| resource.standard_rate = Some(0.0));
    fixture.project.settings.labor_budget_minor = None;
    let forecast = fixture.forecast();
    assert!(!forecast.partial);
    assert_eq!(forecast.forecast_minor.as_deref(), Some("38000"));
    assert_eq!(forecast.budget_minor, None);
    assert_eq!(forecast.variance_minor, None);

    fixture.resources.entry(resource_id).and_modify(|resource| resource.rate_currency = Some("USD".into()));
    let forecast = fixture.forecast();
    assert!(forecast.partial);
    assert_eq!(forecast.lines.iter().filter(|line| line.issue == Some(LaborInputIssue::IncompatibleCurrency)).count(), 1);
}

#[test]
fn legacy_in_progress_work_and_duplicate_approvals_are_incomplete() {
    let mut fixture = Fixture::new();
    fixture.assignments[1].labor = None;
    let forecast = fixture.forecast();
    assert!(forecast.partial);
    assert!(forecast.lines.iter().any(|line| line.issue == Some(LaborInputIssue::MissingActuals)));
    assert!(forecast.lines.iter().any(|line| line.issue == Some(LaborInputIssue::MissingEffort)));

    fixture.assignments[1].labor = Some(AssignmentLabor {
        approved_actuals: vec![actual(fixture.task.start_date, 100, 240, 20_000)],
        remaining_standard_minutes: Some(0),
        remaining_overtime_minutes: Some(60),
    });
    fixture.resources.entry(fixture.assignments[1].resource_id)
        .and_modify(|resource| resource.overtime_rate = Some(90.0));
    let forecast = fixture.forecast();
    assert_eq!(forecast.actual_minor, "0");
    assert_eq!(forecast.remaining_minor, "27000");
    assert_eq!(forecast.lines.iter().filter(|line| line.issue == Some(LaborInputIssue::DuplicateActual)).count(), 2);
}

#[test]
fn rounds_once_after_multiplying_fractional_rates_by_minutes() {
    assert_eq!(estimate_minor("0.333", 180, 2), Some(100));
    assert_eq!(estimate_minor("1", 30, 0), Some(1));
    assert_eq!(estimate_minor("5.125", 60, 3), Some(5_125));
}
