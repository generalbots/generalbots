//! KYC queue navigation model for #3974.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone)]
pub struct KycRow {
    id: String,
    status: String,
    created_order: i64,
}

impl KycRow {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn created_order(&self) -> i64 {
        self.created_order
    }
}

fn is_pending(row: &KycRow) -> bool {
    let status = row.status.to_lowercase();
    !matches!(
        status.as_str(),
        "approved" | "rejected" | "expired" | "reassigned"
    )
}

fn status_key(status: &str) -> &'static str {
    match status.to_lowercase().as_str() {
        "approved" => "verified",
        "rejected" | "expired" => "failed",
        _ => "pending",
    }
}

fn group_key(row: &KycRow) -> String {
    format!("{}:new", status_key(&row.status))
}

pub fn row(id: &str, status: &str, order: i64) -> KycRow {
    KycRow {
        id: id.to_string(),
        status: status.to_string(),
        created_order: order,
    }
}

pub struct KycModel {
    pub rows: Vec<KycRow>,
    filter: String,
    selected_id: Option<String>,
    notice: String,
    reliable_count: bool,
    pub detail_hidden: bool,
    pub layout_detail_open: String,
    pub grid_html: String,
    pub grid_scroll_top: i64,
    pub card_ids: Vec<String>,
    pub nav_position_text: String,
    pub nav_notice_text: String,
    pub nav_notice_hidden: bool,
    pub next_pending_disabled: bool,
    pub return_case_disabled: bool,
    pub pending_aria_pressed: String,
    pub detail_html: String,
    detail_selected_id: Option<String>,
    pub active_element_select: Option<String>,
    checked: BTreeMap<String, BTreeSet<String>>,
    pub verify_calls: usize,
    pub reject_calls: usize,
    pub storage_calls: usize,
    pub history_calls: usize,
}

impl KycModel {
    pub fn new(rows: Vec<KycRow>) -> Self {
        Self {
            rows,
            filter: "all".to_string(),
            selected_id: None,
            notice: String::new(),
            reliable_count: true,
            detail_hidden: true,
            layout_detail_open: "false".to_string(),
            grid_html: String::new(),
            grid_scroll_top: 0,
            card_ids: Vec::new(),
            nav_position_text: String::new(),
            nav_notice_text: String::new(),
            nav_notice_hidden: true,
            next_pending_disabled: true,
            return_case_disabled: true,
            pending_aria_pressed: "false".to_string(),
            detail_html: String::new(),
            detail_selected_id: None,
            active_element_select: None,
            checked: BTreeMap::new(),
            verify_calls: 0,
            reject_calls: 0,
            storage_calls: 0,
            history_calls: 0,
        }
    }

    fn pending_order(&self) -> Vec<KycRow> {
        let mut list = self
            .rows
            .iter()
            .filter(|row| is_pending(row))
            .cloned()
            .collect::<Vec<_>>();
        list.sort_by(|a, b| {
            group_key(a)
                .cmp(&group_key(b))
                .then(a.created_order.cmp(&b.created_order))
        });
        list
    }

    fn next_pending_id(&self) -> Option<String> {
        let ordered = self.pending_order();
        if ordered.is_empty() {
            return None;
        }
        let selected = match self.selected_id.clone() {
            Some(value) => value,
            None => String::new(),
        };
        let ids = ordered.iter().map(|row| row.id.clone()).collect::<Vec<_>>();
        let index = ids.iter().position(|id| id == &selected);
        match index {
            None => Some(ordered[0].id.clone()),
            Some(position) => {
                if position + 1 >= ordered.len() {
                    None
                } else {
                    Some(ordered[position + 1].id.clone())
                }
            }
        }
    }

    fn render_detail(&mut self, current: Option<&KycRow>) {
        let Some(row) = current else {
            self.detail_hidden = true;
            self.layout_detail_open = "false".to_string();
            self.detail_html.clear();
            self.detail_selected_id = None;
            return;
        };
        self.detail_hidden = false;
        self.layout_detail_open = "true".to_string();
        self.detail_selected_id = Some(row.id.clone());
        let checks = self.checked.get(&row.id);
        let checked_identity = checks
            .map(|keys| keys.contains("identity"))
            == Some(true);
        self.detail_html = format!(
            r#"<li class="kyc-checklist-step"><input type="checkbox" class="kyc-checklist-check" data-kyc-check="identity"{}></li>"#,
            if checked_identity { " checked" } else { "" }
        );
    }

