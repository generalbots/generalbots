//! Rust model of the VDI session rail/find modules for #3971.

use std::collections::BTreeMap;

#[derive(Clone)]
pub struct Session {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u32,
    pub protocol: String,
    pub state: String,
    pub connected: bool,
}

pub struct Connection {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u32,
    pub protocol: String,
    pub last_used_at: Option<String>,
}

#[derive(Clone)]
pub struct Selection {
    pub kind: String,
    pub id: String,
}

pub struct Toast {
    pub message: String,
}

pub struct SessionFindModel {
    sessions: Vec<Session>,
    connections: Vec<Connection>,
    labels: BTreeMap<String, String>,
    search: String,
    filter: String,
    selected: Option<Selection>,
    detail_open: bool,
    session_storage_selected: String,
    find_current_html: String,
    find_saved_html: String,
    find_summary: String,
    find_results_hidden: bool,
    find_current_group_hidden: bool,
    find_saved_group_hidden: bool,
    find_detail_html: String,
    find_detail_hidden: bool,
    sessions_section_hidden: bool,
    session_list_html: String,
    active_element: String,
    label_input: String,
    resume_calls: Vec<String>,
    end_calls: Vec<String>,
    connect_calls: Vec<String>,
    toasts: Vec<Toast>,
}

impl SessionFindModel {
    pub fn new() -> Self {
        let mut model = Self {
            sessions: super::session_find_data::sessions(),
            connections: super::session_find_data::connections(),
            labels: BTreeMap::new(),
            search: String::new(),
            filter: "all".to_string(),
            selected: None,
            detail_open: false,
            session_storage_selected: String::new(),
            find_current_html: String::new(),
            find_saved_html: String::new(),
            find_summary: String::new(),
            find_results_hidden: true,
            find_current_group_hidden: true,
            find_saved_group_hidden: true,
            find_detail_html: String::new(),
            find_detail_hidden: true,
            sessions_section_hidden: false,
            session_list_html: String::new(),
            active_element: String::new(),
            label_input: String::new(),
            resume_calls: Vec::new(),
            end_calls: Vec::new(),
            connect_calls: Vec::new(),
            toasts: Vec::new(),
        };
        model.render_all();
        model
    }

    pub fn search_value(&self) -> &str { &self.search }
    pub fn filter_value(&self) -> &str { &self.filter }

    pub fn display_label(&self, kind: &str, id: &str) -> String {
        let key = format!("{kind}:{id}");
        match self.labels.get(&key) {
            Some(value) => value.clone(),
            None => String::new(),
        }
    }

    pub fn labels_json(&self) -> String {
        match serde_json::to_string(&self.labels) {
            Ok(value) => value,
            Err(_) => "{}".to_string(),
        }
    }

    pub fn selected_row(&self) -> Option<&Selection> { self.selected.as_ref() }
    pub fn session_detail_open(&self) -> bool { self.detail_open }
    pub fn selected_storage(&self) -> &str { &self.session_storage_selected }
    pub fn active_element(&self) -> &str { &self.active_element }
    pub fn session_list_html(&self) -> &str { &self.session_list_html }
    pub fn find_current_html(&self) -> &str { &self.find_current_html }
    pub fn find_saved_html(&self) -> &str { &self.find_saved_html }
    pub fn find_summary(&self) -> &str { &self.find_summary }
    pub fn find_results_hidden(&self) -> bool { self.find_results_hidden }
    pub fn find_current_group_hidden(&self) -> bool { self.find_current_group_hidden }
    pub fn find_saved_group_hidden(&self) -> bool { self.find_saved_group_hidden }
    pub fn find_detail_html(&self) -> &str { &self.find_detail_html }
    pub fn find_detail_hidden(&self) -> bool { self.find_detail_hidden }
    pub fn sessions_section_hidden(&self) -> bool { self.sessions_section_hidden }
    pub fn toasts(&self) -> &[Toast] { &self.toasts }
    pub fn resume_calls(&self) -> &[String] { &self.resume_calls }
    pub fn end_calls(&self) -> &[String] { &self.end_calls }
    pub fn connect_calls(&self) -> &[String] { &self.connect_calls }

    pub fn session_name(&self, id: &str) -> Option<&str> {
        self.sessions
            .iter()
            .find(|session| session.id == id)
            .map(|session| session.name.as_str())
    }

    fn query(&self) -> String {
        self.search.trim().to_lowercase()
    }

    fn running_only(&self) -> bool {
        self.filter == "running"
    }

    fn find_active(&self) -> bool {
        !self.query().is_empty() || self.running_only()
    }

    fn selected_matches(&self, kind: &str, id: &str) -> bool {
        self.selected
            .as_ref()
            .map(|selection| selection.kind == kind && selection.id == id)
            == Some(true)
    }

    fn matches(values: &[String], needle: &str) -> bool {
        if needle.is_empty() {
            return true;
        }
        values.join(" ").to_lowercase().contains(needle)
    }

    fn session_matches(&self, session: &Session) -> bool {
        let running = session.connected || session.state == "ready";
        if self.running_only() && !running {
            return false;
        }
        Self::matches(
            &[
                self.display_label("session", &session.id),
                session.name.clone(),
                session.host.clone(),
                session.protocol.clone(),
                session.state.clone(),
            ],
            &self.query(),
        )
    }

    fn connection_matches(&self, connection: &Connection) -> bool {
        if self.running_only() {
            return false;
        }
        Self::matches(
            &[
                self.display_label("connection", &connection.id),
                connection.name.clone(),
                connection.host.clone(),
                String::new(),
                connection.protocol.clone(),
                connection.port.to_string(),
            ],
            &self.query(),
        )
    }

