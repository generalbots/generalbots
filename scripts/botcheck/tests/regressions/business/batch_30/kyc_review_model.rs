use crate::business::batch_30::batch_common::common::esc_html;
use super::kyc_model::{
    checks_for, decide_role_allowed, evidence_for, group_case, is_terminal, risk_summary,
    state_label, state_mark, status_key, CaseRow, EvidenceView,
};
use std::collections::{BTreeMap, HashMap, HashSet};

pub struct Review {
    role: String,
    rows: Vec<CaseRow>,
    selected_id: Option<String>,
    checked: HashMap<String, HashSet<String>>,
    pub grid_html: String,
    pub detail_html: String,
    pub detail_hidden: bool,
}

impl Review {
    pub fn new(role: &str) -> Self {
        Self {
            role: role.to_lowercase(),
            rows: Vec::new(),
            selected_id: None,
            checked: HashMap::new(),
            grid_html: String::new(),
            detail_html: String::new(),
            detail_hidden: true,
        }
    }

    pub fn set_rows(&mut self, rows: Vec<CaseRow>) {
        self.rows = rows;
    }

    pub fn select(&mut self, id: Option<&str>) {
        self.selected_id = id.map(String::from);
        self.render();
    }

    pub fn can_decide(&self) -> bool {
        decide_role_allowed(&self.role)
    }

    pub fn can_view_evidence(&self) -> bool {
        self.can_decide() || self.role == "auditor"
    }

    pub fn set_check(&mut self, case_id: &str, key: &str, value: bool) {
        if case_id.is_empty() || key.is_empty() {
            return;
        }
        let entry = self.checked.entry(case_id.to_string()).or_default();
        if value {
            entry.insert(key.to_string());
        } else {
            entry.remove(key);
        }
    }

    pub fn is_ready(&self, row: &CaseRow) -> bool {
        if is_terminal(row) {
            return true;
        }
        let items = checks_for(row, self.can_view_evidence());
        let Some(map) = self.checked.get(&row.id) else {
            return false;
        };
        !items.is_empty() && items.iter().all(|item| map.contains(&item.key))
    }

    pub fn evidence_for(&self, row: &CaseRow) -> EvidenceView {
        evidence_for(row, self.can_view_evidence())
    }

    fn current_row(&self) -> Option<&CaseRow> {
        let selected = self.selected_id.as_deref()?;
        self.rows.iter().find(|row| row.id == selected)
    }

    fn render_evidence(&self, row: &CaseRow) -> String {
        let evidence = self.evidence_for(row);
        let title = "<h3>Evidence</h3>";
        if !evidence.allowed {
            return format!(
                "<section class=\"kyc-review-evidence\" data-kyc-evidence=\"restricted\" role=\"note\">{title}<p class=\"kyc-review-evidence-note\">Evidence previews and decision actions are hidden for your role.</p></section>"
            );
        }
        let list = if evidence.items.is_empty() {
            "<p class=\"kyc-review-evidence-note\">No identity document on file</p>".to_string()
        } else {
            let items = evidence
                .items
                .iter()
                .map(|item| {
                    format!(
                        "<li class=\"kyc-evidence-item\"><span class=\"kyc-evidence-reference\">{}</span><span>{}</span></li>",
                        esc_html(&item.reference),
                        esc_html(&item.name)
                    )
                })
                .collect::<Vec<_>>()
                .join("");
            format!("<ul class=\"kyc-evidence-list\">{items}</ul>")
        };
        format!(
            "<section class=\"kyc-review-evidence\" data-kyc-evidence=\"available\">{title}{list}<p class=\"kyc-review-evidence-note\">Document evidence is handled in the separate documents view.</p></section>"
        )
    }

    fn render_checklist(&self, row: &CaseRow) -> String {
        let items = checks_for(row, self.can_view_evidence());
        let terminal = is_terminal(row);
        let interactive = !terminal && self.can_decide();
        let map = self.checked.get(&row.id);
        items
            .iter()
            .map(|item| {
                let safe_id = |value: &str| {
                    value.chars().map(|c| {
                        if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' }
                    }).collect::<String>()
                };
                let state_id = format!("kyc-state-{}-{}", safe_id(&row.id), safe_id(&item.key));
                let toggle = if interactive {
                    let checked = map.is_some_and(|set| set.contains(&item.key));
                    format!(
                        "<input type=\"checkbox\" class=\"kyc-checklist-check\" data-kyc-check=\"{}\"{} aria-label=\"{}\" aria-describedby=\"{}\">",
                        esc_html(&item.key),
                        if checked { " checked" } else { "" },
                        esc_html(&item.label),
                        esc_html(&state_id)
                    )
                } else {
                    String::new()
                };
                format!(
                    "<li class=\"kyc-checklist-step\" data-step-state=\"{}\" data-check-key=\"{}\"><label class=\"kyc-checklist-label\">{}<span class=\"kyc-checklist-mark\" aria-hidden=\"true\">{}</span><span class=\"kyc-checklist-copy\"><span class=\"kyc-checklist-text\">{}</span><span class=\"kyc-checklist-hint\">{}</span></span><span class=\"kyc-checklist-state\" id=\"{}\">{}</span></label></li>",
                    item.state,
                    esc_html(&item.key),
                    toggle,
                    state_mark(item.state),
                    esc_html(&item.label),
                    esc_html(&item.hint),
                    esc_html(&state_id),
                    state_label(item.state)
                )
            })
            .collect()
    }

