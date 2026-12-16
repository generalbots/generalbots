//! #3726 — the project model stores dates, whole days and a project-level
//! working week. MS Project XML can express more (times of day, non-default
//! calendars, fractional lags, exceptions). This module collects every such
//! conversion in one place so import returns an explicit, counted disclosure
//! instead of silently reinterpreting the schedule.

use super::*;

use super::ms_project_calendar::CalendarSummary;

/// XML constructs this importer recognises but does not represent. Scanning
/// for the opening tag is deliberately conservative: a construct either
/// round-trips through the model or is named in a warning.
const UNSUPPORTED_ELEMENTS: [&str; 7] = [
    "Baseline",
    "TimephasedData",
    "ExtendedAttribute",
    "CostRateTable",
    "AvailabilityPeriod",
    "WorkWeek",
    "OutlineCode",
];

const DURATION_EPSILON_MINUTES: f64 = 0.001;

#[derive(Debug, Default)]
pub(super) struct FidelityReport {
    project_start_time: Option<u32>,
    tasks_with_times: u32,
    sub_day_durations: Vec<f64>,
    fractional_lags: Vec<f64>,
    unparsed_durations: u32,
    timezone_offsets: u32,
    calendar_exceptions: u32,
    other_calendars: Vec<String>,
    resource_calendars: usize,
    hours_mismatch: Option<(f32, f32)>,
    partial_week: bool,
    unsupported_tags: Vec<&'static str>,
}

impl FidelityReport {
    pub(super) fn scan_unsupported_tags(&mut self, xml: &str) {
        for name in UNSUPPORTED_ELEMENTS {
            let plain = format!("<{name}>");
            let attributed = format!("<{name} ");
            if (xml.contains(&plain) || xml.contains(&attributed))
                && !self.unsupported_tags.contains(&name)
            {
                self.unsupported_tags.push(name);
            }
        }
    }

    pub(super) fn apply_calendar(&mut self, calendar: &CalendarSummary) {
        self.calendar_exceptions = calendar.exception_count;
        self.other_calendars = calendar.other_calendars.clone();
        self.resource_calendars = calendar.resource_calendars;
        self.hours_mismatch = calendar.hours_mismatch;
        self.partial_week = calendar.partial_week;
    }

    pub(super) fn note_project_start(&mut self, minutes: u32) {
        if minutes != 0 {
            self.project_start_time = Some(minutes);
        }
    }

    pub(super) fn note_task_time(&mut self) {
        self.tasks_with_times += 1;
    }

    pub(super) fn note_duration(&mut self, minutes: f64, hours_per_day: f32) {
        if minutes <= 0.0 {
            return;
        }
        let day_minutes = f64::from(hours_per_day.max(0.1)) * 60.0;
        let remainder = minutes % day_minutes;
        if remainder > DURATION_EPSILON_MINUTES
            && (day_minutes - remainder) > DURATION_EPSILON_MINUTES
        {
            self.sub_day_durations.push(minutes / 60.0);
        }
    }

    pub(super) fn note_unparsed_duration(&mut self) {
        self.unparsed_durations += 1;
    }

    pub(super) fn note_timezone(&mut self) {
        self.timezone_offsets += 1;
    }

    pub(super) fn note_lag(&mut self, working_days: f64) {
        let whole = working_days.trunc();
        if (working_days - whole).abs() > 0.0001 {
            self.fractional_lags.push(working_days);
        }
    }

