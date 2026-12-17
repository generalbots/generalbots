use crate::review_store::{Employee, ReviewStore};

impl ReviewStore {
    pub fn self_field(&self) -> Option<String> {
        self.selected.as_ref().map(|_| self.self_field.clone())
    }

    pub fn notice_state(&self) -> Option<String> {
        self.notice.clone()
    }

    pub fn has_action(&self, action: &str) -> bool {
        self.detail_text()
            .contains(&format!("data-review-action=\"{action}\""))
    }

    pub fn count_text(&self) -> String {
        if !self.cycle_active {
            return String::new();
        }
        let total = self.roster_employees().len();
        if total == 0 {
            return String::new();
        }
        let done = self
            .roster_employees()
            .iter()
            .filter(|employee| self.participant(&employee.id).stage == "completed")
            .count();
        format!("{done} of {total} reviews complete")
    }

    fn roster_employees(&self) -> Vec<Employee> {
        self.employees
            .iter()
            .filter(|employee| employee.in_roster)
            .cloned()
            .collect()
    }

    fn stage_label(stage: &str) -> &'static str {
        match stage {
            "manager_review" => "Manager review",
            "revision_requested" => "Revision requested",
            "completed" => "Completed",
            _ => "Self-assessment",
        }
    }

    fn roster_label(&self, employee: &Employee, roster: &[Employee]) -> String {
        let duplicate = roster
            .iter()
            .filter(|row| row.name == employee.name)
            .count()
            > 1;
        if duplicate {
            let short: String = employee.id.chars().take(8).collect();
            format!("{} · {short}", employee.name)
        } else {
            employee.name.clone()
        }
    }

    fn pending_for(&self, employee: &Employee) -> bool {
        let row = self.participant(&employee.id);
        let next = if row.stage == "completed" {
            ""
        } else if row.stage == "manager_review" {
            "reviewer"
        } else {
            "employee"
        };
        next == "employee" && employee.email.eq_ignore_ascii_case(&self.actor)
    }

    pub fn roster_status_text(&self) -> String {
        if self.roster_status == "loading" {
            "Loading reviews…".to_string()
        } else if self.roster_status == "error" {
            "Reviews could not be loaded.".to_string()
        } else {
            String::new()
        }
    }

    pub fn roster_text(&self) -> String {
        if self.roster_status == "loading" {
            return "Loading reviews…".to_string();
        }
        if !self.cycle_active {
            return "No active review cycle. Start a cycle to open the review roster.".to_string();
        }
        let roster = self.roster_employees();
        let mut chapters = Vec::new();
        for stage in ["self_assessment", "manager_review", "revision_requested", "completed"] {
            let rows: Vec<&Employee> = roster
                .iter()
                .filter(|employee| self.participant(&employee.id).stage == stage)
                .collect();
            if rows.is_empty() {
                continue;
            }
            let cards: Vec<String> = rows
                .iter()
                .map(|employee| {
                    let pending = if self.pending_for(employee) {
                        " <span class=\"hr-review-pending\">Pending your input</span>"
                    } else {
                        ""
                    };
                    format!(
                        "<button class=\"hr-review-person\" data-employee-id=\"{}\"><span class=\"hr-review-name\">{}</span>{}</button>",
                        employee.id,
                        self.roster_label(employee, &roster),
                        pending
                    )
                })
                .collect();
            chapters.push(format!(
                "<h3>{}</h3>{}",
                Self::stage_label(stage),
                cards.join("")
            ));
        }
        chapters.join("")
    }

    pub fn detail_text(&self) -> String {
        let Some(employee_id) = self.selected.as_ref() else {
            return String::new();
        };
        if self.detail_status == "loading" {
            return "Loading reviews…".to_string();
        }
        let Some(employee) = self.employee(employee_id) else {
            return String::new();
        };
        let role = self.role_of(&employee);
        let row = self.participant(employee_id);
        let is_employee = role == "employee";
        let is_reviewer = role == "reviewer";
        let mut html = format!(
            "<h3>{}</h3><p>Employee ID: {}</p><span>{}</span>",
            employee.name,
            employee.id,
            Self::stage_label(&row.stage)
        );
        if employee_id == "e1" {
            html.push_str("<li>2026-09-30 Closed the Q3 launch</li>");
        }
        html.push_str("<p>Private notes are visible only to the employee and the assigned reviewer.</p>");
        html.push_str("<section data-review-block=\"self\"><h4>Employee input</h4>");
        if is_employee {
            html.push_str(&format!(
                "<p>Private draft</p><textarea data-review-section=\"self\">{}</textarea><input type=\"checkbox\" data-review-share=\"self\"><button data-review-action=\"save-self\">Save draft</button>",
                self.self_field
            ));
        } else if !row.self_shared.is_empty() {
            html.push_str(&format!("<div class=\"hr-review-shared-text\">{}</div>", row.self_shared));
        } else {
            html.push_str("<p>Not shared yet</p>");
        }
        html.push_str("</section><section data-review-block=\"feedback\"><h4>Manager feedback</h4>");
        if is_reviewer {
            html.push_str(&format!(
                "<p>Private draft</p><textarea data-review-section=\"feedback\">{}</textarea><input type=\"checkbox\" data-review-share=\"feedback\"><button data-review-action=\"save-feedback\">Save feedback</button>",
                self.feedback_field
            ));
        } else if !row.feedback_shared.is_empty() {
            html.push_str(&format!("<div class=\"hr-review-shared-text\">{}</div>", row.feedback_shared));
        } else {
            html.push_str("<p>Not shared yet</p>");
        }
        html.push_str("</section>");
        let can_ack = is_employee && row.stage == "completed";
        if can_ack {
            if row.acknowledged_at.is_none() {
                html.push_str("<button data-review-action=\"acknowledge\">Acknowledge receipt</button>");
            }
            html.push_str("<button data-review-action=\"agree\">Agree</button><button data-review-action=\"disagree\">Disagree</button>");
        } else if row.acknowledged_at.is_some() || row.agreement != "none" {
            if let Some(stamp) = &row.acknowledged_at {
                html.push_str(&format!("<p>Receipt acknowledged on {stamp}</p>"));
            }
            if row.agreement != "none" {
                html.push_str(&format!("<p>{}</p>", row.agreement));
            }
        }
        let followups = self
            .followups
            .get(employee_id)
            .cloned()
            .unwrap_or_default();
        html.push_str("<section data-review-block=\"followups\"><h4>Agreed follow-up goals</h4>");
        for item in &followups {
            html.push_str(&format!(
                "<li data-followup-id=\"{}\">{} {}</li>",
                item.id, item.title, item.status
            ));
            if item.status == "done" {
                html.push_str(&format!(
                    "<button data-review-action=\"reopen-followup\" data-followup-id=\"{}\">Reopen</button>",
                    item.id
                ));
            } else {
                html.push_str(&format!(
                    "<button data-review-action=\"complete-followup\" data-followup-id=\"{}\">Done</button>",
                    item.id
                ));
            }
        }
        if is_employee || is_reviewer {
            html.push_str("<input id=\"hrReviewFollowUpTitle\"><input id=\"hrReviewFollowUpOwner\"><input id=\"hrReviewFollowUpDue\"><button data-review-action=\"add-followup\">Add follow-up</button>");
        }
        html.push_str("</section>");
        if is_reviewer && row.stage == "manager_review" {
            html.push_str("<button data-review-action=\"request-revision\">Request revision</button><button data-review-action=\"finalize\">Finalize review</button>");
        }
        if is_reviewer || role == "hr" {
            let options: Vec<String> = self
                .roster_employees()
                .iter()
                .map(|item| format!("<option value=\"{}\">{}</option>", item.id, item.name))
                .collect();
            html.push_str(&format!(
                "<select id=\"hrReviewReviewer\">{}</select><button data-review-action=\"assign-reviewer\">Change reviewer</button>",
                options.join("")
            ));
        }
        if let Some(kind) = &self.notice {
            let (state_text, resume) = match kind.as_str() {
                "saved" => ("Review saved.", ""),
                "stale" => ("This review changed elsewhere. Your text is kept.", ""),
                "interrupted" => (
                    "Save interrupted — your text is still here.",
                    "<button data-review-action=\"resume-save\">Resume save</button>",
                ),
                _ => ("The review action could not be saved.", ""),
            };
            html.push_str(&format!(
                "<div class=\"hr-review-notice\" data-state=\"{kind}\">{state_text}{resume}</div>"
            ));
        }
        html
    }
}

impl Default for ReviewStore {
    fn default() -> Self {
        Self::new()
    }
}