    fn session_row_html(&self, session: &Session) -> String {
        let personal = self.display_label("session", &session.id);
        super::session_find_html::session_row_html(
            session,
            &personal,
            self.selected.as_ref(),
            self.detail_open,
            self.find_active(),
        )
    }

    fn connection_row_html(&self, connection: &Connection) -> String {
        let personal = self.display_label("connection", &connection.id);
        super::session_find_html::connection_row_html(
            connection,
            &personal,
            self.selected.as_ref(),
            self.detail_open,
            self.find_active(),
        )
    }

    fn detail_html(&self, selection: &Selection) -> String {
        let label = self.display_label(&selection.kind, &selection.id);
        if selection.kind == "session" {
            let session = self
                .sessions
                .iter()
                .find(|item| item.id == selection.id);
            super::session_find_html::detail_html(selection, session, None, &label)
        } else {
            let connection = self
                .connections
                .iter()
                .find(|item| item.id == selection.id);
            super::session_find_html::detail_html(selection, None, connection, &label)
        }
    }

    fn render_detail(&mut self) {
        self.find_detail_html.clear();
        self.find_detail_hidden = true;
        if !self.detail_open {
            return;
        }
        let Some(selection) = self.selected.clone() else {
            return;
        };
        let html = self.detail_html(&selection);
        if html.is_empty() {
            return;
        }
        self.find_detail_html = html;
        self.find_detail_hidden = false;
    }

    fn render_find(&mut self) {
        let active = self.find_active();
        self.find_results_hidden = !active;
        if !active {
            self.render_detail();
            return;
        }
        let current = self
            .sessions
            .iter()
            .filter(|session| self.session_matches(session))
            .map(|session| self.session_row_html(session))
            .collect::<Vec<_>>();
        let saved = self
            .connections
            .iter()
            .filter(|connection| self.connection_matches(connection))
            .map(|connection| self.connection_row_html(connection))
            .collect::<Vec<_>>();
        self.find_summary = format!("{} current, {} saved", current.len(), saved.len());
        self.find_current_group_hidden = current.is_empty();
        self.find_saved_group_hidden = saved.is_empty();
        self.find_current_html = current.join("");
        self.find_saved_html = saved.join("");
        self.render_detail();
    }

    fn render_sessions(&mut self) {
        let rows = self
            .sessions
            .iter()
            .filter(|session| self.session_matches(session))
            .map(|session| self.session_row_html(session))
            .collect::<Vec<_>>();
        self.sessions_section_hidden = self.find_active();
        self.session_list_html = rows.join("");
        self.render_find();
    }

    pub fn render_all(&mut self) {
        self.render_sessions();
    }

    pub fn set_search(&mut self, query: &str, filter: &str) {
        self.search = query.to_string();
        self.filter = filter.to_string();
        self.render_all();
    }

    pub fn set_display_label(&mut self, kind: &str, id: &str, value: &str) {
        let key = format!("{kind}:{id}");
        let label = value.trim();
        if label.is_empty() {
            self.labels.remove(&key);
        } else {
            self.labels.insert(key, label.to_string());
        }
    }

    pub fn click_clear(&mut self) {
        if let Some(selection) = &self.selected {
            if selection.kind == "connection" {
                self.detail_open = false;
            }
        }
        self.search.clear();
        self.filter = "all".to_string();
        self.render_sessions();
        self.active_element = "vdi-session-search".to_string();
    }

    fn open_row_detail(&mut self, kind: &str, id: &str) {
        if id.is_empty() {
            return;
        }
        self.selected = Some(Selection {
            kind: kind.to_string(),
            id: id.to_string(),
        });
        self.detail_open = true;
        self.session_storage_selected = format!("{kind}:{id}");
        self.render_all();
        self.active_element = id.to_string();
    }

    pub fn keydown_search_enter(&mut self) -> bool {
        let first_session = self
            .sessions
            .iter()
            .find(|session| self.session_matches(session))
            .map(|session| session.id.clone());
        if let Some(id) = first_session {
            self.open_row_detail("session", &id);
            return true;
        }
        let first_connection = self
            .connections
            .iter()
            .find(|connection| self.connection_matches(connection))
            .map(|connection| connection.id.clone());
        if let Some(id) = first_connection {
            self.open_row_detail("connection", &id);
        }
        true
    }

    pub fn click_select_session(&mut self, id: &str) {
        self.open_row_detail("session", id);
    }

    pub fn click_detail_close(&mut self) {
        if !self.detail_open {
            return;
        }
        let Some(target) = self.selected.clone() else {
            return;
        };
        self.detail_open = false;
        self.render_detail();
        self.render_all();
        self.active_element = target.id;
    }

    pub fn set_label_input(&mut self, value: &str) {
        self.label_input = value.to_string();
    }

    pub fn click_save_label(&mut self, kind: &str, id: &str) {
        let value = self.label_input.clone();
        self.set_display_label(kind, id, &value);
        self.toasts.push(Toast {
            message: "Label saved.".to_string(),
        });
        self.render_all();
        self.active_element = "vdi-display-label".to_string();
    }

    pub fn click_resume(&mut self, id: &str) {
        self.resume_calls.push(id.to_string());
    }

    pub fn click_end(&mut self, id: &str) {
        self.end_calls.push(id.to_string());
    }

    pub fn click_connect(&mut self, id: &str) {
        self.connect_calls.push(id.to_string());
    }
}

fn esc_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn esc_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