    fn progress_text(&self, row: &CaseRow) -> String {
        let items = checks_for(row, self.can_view_evidence());
        let map = self.checked.get(&row.id);
        let done = items
            .iter()
            .filter(|item| map.is_some_and(|set| set.contains(&item.key)))
            .count();
        format!("{} of {} checks confirmed", done, items.len())
    }

    pub fn render(&mut self) {
        let mut groups: BTreeMap<String, Vec<CaseRow>> = BTreeMap::new();
        for row in &self.rows {
            let key = group_case(row, row.created_at_ms);
            groups.entry(key).or_default().push(row.clone());
        }
        let mut grid = String::new();
        for (key, mut rows) in groups {
            rows.sort_by_key(|row| row.created_at_ms);
            let parts: Vec<&str> = key.split(':').collect();
            let status = parts.first().copied().unwrap_or("pending");
            let age = parts.get(1).copied().unwrap_or("new");
            grid.push_str(&format!(
                "<section class=\"kyc-review-group\"><h3>{} · {}</h3>",
                esc_html(status_label(status)),
                esc_html(age)
            ));
            for row in rows {
                let active = self
                    .selected_id
                    .as_deref()
                    .is_some_and(|selected| selected == row.id);
                let reasons = if row.reasons.is_empty() {
                    "Pending review".to_string()
                } else {
                    row.reasons.join(", ")
                };
                grid.push_str(&format!(
                    "<article class=\"kyc-card kyc-review-card{}\" data-kyc-select=\"{}\" tabindex=\"0\" role=\"button\"><div class=\"kyc-card-header\"><span class=\"kyc-card-title\">{}</span><span class=\"kyc-badge {}\">{}</span></div><p class=\"kyc-review-why\">Why this record awaits review: {}</p></article>",
                    if active { " is-selected" } else { "" },
                    esc_html(&row.id),
                    esc_html(&row.kind),
                    status_key(&row.status),
                    esc_html(status_label(status)),
                    esc_html(&reasons)
                ));
            }
            grid.push_str("</section>");
        }
        self.grid_html = grid;
        let Some(current) = self.current_row().cloned() else {
            self.selected_id = None;
            self.detail_hidden = true;
            self.detail_html.clear();
            return;
        };
        self.detail_hidden = false;
        let terminal = is_terminal(&current);
        let ready = self.is_ready(&current);
        let mut actions = String::new();
        if !terminal {
            if self.can_decide() {
                actions.push_str(&format!(
                    "<div class=\"kyc-review-actions\"><button type=\"button\" class=\"kyc-btn kyc-btn-success\" data-kyc-detail-action=\"approve\"{}>Approve</button><button type=\"button\" class=\"kyc-btn kyc-btn-danger\" data-kyc-detail-action=\"reject\">Reject</button></div>",
                    if ready { "" } else { " disabled" }
                ));
                if !ready {
                    actions.push_str("<p class=\"kyc-review-required\" data-kyc-required-note role=\"status\">Confirm every required check before deciding.</p>");
                }
            } else {
                actions.push_str("<p class=\"kyc-review-readonly\" role=\"note\">Your role can view the checklist but cannot record a decision.</p>");
            }
        }
        let progress = if self.can_decide() && !terminal {
            format!(
                "<p class=\"kyc-review-progress\" data-kyc-progress role=\"status\" aria-live=\"polite\">{}</p>",
                esc_html(&self.progress_text(&current))
            )
        } else {
            String::new()
        };
        let summary = risk_summary(&current);
        let summary_html = if summary.is_empty() {
            String::new()
        } else {
            format!("<p class=\"kyc-review-meta\">{}</p>", esc_html(&summary))
        };
        let terminal_html = if terminal {
            "<p class=\"kyc-review-meta\">Review recorded</p>".to_string()
        } else {
            String::new()
        };
        let checklist = self.render_checklist(&current);
        let evidence = self.render_evidence(&current);
        let detail = format!(
            "<header class=\"kyc-review-head\"><h2>{}</h2><button type=\"button\" class=\"kyc-btn\" data-kyc-detail-close>Back</button></header><p class=\"kyc-review-meta\"><span class=\"kyc-badge {}\">{}</span></p>{}<h3>Guided review</h3><p class=\"kyc-review-guide-hint\">Confirm every required check before recording a decision.</p>{}<ul class=\"kyc-checklist\">{}</ul>{}<h3>Decision history</h3><div class=\"kyc-review-history\" data-kyc-history-host>Loading...</div>{}",
            esc_html(&current.kind),
            status_key(&current.status),
            esc_html(status_label(status_key(&current.status))),
            summary_html,
            progress,
            checklist,
            evidence,
            terminal_html,
        );
        self.detail_html = detail;
        self.detail_html.push_str(&actions);
    }
}

fn status_label(status: &str) -> &'static str {
    match status {
        "verified" => "Verified",
        "failed" => "Failed",
        _ => "Pending",
    }
}
