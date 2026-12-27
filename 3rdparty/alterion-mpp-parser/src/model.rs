//! What a `.mpp` yields once it has been read.
//!
//! This is deliberately its own model rather than any particular scheduler's:
//! it says what the file contained, and leaves interpretation to the caller.

/// Which end of each task a dependency ties together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    FinishToStart,
    StartToStart,
    FinishToFinish,
    StartToFinish,
}

impl LinkKind {
    /// Project stores the kind as a small number.
    pub fn from_code(code: u16) -> LinkKind {
        match code {
            0 => LinkKind::FinishToFinish,
            2 => LinkKind::StartToFinish,
            3 => LinkKind::StartToStart,
            _ => LinkKind::FinishToStart,
        }
    }

    /// The number Project stores for this kind, the inverse of `from_code`.
    pub fn code(self) -> u16 {
        match self {
            LinkKind::FinishToFinish => 0,
            LinkKind::FinishToStart => 1,
            LinkKind::StartToFinish => 2,
            LinkKind::StartToStart => 3,
        }
    }
}

/// How a task is pinned to the calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constraint {
    AsSoonAsPossible,
    AsLateAsPossible,
    MustStartOn,
    MustFinishOn,
    StartNoEarlierThan,
    StartNoLaterThan,
    FinishNoEarlierThan,
    FinishNoLaterThan,
}

impl Constraint {
    pub fn from_code(code: u16) -> Constraint {
        match code {
            1 => Constraint::AsLateAsPossible,
            2 => Constraint::MustStartOn,
            3 => Constraint::MustFinishOn,
            4 => Constraint::StartNoEarlierThan,
            5 => Constraint::StartNoLaterThan,
            6 => Constraint::FinishNoEarlierThan,
            7 => Constraint::FinishNoLaterThan,
            _ => Constraint::AsSoonAsPossible,
        }
    }

    /// The number Project stores for this constraint, the inverse of `from_code`.
    pub fn code(self) -> u16 {
        match self {
            Constraint::AsSoonAsPossible => 0,
            Constraint::AsLateAsPossible => 1,
            Constraint::MustStartOn => 2,
            Constraint::MustFinishOn => 3,
            Constraint::StartNoEarlierThan => 4,
            Constraint::StartNoLaterThan => 5,
            Constraint::FinishNoEarlierThan => 6,
            Constraint::FinishNoLaterThan => 7,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Task {
    /// The identifier the file uses to refer to this task.
    pub uid: u32,
    /// Its position in the plan as the author saw it.
    pub id: Option<u32>,
    pub name: Option<String>,
    pub notes: Option<String>,
    /// One-based, as Project counts it.
    pub outline_level: Option<u32>,
    pub is_summary: bool,
    pub is_milestone: bool,
    pub start: Option<chrono::NaiveDateTime>,
    pub finish: Option<chrono::NaiveDateTime>,
    /// Working minutes.
    pub duration_minutes: Option<i64>,
    pub percent_complete: Option<u8>,
    pub constraint: Option<Constraint>,
    pub constraint_date: Option<chrono::NaiveDateTime>,
    pub deadline: Option<chrono::NaiveDateTime>,
    pub predecessors: Vec<Predecessor>,
    /// Scheduled by hand rather than from links and constraints.
    pub is_manual: bool,
    /// Left out of the schedule without being deleted. The file stores the
    /// opposite, an "active" bit, so a task is active unless this says not.
    pub is_inactive: bool,
    /// Project's Marked flag.
    pub is_marked: bool,
    /// Shown as a bar on its summary row too.
    pub is_rollup: bool,
    /// Drawn with no bar on the chart.
    pub hide_bar: bool,
    /// Working minutes of effort, across every assignment.
    pub work_minutes: Option<i64>,
    pub actual_work_minutes: Option<i64>,
    /// Money, in the plan's currency.
    pub cost: Option<f64>,
    pub actual_cost: Option<f64>,
    pub fixed_cost: Option<f64>,
    pub fixed_cost_accrual: Option<Accrual>,
    pub actual_start: Option<chrono::NaiveDateTime>,
    pub actual_finish: Option<chrono::NaiveDateTime>,
    /// When the task was first added to the plan.
    pub created: Option<chrono::NaiveDateTime>,
    pub contact: Option<String>,
    /// Read only: the layout is known well enough to take the text back out,
    /// not well enough to write one Project is sure to accept.
    pub hyperlink: Option<Hyperlink>,
    /// Baseline, then Baseline 1 to 10, in that order.
    pub baselines: [Option<Baseline>; BASELINE_COUNT],
    /// Text1 to Text30, Number1 to Number20 and the other spare fields that
    /// hold a value. A slot that is blank is simply absent.
    pub custom: Vec<(CustomField, CustomValue)>,
}

/// How many baselines a task keeps: Baseline, then Baseline 1 to 10.
pub const BASELINE_COUNT: usize = 11;

/// One saved copy of a task's schedule.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Baseline {
    pub start: Option<chrono::NaiveDateTime>,
    pub finish: Option<chrono::NaiveDateTime>,
    /// Working minutes.
    pub duration_minutes: Option<i64>,
    /// Working minutes of effort.
    pub work_minutes: Option<i64>,
    pub cost: Option<f64>,
}

/// When a cost counts as spent. Project's codes are 1, 2 and 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accrual {
    Start,
    End,
    Prorated,
}

impl Accrual {
    pub fn from_code(code: u16) -> Option<Accrual> {
        match code {
            1 => Some(Accrual::Start),
            2 => Some(Accrual::End),
            3 => Some(Accrual::Prorated),
            _ => None,
        }
    }

