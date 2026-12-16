use crate::hr_timeline_model::{build_timeline, normalize_employees, normalize_milestones, Entry, Employee};
use serde_json::Value;

#[derive(Clone, Debug, Default)]
pub struct Filters {
    pub employee_id: String,
    pub department: String,
    pub owner: String,
}

#[derive(Clone, Debug, Default)]
pub struct TimelineView {
    pub entries: Vec<Entry>,
    pub employees: Vec<Employee>,
    pub today: String,
    pub filters: Filters,
    pub view_mode: String,
    pub loaded: bool,
    pub derived: bool,
    pub status: String,
    pub focus_id: Option<String>,
    pub requests: Vec<(String, String)>,
}

impl TimelineView {
    pub fn from_entries(entries: Vec<Entry>, employees: Vec<Employee>, today: &str) -> Self {
        Self {
            entries,
            employees,
            today: today.to_string(),
            filters: Filters::default(),
            view_mode: "employee".to_string(),
            loaded: true,
            derived: false,
            status: "fresh".to_string(),
            focus_id: None,
            requests: vec![
                ("GET".to_string(), "/api/hr/employees".to_string()),
                ("GET".to_string(), "/api/hr/timeline".to_string()),
            ],
        }
    }

    pub fn from_source(
        employees: &[Value],
        milestones: Option<&[Value]>,
        today: &str,
        holidays: &[i64],
    ) -> Self {
        let employees = normalize_employees(employees);
        let milestone_rows = milestones.unwrap_or(&[]);
        let covered: Vec<String> = normalize_milestones(milestone_rows)
            .iter()
            .map(|ms| ms.employee_id.clone())
            .collect();
        let derived = milestone_rows.is_empty()
            || employees.iter().any(|emp| !covered.contains(&emp.id));
        let employee_json: Vec<Value> = employees
            .iter()
            .map(|emp| {
                serde_json::json!({
                    "id": emp.id, "name": emp.name,
                    "department": emp.department, "hired_at": emp.start_date
                })
            })
            .collect();
        let entries = build_timeline(&employee_json, milestone_rows, today, holidays);
        let mut view = Self::from_entries(entries, employees, today);
        view.derived = derived;
        view
    }

    pub fn denied() -> Self {
        Self {
            loaded: true,
            status: "denied".to_string(),
            requests: vec![
                ("GET".to_string(), "/api/hr/employees".to_string()),
                ("GET".to_string(), "/api/hr/timeline".to_string()),
            ],
            ..TimelineView::default()
        }
    }

    pub fn filtered(&self) -> Vec<Entry> {
        self.entries
            .iter()
            .filter(|entry| {
                if !self.filters.employee_id.is_empty()
                    && entry.employee_id != self.filters.employee_id
                {
                    return false;
                }
                if !self.filters.department.is_empty() && entry.department != self.filters.department
                {
                    return false;
                }
                if !self.filters.owner.is_empty() && entry.owner_name != self.filters.owner {
                    return false;
                }
                true
            })
            .cloned()
            .collect()
    }

    pub fn status_text(&self) -> String {
        let entries = self.filtered();
        let mut message = if self.status == "error" || self.status == "denied" {
            "The timeline source is unavailable; nothing is shown as completed.".to_string()
        } else if self.employees.is_empty() || entries.is_empty() {
            "No commitments match these filters.".to_string()
        } else {
            format!("{} commitments shown.", entries.len())
        };
        if self.derived && self.status == "fresh" {
            message.push_str(
                " Milestones are proposed from each start date; linked records are not available.",
            );
        }
        message
    }

    pub fn next_text(&self) -> String {
        match next_checkin(&self.filtered(), &self.today) {
            Some(next) => format!(
                "Next check-in: {} — {} ({})",
                next.label, next.due_iso, next.owner_name
            ),
            None => "No check-in agreed.".to_string(),
        }
    }

    pub fn completed_count(&self) -> usize {
        self.filtered()
            .iter()
            .filter(|entry| entry.status == "completed")
            .count()
    }

    pub fn group_counts(&self) -> [usize; 4] {
        let entries = self.filtered();
        let count = |statuses: &[&str]| {
            entries
                .iter()
                .filter(|entry| statuses.contains(&entry.status.as_str()))
                .count()
        };
        [
            count(&["overdue"]),
            count(&["due_soon"]),
            count(&["unassigned"]),
            count(&["upcoming", "waiting", "source_unavailable"]),
        ]
    }

    pub fn open_evidence(&mut self, tab: &str, milestone: &str) -> bool {
        let valid = !tab.is_empty()
            && tab
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !valid {
            return false;
        }
        self.focus_id = if milestone.is_empty() {
            None
        } else {
            Some(milestone.to_string())
        };
        true
    }

    pub fn item_text(&self, id: &str) -> Option<String> {
        let entry = self.entries.iter().find(|row| row.id == id)?;
        let mut text = format!("{} {}", entry.label, entry.status);
        if entry.completed && !entry.completed_owner_name.is_empty() {
            text.push_str(&format!(" Completed by {}", entry.completed_owner_name));
        }
        if entry.source_unavailable {
            text.push_str(" Linked source unavailable — completion not confirmed");
        }
        if !entry.owner_name.is_empty() {
            text.push_str(&format!(" Owner: {}", entry.owner_name));
        }
        Some(text)
    }
}
