#[derive(Clone, Debug)]
pub struct Dependency {
    pub predecessor_id: String,
    pub dependency_type: String,
    pub lag_days: i64,
}

#[derive(Clone, Debug)]
pub struct Task {
    pub id: String,
    pub name: String,
    pub start_date: String,
    pub end_date: Option<String>,
    pub duration_days: f64,
    pub is_milestone: bool,
    pub dependencies: Vec<Dependency>,
}

#[derive(Clone, Debug)]
pub struct Resource {
    pub id: String,
    pub name: String,
    pub max_units: f64,
    pub hours_per_day: Option<f64>,
    pub unavailable: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Assignment {
    pub id: String,
    pub task_id: String,
    pub resource_id: String,
    pub units: f64,
    pub work_hours: f64,
    pub start_date: String,
    pub end_date: String,
}

#[derive(Clone, Debug, Default)]
pub struct Options {
    pub revision: Option<String>,
    pub working_days: Option<Vec<String>>,
    pub hours_per_day: Option<f64>,
    pub project_start: Option<String>,
    pub holidays: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Allocation {
    pub id: String,
    pub task_id: String,
    pub resource_id: String,
    pub start: i64,
    pub end: i64,
    pub days: Vec<i64>,
    pub per_day: f64,
    pub unknown: bool,
}

#[derive(Clone, Debug)]
pub struct TaskRow {
    pub id: String,
    pub name: String,
    pub hours: f64,
    pub unknown: bool,
    pub assignments: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct LoadRow {
    pub resource_id: String,
    pub resource_name: String,
    pub day: i64,
    pub date: String,
    pub capacity: f64,
    pub allocated: f64,
    pub overload: f64,
    pub remaining: f64,
    pub reason: String,
    pub unknown: bool,
    pub tasks: Vec<TaskRow>,
}

#[derive(Clone, Debug)]
pub struct Sums {
    pub capacity: f64,
    pub allocated: f64,
    pub overload: f64,
}

#[derive(Clone, Debug)]
pub struct Model {
    pub revision: Option<String>,
    pub hours_per_day: f64,
    pub rows: Vec<LoadRow>,
    pub allocations: Vec<Allocation>,
    pub sums: Sums,
    pub overload_days: usize,
    pub unknown_tasks: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Contributor {
    pub task_id: String,
    pub task_name: String,
    pub resource_id: String,
    pub resource_name: String,
    pub day: i64,
    pub date: String,
    pub hours: f64,
    pub overload: f64,
    pub unknown: bool,
}

#[derive(Clone, Debug, Default)]
pub struct MoveRequest {
    pub task_id: Option<String>,
    pub assignment_id: Option<String>,
    pub to_date: Option<String>,
    pub shift_days: Option<i64>,
    pub milestone_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct TaskDescription {
    pub early_start: String,
    pub early_finish: String,
    pub total_float: i64,
    pub free_float: i64,
    pub is_critical: bool,
}

#[derive(Clone, Debug)]
pub struct TaskDiff {
    pub id: String,
    pub name: String,
    pub before: TaskDescription,
    pub after: TaskDescription,
}

#[derive(Clone, Debug)]
pub struct MilestonePoint {
    pub id: Option<String>,
    pub name: Option<String>,
    pub date: String,
}

#[derive(Clone, Debug)]
pub struct MilestoneDiff {
    pub before: MilestonePoint,
    pub after: MilestonePoint,
    pub delayed: bool,
    pub advanced: bool,
}

#[derive(Clone, Debug)]
pub struct Violation {
    pub task_id: String,
    pub task_name: String,
    pub predecessor_id: String,
    pub predecessor_name: String,
    pub requested: String,
    pub required: String,
    pub kind: String,
    pub lag: i64,
}

#[derive(Clone, Debug)]
pub struct MoveInfo {
    pub task_id: String,
    pub task_name: String,
    pub from_date: String,
    pub to_date: String,
    pub requested_date: String,
    pub snapped: bool,
    pub working_days: i64,
}

#[derive(Clone, Debug)]
pub struct LoadSummary {
    pub total: f64,
}

#[derive(Clone, Debug)]
pub struct Preview {
    pub revision: Option<String>,
    pub status: String,
    pub feasible: bool,
    pub move: MoveInfo,
    pub milestone: MilestoneDiff,
    pub impacted_tasks: Vec<TaskDiff>,
    pub violated_dependencies: Vec<Violation>,
    pub critical_changed: bool,
    pub load: PreviewLoad,
}

#[derive(Clone, Debug)]
pub struct PreviewLoad {
    pub before: LoadSummary,
    pub after: LoadSummary,
}