    pub fn code(self) -> u16 {
        match self {
            Accrual::Start => 1,
            Accrual::End => 2,
            Accrual::Prorated => 3,
        }
    }
}

/// A link to a web page or a file, as Project's Hyperlink fields hold it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hyperlink {
    pub text: String,
    pub address: String,
    pub sub_address: String,
}

/// The sorts of spare field Project gives every task and resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CustomKind {
    Text,
    Number,
    Flag,
    Date,
    Duration,
    Cost,
    Start,
    Finish,
}

impl CustomKind {
    pub const ALL: [CustomKind; 8] = [
        CustomKind::Text,
        CustomKind::Number,
        CustomKind::Flag,
        CustomKind::Date,
        CustomKind::Duration,
        CustomKind::Cost,
        CustomKind::Start,
        CustomKind::Finish,
    ];

    /// How many slots of this sort there are.
    pub fn count(self) -> u8 {
        match self {
            CustomKind::Text => 30,
            CustomKind::Number | CustomKind::Flag => 20,
            _ => 10,
        }
    }
}

/// One spare field: `Text3`, `Flag12`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CustomField {
    pub kind: CustomKind,
    /// One based, matching the field's name.
    pub number: u8,
}

/// What a spare field holds, in the field's own type.
#[derive(Debug, Clone, PartialEq)]
pub enum CustomValue {
    Text(String),
    Number(f64),
    Flag(bool),
    /// A Date, Start or Finish field.
    Date(chrono::NaiveDateTime),
    /// Working minutes.
    Duration(i64),
    /// Money, in the plan's currency.
    Cost(f64),
}

#[derive(Debug, Clone, Copy)]
pub struct Predecessor {
    pub uid: u32,
    pub kind: LinkKind,
    /// Working minutes; negative overlaps.
    pub lag_minutes: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Resource {
    pub uid: u32,
    pub name: Option<String>,
    pub initials: Option<String>,
    pub group: Option<String>,
    /// Money per hour.
    pub standard_rate: Option<f64>,
    /// 1.0 is one full-time unit.
    pub max_units: Option<f64>,
    /// The resource's own calendar, by its `Calendar::uid`.
    pub calendar_uid: Option<u32>,
    /// Money per hour of overtime.
    pub overtime_rate: Option<f64>,
    /// Money charged once for each assignment.
    pub cost_per_use: Option<f64>,
    pub accrue_at: Option<Accrual>,
    pub cost: Option<f64>,
    pub actual_cost: Option<f64>,
    /// The unit a material resource is counted in, such as tonnes.
    pub material_label: Option<String>,
    /// A role standing in for whoever is eventually assigned.
    pub is_generic: bool,
    /// Read only, for the same reason as a task's.
    pub hyperlink: Option<Hyperlink>,
    /// The spare fields that hold a value. Flags are not carried for
    /// resources.
    pub custom: Vec<(CustomField, CustomValue)>,
}

#[derive(Debug, Clone, Default)]
pub struct Booking {
    pub task_uid: u32,
    pub resource_uid: u32,
    /// 1.0 is one full-time unit.
    pub units: Option<f64>,
    /// Working minutes of effort. When absent the writer works it out from
    /// the task's duration and the units.
    pub work_minutes: Option<i64>,
    pub actual_work_minutes: Option<i64>,
    pub cost: Option<f64>,
    pub actual_cost: Option<f64>,
    /// Which of the resource's rate tables, A to E as 0 to 4.
    pub rate_table: Option<u16>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Properties {
    pub title: Option<String>,
    pub author: Option<String>,
    pub company: Option<String>,
    pub start: Option<chrono::NaiveDateTime>,
    pub finish: Option<chrono::NaiveDateTime>,
    /// Working minutes in one day, as the plan defines it.
    pub minutes_per_day: Option<i64>,
    pub minutes_per_week: Option<i64>,
    /// The name of the base calendar the plan is scheduled on.
    pub calendar_name: Option<String>,
}

/// One working period within a day, in minutes after midnight. An end of
/// 1440 is midnight at the end of the day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shift {
    pub start_minutes: u32,
    pub end_minutes: u32,
}

/// What a calendar says about one day of the week.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum CalendarDay {
    /// Take the day from the base calendar, or from Project's own default
    /// week when this is itself a base calendar.
    #[default]
    Default,
    NonWorking,
    Working(Vec<Shift>),
}