    pub(super) fn warnings(&self) -> Vec<ImportWarning> {
        let mut warnings = Vec::new();
        if let Some(minutes) = self.project_start_time {
            warnings.push(warning(
                "PROJECT_START_TIME_DROPPED",
                format!(
                    "The project starts at {}; only the date is stored and exported. Set the time in the source plan or accept the midnight date.",
                    clock(minutes)
                ),
                "Project StartDate",
                "The date is kept; the time of day is not represented.",
            ));
        }
        if self.timezone_offsets > 0 {
            warnings.push(warning(
                "TIMEZONE_OFFSET_DROPPED",
                format!(
                    "{} source timestamp(s) carry a timezone offset or Z. The calendar date is kept as written; the timezone assumption is not stored and no clock conversion is applied.",
                    self.timezone_offsets
                ),
                "Project/Task dates",
                "Confirm the project timezone after import.",
            ));
        }
        if self.tasks_with_times > 0 {
            warnings.push(warning(
                "TASK_TIME_OF_DAY_DROPPED",
                format!(
                    "{} task, assignment or project start/finish value(s) carry a time other than midnight (for example 09:30). Only the date is stored and exported; times of day are not represented.",
                    self.tasks_with_times
                ),
                "Task Start/Finish",
                "The dates are kept; scheduled times of day are not.",
            ));
        }
        if !self.sub_day_durations.is_empty() {
            warnings.push(warning(
                "SUBDAY_DURATION_KEPT",
                format!(
                    "{} task duration(s) are not whole working days (for example {} h). The exact working minutes are kept and exported; day-based columns round them up.",
                    self.sub_day_durations.len(),
                    number(self.sub_day_durations[0])
                ),
                "Task Duration",
                "Exact minutes are preserved for export; the day view shows whole days.",
            ));
        }
        if self.unparsed_durations > 0 {
            warnings.push(warning(
                "DURATION_UNIT_NOT_PARSED",
                format!(
                    "{} duration value(s) used a form this importer does not understand; those tasks fall back to one working day.",
                    self.unparsed_durations
                ),
                "Task Duration",
                "Check the affected task durations after import.",
            ));
        }
        if !self.fractional_lags.is_empty() {
            warnings.push(warning(
                "SUBDAY_LAG_KEPT",
                format!(
                    "{} dependency lag(s) are fractional working days (for example {} day). The exact lag is kept and exported; day-based lag fields show the whole-day value.",
                    self.fractional_lags.len(),
                    number(self.fractional_lags[0])
                ),
                "PredecessorLink LinkLag",
                "Exact lag is preserved; the day display truncates it.",
            ));
        }
        if self.calendar_exceptions > 0 {
            warnings.push(warning(
                "CALENDAR_EXCEPTIONS_IGNORED",
                format!(
                    "{} calendar exception(s) (holidays or part-day working times) are not stored. Working days are scheduled continuously; the exception dates are dropped.",
                    self.calendar_exceptions
                ),
                "Calendars/Exceptions",
                "Re-create holidays in the project calendar if they must affect dates.",
            ));
        }
        if !self.other_calendars.is_empty() {
            let shown = self
                .other_calendars
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            warnings.push(warning(
                "CALENDAR_OTHER_IGNORED",
                format!(
                    "{} additional calendar(s) are not stored ({}). Only the project calendar's working week and hours per day are kept.",
                    self.other_calendars.len(),
                    shown
                ),
                "Calendars",
                "Only one project calendar is represented after import.",
            ));
        }
        if self.resource_calendars > 0 {
            warnings.push(warning(
                "RESOURCE_CALENDAR_IGNORED",
                format!(
                    "{} resource(s) reference a calendar other than the project calendar. Resource calendars are not stored; the project working week applies.",
                    self.resource_calendars
                ),
                "Resource CalendarUID",
                "Resource-specific availability must be re-created manually.",
            ));
        }
        if let Some((declared, calendar)) = self.hours_mismatch {
            warnings.push(warning(
                "CALENDAR_HOURS_MISMATCH",
                format!(
                    "The project declares {} h per day but the calendar's working times total {} h. The declared hours are kept; the calendar times are not applied.",
                    number(f64::from(declared)),
                    number(f64::from(calendar))
                ),
                "Project MinutesPerDay / Calendars",
                "Confirm the working hours per day after import.",
            ));
        }
        if self.partial_week {
            warnings.push(warning(
                "CALENDAR_PARTIAL_WEEK",
                "At least one working weekday is shorter than the project's hours per day. The weekday is kept as a full working day; part-day working weeks are not represented."
                    .to_string(),
                "Calendars/WeekDays",
                "Confirm working hours for the affected weekdays.",
            ));
        }
        if !self.unsupported_tags.is_empty() {
            let tags = self.unsupported_tags.join(", ");
            warnings.push(warning(
                "UNSUPPORTED_XML_IGNORED",
                format!(
                    "These XML constructs are not represented and were ignored: {tags}. Everything else in the file was imported; review the plan before relying on it."
                ),
                "Project XML",
                "Keep the source file if these constructs matter.",
            ));
        }
        warnings
    }
}

fn warning(
    code: &str,
    message: String,
    source: &str,
    action: &str,
) -> ImportWarning {
    ImportWarning {
        code: code.to_string(),
        message,
        source_element: Some(source.to_string()),
        suggested_action: Some(action.to_string()),
    }
}

fn clock(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

fn number(value: f64) -> String {
    if (value.fract()).abs() < 0.0001 {
        format!("{}", value.trunc() as i64)
    } else {
        format!("{value:.2}")
    }
}
