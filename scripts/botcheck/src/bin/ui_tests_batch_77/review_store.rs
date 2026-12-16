//! Rust state machine for the HR review-progress fixture and view (#4109).

use crate::common;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Employee {
    pub id: String,
    pub name: String,
    pub email: String,
    pub in_roster: bool,
}

#[derive(Clone, Debug)]
pub struct Participant {
    pub id: String,
    pub stage: String,
    pub self_draft: String,
    pub self_shared: String,
    pub feedback_draft: String,
    pub feedback_shared: String,
    pub version: i64,
    pub reviewer_id: String,
    pub acknowledged_at: Option<String>,
    pub agreement: String,
    pub revision_requested_at: Option<String>,
}

impl Participant {
    fn new(employee_id: &str) -> Self {
        Self {
            id: format!("p-{employee_id}"),
            stage: "self_assessment".to_string(),
            self_draft: String::new(),
            self_shared: String::new(),
            feedback_draft: String::new(),
            feedback_shared: String::new(),
            version: 0,
            reviewer_id: "e3".to_string(),
            acknowledged_at: None,
            agreement: "none".to_string(),
            revision_requested_at: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Followup {
    pub id: String,
    pub title: String,
    pub owner_email: String,
    pub due_date: String,
    pub status: String,
}

#[derive(Clone, Debug)]
pub struct ReviewStore {
    pub(crate) employees: Vec<Employee>,
    pub(crate) cycle_active: bool,
    pub(crate) participants: BTreeMap<String, Participant>,
    pub(crate) followups: BTreeMap<String, Vec<Followup>>,
    pub(crate) posts: Vec<Value>,
    pub(crate) actor: String,
    pub(crate) fail_saves: bool,
    pub(crate) selected: Option<String>,
    pub(crate) detail_version: i64,
    pub(crate) detail_status: String,
    pub(crate) roster_status: String,
    pub(crate) self_field: String,
    pub(crate) feedback_field: String,
    pub(crate) last_section: String,
    pub(crate) last_share: bool,
    pub(crate) notice: Option<String>,
}

impl ReviewStore {
    pub fn new() -> Self {
        Self {
            employees: vec![
                Employee {
                    id: "e1".to_string(),
                    name: "Alex Kim".to_string(),
                    email: "ana@example.com".to_string(),
                    in_roster: true,
                },
                Employee {
                    id: "e2".to_string(),
                    name: "Alex Kim".to_string(),
                    email: "bia@example.com".to_string(),
                    in_roster: true,
                },
                Employee {
                    id: "e3".to_string(),
                    name: "Casey Reviewer".to_string(),
                    email: "casey@example.com".to_string(),
                    in_roster: false,
                },
            ],
            cycle_active: true,
            participants: BTreeMap::new(),
            followups: BTreeMap::new(),
            posts: Vec::new(),
            actor: "ana@example.com".to_string(),
            fail_saves: false,
            selected: None,
            detail_version: 0,
            detail_status: "idle".to_string(),
            roster_status: "ready".to_string(),
            self_field: String::new(),
            feedback_field: String::new(),
            last_section: String::new(),
            last_share: false,
            notice: None,
        }
    }

    pub fn set_actor(&mut self, email: &str) {
        self.actor = email.to_string();
    }

    pub fn fail_saves(&mut self, value: bool) {
        self.fail_saves = value;
    }

    pub fn clear_cycle(&mut self) {
        self.cycle_active = false;
    }

    pub fn restore_cycle(&mut self) {
        self.cycle_active = true;
    }

    pub fn bump(&mut self, employee_id: &str) {
        let row = self.ensure_participant(employee_id);
        row.version += 1;
    }

    fn ensure_participant(&mut self, employee_id: &str) -> &mut Participant {
        self.participants
            .entry(employee_id.to_string())
            .or_insert_with(|| Participant::new(employee_id))
    }

    pub fn participant(&self, employee_id: &str) -> Participant {
        match self.participants.get(employee_id) {
            Some(row) => row.clone(),
            None => Participant::new(employee_id),
        }
    }

    pub(crate) fn employee(&self, employee_id: &str) -> Option<Employee> {
        self.employees
            .iter()
            .find(|employee| employee.id == employee_id)
            .cloned()
    }

    pub(crate) fn role_of(&self, employee: &Employee) -> String {
        if self.actor == employee.email {
            return "employee".to_string();
        }
        let row = self.participant(&employee.id);
        if let Some(reviewer) = self.employee(&row.reviewer_id) {
            if self.actor == reviewer.email {
                return "reviewer".to_string();
            }
        }
        "hr".to_string()
    }

    pub fn last_post(&self) -> Option<Value> {
        self.posts.last().cloned()
    }

    pub fn open(&mut self, employee_id: &str) {
        let Some(employee) = self.employee(employee_id) else {
            return;
        };
        let role = self.role_of(&employee);
        self.ensure_participant(employee_id);
        let row = self.participant(employee_id);
        self.selected = Some(employee_id.to_string());
        self.detail_version = row.version;
        self.detail_status = "ready".to_string();
        self.notice = None;
        self.self_field = if role == "employee" {
            row.self_draft.clone()
        } else {
            row.self_shared.clone()
        };
        self.feedback_field = if role == "reviewer" {
            row.feedback_draft.clone()
        } else {
            row.feedback_shared.clone()
        };
        self.last_section.clear();
    }

    pub fn reload(&mut self, email: &str) {
        self.set_actor(email);
        self.roster_status = "ready".to_string();
    }

    pub fn save_section(&mut self, section: &str, share: bool) -> Result<(), u16> {
        let Some(employee_id) = self.selected.clone() else {
            return Err(400);
        };
        let Some(employee) = self.employee(&employee_id) else {
            return Err(404);
        };
        let role = self.role_of(&employee);
        let text = if section == "self" {
            self.self_field.clone()
        } else {
            self.feedback_field.clone()
        };
        self.last_section = section.to_string();
        self.last_share = share;
        if self.fail_saves {
            self.notice = Some("interrupted".to_string());
            return Err(503);
        }
        let row = self.participant(&employee_id);
        if self.detail_version != row.version {
            self.notice = Some("stale".to_string());
            return Err(409);
        }
        if (section == "self" && role != "employee")
            || (section == "feedback" && role != "reviewer")
        {
            self.notice = Some("error".to_string());
            return Err(403);
        }
        self.posts.push(json!({
            "employee_id": employee_id,
            "section": section,
            "text": text,
            "share": share,
            "version": row.version,
        }));
        let row = self.ensure_participant(&employee_id);
        if section == "self" {
            row.self_draft = text;
            if share {
                row.self_shared = row.self_draft.clone();
                if row.stage == "self_assessment" || row.stage == "revision_requested" {
                    row.stage = "manager_review".to_string();
                }
            }
        } else {
            row.feedback_draft = text;
            if share {
                row.feedback_shared = row.feedback_draft.clone();
            }
        }
        row.version += 1;
        self.detail_version = row.version;
        self.notice = Some("saved".to_string());
        Ok(())
    }

    pub fn resume_save(&mut self) -> Result<(), u16> {
        let section = self.last_section.clone();
        let share = self.last_share;
        self.save_section(&section, share)
    }

    pub fn action(&mut self, action: &str, extra: Value) -> Result<(), u16> {
        let Some(employee_id) = self.selected.clone() else {
            return Err(400);
        };
        let gated = matches!(
            action,
            "acknowledge" | "agree" | "disagree" | "request_revision" | "finalize"
                | "assign_reviewer"
        );
        let row = self.participant(&employee_id);
        if gated && self.detail_version != row.version {
            self.notice = Some("stale".to_string());
            return Err(409);
        }
        let mut body = match extra {
            Value::Object(map) => map,
            _ => serde_json::Map::new(),
        };
        body.insert("action".to_string(), Value::String(action.to_string()));
        body.insert(
            "employee_id".to_string(),
            Value::String(employee_id.clone()),
        );
        self.posts.push(Value::Object(body.clone()));
        if action == "add_followup" {
            let list = self.followups.entry(employee_id.clone()).or_default();
            let next_id = format!("f{}", list.len() + 1);
            list.push(Followup {
                id: next_id,
                title: body
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                owner_email: body
                    .get("owner_email")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                due_date: body
                    .get("due_date")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                status: "open".to_string(),
            });
        }
        if action == "complete_followup" || action == "reopen_followup" {
            let followup_id = body
                .get("followup_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if let Some(list) = self.followups.get_mut(&employee_id) {
                if let Some(found) = list.iter_mut().find(|item| item.id == followup_id) {
                    found.status = if action == "complete_followup" {
                        "done".to_string()
                    } else {
                        "open".to_string()
                    };
                }
            }
        }
        let row = self.ensure_participant(&employee_id);
        match action {
            "acknowledge" => {
                row.acknowledged_at = Some("2026-12-15T11:00:00Z".to_string());
            }
            "agree" | "disagree" => {
                row.agreement = body
                    .get("agreement")
                    .and_then(Value::as_str)
                    .unwrap_or(&row.agreement)
                    .to_string();
            }
            "request_revision" => {
                row.stage = "revision_requested".to_string();
                row.revision_requested_at = Some("2026-12-10T09:00:00Z".to_string());
            }
            "finalize" => row.stage = "completed".to_string(),
            "assign_reviewer" => {
                row.reviewer_id = body
                    .get("reviewer_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
            }
            _ => {}
        }
        if gated {
            row.version += 1;
            self.detail_version = row.version;
        }
        self.notice = Some("saved".to_string());
        Ok(())
    }

    pub fn add_followup(&mut self, title: &str, owner: &str, due: &str) -> Result<(), u16> {
        let valid_due = due.len() == 10
            && common::parse_ymd(due).is_some()
            && due.as_bytes().get(4) == Some(&b'-')
            && due.as_bytes().get(7) == Some(&b'-');
        if title.trim().is_empty() || owner.trim().is_empty() || !valid_due {
            self.notice = Some("error".to_string());
            return Err(400);
        }
        self.action(
            "add_followup",
            json!({"title": title.trim(), "owner_email": owner.trim(), "due_date": due.trim()}),
        )
    }
}