/// A run of dates whose working time differs from the week.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarException {
    pub name: Option<String>,
    pub from: chrono::NaiveDate,
    pub to: chrono::NaiveDate,
    /// Empty means the dates are not worked at all.
    pub shifts: Vec<Shift>,
}

/// A different working week for a run of dates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkWeek {
    pub name: Option<String>,
    pub from: chrono::NaiveDate,
    pub to: chrono::NaiveDate,
    /// Sunday first, the way Project counts.
    pub days: [CalendarDay; 7],
}

/// A base calendar, or a resource's own calendar derived from one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Calendar {
    pub uid: u32,
    pub name: Option<String>,
    /// The calendar this one is derived from. `None` for a base calendar.
    pub base_uid: Option<u32>,
    /// The resource this calendar belongs to, for a resource calendar.
    pub resource_uid: Option<u32>,
    /// Sunday first, the way Project counts.
    pub days: [CalendarDay; 7],
    pub exceptions: Vec<CalendarException>,
    pub work_weeks: Vec<WorkWeek>,
}

/// Everything read out of one file.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub properties: Properties,
    pub tasks: Vec<Task>,
    pub resources: Vec<Resource>,
    pub bookings: Vec<Booking>,
    pub calendars: Vec<Calendar>,
    /// Which generation of the format the file used.
    pub written_by: String,
    /// Fields the reader could not make sense of, for reporting.
    pub warnings: Vec<String>,
}

impl Plan {
    /// Tasks in the order the author saw them, without Project's own summary
    /// row for the whole plan.
    pub fn ordered_tasks(&self) -> Vec<&Task> {
        let mut rows: Vec<&Task> = self.tasks.iter().filter(|t| t.uid != 0).collect();
        rows.sort_by_key(|t| t.id.unwrap_or(u32::MAX));
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_kinds_cover_every_code_project_writes() {
        assert_eq!(LinkKind::from_code(0), LinkKind::FinishToFinish);
        assert_eq!(LinkKind::from_code(1), LinkKind::FinishToStart);
        assert_eq!(LinkKind::from_code(2), LinkKind::StartToFinish);
        assert_eq!(LinkKind::from_code(3), LinkKind::StartToStart);
        // Anything unexpected falls back to the overwhelmingly common one.
        assert_eq!(LinkKind::from_code(99), LinkKind::FinishToStart);
    }

    #[test]
    fn constraints_cover_every_code_project_writes() {
        let expected = [
            Constraint::AsSoonAsPossible,
            Constraint::AsLateAsPossible,
            Constraint::MustStartOn,
            Constraint::MustFinishOn,
            Constraint::StartNoEarlierThan,
            Constraint::StartNoLaterThan,
            Constraint::FinishNoEarlierThan,
            Constraint::FinishNoLaterThan,
        ];
        for (code, want) in expected.iter().enumerate() {
            assert_eq!(Constraint::from_code(code as u16), *want);
        }
    }

    #[test]
    fn the_project_summary_row_is_left_out_and_the_rest_are_ordered() {
        let plan = Plan {
            tasks: vec![
                Task { uid: 0, id: Some(0), ..Default::default() },
                Task { uid: 7, id: Some(2), ..Default::default() },
                Task { uid: 3, id: Some(1), ..Default::default() },
            ],
            ..Default::default()
        };
        let rows = plan.ordered_tasks();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].uid, 3);
        assert_eq!(rows[1].uid, 7);
    }
}