    pub fn render(&mut self, rows: Vec<KycRow>, refresh: bool, reliable_count: bool) {
        self.rows = rows;
        self.reliable_count = reliable_count;
        if refresh {
            if let Some(selected) = self.selected_id.clone() {
                let row = self.rows.iter().find(|item| item.id == selected);
                match row {
                    Some(found) if is_pending(found) => self.notice.clear(),
                    _ => {
                        self.notice =
                            "The selected case is no longer in the pending queue.".to_string();
                        self.selected_id = None;
                    }
                }
            }
        }
        let visible = if self.filter == "pending" {
            self.rows
                .iter()
                .filter(|row| is_pending(row))
                .cloned()
                .collect::<Vec<_>>()
        } else {
            self.rows.clone()
        };
        let pending = self.pending_order();
        let selected = match self.selected_id.clone() {
            Some(value) => value,
            None => String::new(),
        };
        let pending_ids = pending
            .iter()
            .map(|row| row.id.clone())
            .collect::<Vec<_>>();
        let selected_index = pending_ids.iter().position(|id| id == &selected);
        let selected_is_pending = selected_index.is_some();
        let has_pending = !pending.is_empty();
        let has_next = has_pending
            && match selected_index {
                Some(index) => index + 1 < pending.len(),
                None => true,
            };
        self.nav_position_text = match selected_index {
            Some(index) if self.reliable_count => {
                format!("{} of {} pending", index + 1, pending.len())
            }
            _ => String::new(),
        };
        self.nav_notice_text = self.notice.clone();
        self.nav_notice_hidden = self.notice.is_empty();
        self.next_pending_disabled = !has_next;
        self.return_case_disabled = self.selected_id.is_none();
        self.pending_aria_pressed = if self.filter == "pending" {
            "true".to_string()
        } else {
            "false".to_string()
        };

        if visible.is_empty() {
            self.card_ids.clear();
            self.grid_html = if !self.rows.is_empty() {
                "<div class=\"kyc-empty\"><h3>No Verifications</h3><p>No pending cases. Turn off Pending only to see every case.</p></div>".to_string()
            } else {
                "<div class=\"kyc-empty\"><h3>No Verifications</h3><p>No pending verifications at this time</p></div>".to_string()
            };
            self.render_detail(None);
            return;
        }

        let scroll = self.grid_scroll_top;
        let mut groups: BTreeMap<String, Vec<KycRow>> = BTreeMap::new();
        for item in &visible {
            groups
                .entry(group_key(item))
                .or_default()
                .push(item.clone());
        }
        let mut ids = Vec::new();
        let mut html = String::new();
        for (_, mut group) in groups {
            group.sort_by(|a, b| a.created_order.cmp(&b.created_order));
            for item in group {
                let active = self.selected_id.as_deref() == Some(item.id.as_str());
                html.push_str(&format!(
                    r#"<article class="kyc-card kyc-review-card{}" data-kyc-select="{}" tabindex="0" role="button"></article>"#,
                    if active { " is-selected" } else { "" },
                    item.id
                ));
                ids.push(item.id);
            }
        }
        self.grid_html = html;
        self.card_ids = ids;
        self.grid_scroll_top = scroll;
        let current = visible
            .iter()
            .find(|item| self.selected_id.as_deref() == Some(item.id.as_str()))
            .cloned();
        if current.is_none() {
            self.selected_id = None;
        }
        self.render_detail(current.as_ref());
    }

    pub fn select(&mut self, id: &str) {
        self.notice.clear();
        self.selected_id = Some(id.to_string());
        let rows = self.rows.clone();
        self.render(rows, false, true);
        if self.card_ids.iter().any(|card| card == id) {
            self.active_element_select = Some(id.to_string());
        }
    }

    pub fn set_check(&mut self, case_id: &str, key: &str, value: bool) {
        if value {
            self.checked
                .entry(case_id.to_string())
                .or_default()
                .insert(key.to_string());
        } else if let Some(keys) = self.checked.get_mut(case_id) {
            keys.remove(key);
        }
    }

    pub fn click_pending_only(&mut self) {
        self.filter = if self.filter == "pending" {
            "all".to_string()
        } else {
            "pending".to_string()
        };
        self.notice.clear();
        let rows = self.rows.clone();
        self.render(rows, false, true);
    }

    pub fn click_return_case(&mut self) {
        if let Some(id) = self.selected_id.clone() {
            self.render_detail(None);
            self.active_element_select = Some(id);
        }
    }

    pub fn click_next_pending(&mut self) {
        if let Some(next) = self.next_pending_id() {
            self.select(&next);
        }
    }

    pub fn set_rows(&mut self, rows: Vec<KycRow>) {
        self.rows = rows;
    }

    pub fn card_selected(&self, id: &str) -> bool {
        self.grid_html.contains(&format!(
            r#"class="kyc-card kyc-review-card is-selected" data-kyc-select="{id}""#
        ))
    }

    pub fn detail_check_checked(&self, key: &str) -> bool {
        let Some(id) = &self.detail_selected_id else {
            return false;
        };
        self.checked
            .get(id)
            .map(|keys| keys.contains(key))
            == Some(true)
    }
}
