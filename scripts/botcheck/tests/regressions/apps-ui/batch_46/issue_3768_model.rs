use std::collections::{BTreeMap, VecDeque};

const LIVE_ROLES: &[&str] = &["alert", "status", "log"];

#[derive(Clone, Debug)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub status: String,
}

pub fn projects() -> Vec<Project> {
    vec![
        Project {
            id: "p-1".to_string(),
            name: "Alpha".to_string(),
            status: "active".to_string(),
        },
        Project {
            id: "p-2".to_string(),
            name: "Beta".to_string(),
            status: "planning".to_string(),
        },
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListAction {
    None,
    Retry,
    SignIn,
}

#[derive(Clone, Debug)]
pub struct ListEl {
    pub id: usize,
    pub aria_live: String,
    pub aria_busy: String,
    pub text: String,
    pub items: Vec<Project>,
    error_role: Option<String>,
    error_text: String,
    pub action: ListAction,
}

impl ListEl {
    fn new(id: usize) -> Self {
        Self {
            id,
            aria_live: "polite".to_string(),
            aria_busy: "true".to_string(),
            text: "Loading projects...".to_string(),
            items: Vec::new(),
            error_role: None,
            error_text: String::new(),
            action: ListAction::None,
        }
    }
}

#[derive(Clone, Debug)]
struct Request {
    container_id: usize,
}

#[derive(Clone, Debug)]
pub enum Response {
    Http {
        status: u16,
        ok: bool,
        projects: Option<Vec<Project>>,
    },
    NetworkError,
}

#[derive(Clone, Debug)]
pub struct LiveRegion {
    pub is_alert_child: bool,
    pub text: String,
    pub role: Option<String>,
}

pub struct ProjectWorld {
    list: Option<ListEl>,
    next_container_id: usize,
    pending: BTreeMap<usize, Request>,
    pub request_log: Vec<String>,
    active_request: Option<usize>,
    next_request_id: usize,
    responses: VecDeque<Response>,
}

impl ProjectWorld {
    pub fn new() -> Self {
        Self {
            list: Some(ListEl::new(1)),
            next_container_id: 2,
            pending: BTreeMap::new(),
            request_log: Vec::new(),
            active_request: None,
            next_request_id: 1,
            responses: VecDeque::new(),
        }
    }

    pub fn push_response(&mut self, response: Response) {
        self.responses.push_back(response);
    }

    pub fn current_list(&self) -> Option<&ListEl> {
        self.list.as_ref()
    }

    fn announce(&mut self, mode: &str) {
        if let Some(list) = self.list.as_mut() {
            list.aria_live = if mode == "alert" {
                "off".to_string()
            } else {
                "polite".to_string()
            };
        }
    }

    fn begin_request(&mut self, query: &str) -> Option<usize> {
        let container_id = self.current_list()?.id;
        let id = self.next_request_id;
        self.next_request_id += 1;
        let url = if query.is_empty() {
            "/api/projects".to_string()
        } else {
            format!("/api/projects?q={}", super::support::url_encode(query))
        };
        let request = Request { container_id };
        self.pending.insert(id, request);
        self.request_log.push(url);
        self.active_request = Some(id);
        self.announce("status");
        if let Some(list) = self.list.as_mut() {
            list.aria_busy = "true".to_string();
            list.text = "Loading projects...".to_string();
            list.items.clear();
            list.error_role = None;
            list.error_text.clear();
            list.action = ListAction::None;
        }
        Some(id)
    }

    fn is_current_request(&self, request_id: usize) -> bool {
        if self.active_request != Some(request_id) {
            return false;
        }
        let request = match self.pending.get(&request_id) {
            Some(request) => request,
            None => return false,
        };
        match self.current_list() {
            Some(list) => list.id == request.container_id,
            None => false,
        }
    }

    fn clear_busy(&mut self, request_id: usize) {
        if self.is_current_request(request_id) {
            if let Some(list) = self.list.as_mut() {
                list.aria_busy = "false".to_string();
            }
        }
    }

    fn render_loading(&mut self) {
        self.announce("status");
        if let Some(list) = self.list.as_mut() {
            list.text = "Loading projects...".to_string();
            list.items.clear();
            list.error_role = None;
            list.error_text.clear();
            list.action = ListAction::None;
        }
    }

    fn render_empty(&mut self) {
        self.announce("status");
        if let Some(list) = self.list.as_mut() {
            list.text = "No projects found".to_string();
            list.items.clear();
            list.error_role = None;
            list.error_text.clear();
            list.action = ListAction::None;
        }
    }

    fn render_error(&mut self, message: &str, unauthorized: bool) {
        self.announce("alert");
        if let Some(list) = self.list.as_mut() {
            list.error_role = Some("alert".to_string());
            list.error_text = message.to_string();
            list.text = message.to_string();
            list.items.clear();
            list.action = if unauthorized {
                ListAction::SignIn
            } else {
                ListAction::Retry
            };
        }
    }

    fn render_rows(&mut self, rows: &[Project]) {
        self.announce("status");
        if let Some(list) = self.list.as_mut() {
            list.items = rows.to_vec();
            list.text = rows
                .iter()
                .map(|project| format!("{} {} {}", project.id, project.name, project.status))
                .collect::<Vec<_>>()
                .join(" ");
            list.error_role = None;
            list.error_text.clear();
            list.action = ListAction::None;
        }
    }

    pub fn load_project_list(&mut self, query: &str) -> Option<usize> {
        let request_id = self.begin_request(query)?;
        self.render_loading();
        let response = self.responses.pop_front();
        if let Some(response) = response {
            self.settle(request_id, response);
        }
        Some(request_id)
    }

    fn settle(&mut self, request_id: usize, response: Response) {
        if !self.is_current_request(request_id) {
            return;
        }
        match response {
            Response::Http { status, ok, projects } => {
                if status == 401 || status == 403 {
                    self.render_error("Your session expired. Sign in to view projects.", true);
                    self.clear_busy(request_id);
                    return;
                }
                if !ok {
                    self.render_error("Failed to load projects", false);
                    self.clear_busy(request_id);
                    return;
                }
                match projects {
                    Some(rows) if !rows.is_empty() => self.render_rows(&rows),
                    _ => self.render_empty(),
                }
                self.clear_busy(request_id);
            }
            Response::NetworkError => {
                self.render_error("Error loading projects", false);
                self.clear_busy(request_id);
            }
        }
        if self.is_current_request(request_id) {
            if let Some(list) = self.list.as_mut() {
                list.aria_busy = "false".to_string();
            }
        }
    }

    pub fn resolve_request(&mut self, request_id: usize, projects: Option<Vec<Project>>) {
        self.settle(
            request_id,
            Response::Http {
                status: 200,
                ok: true,
                projects,
            },
        );
    }

    pub fn retry_click(&mut self) {
        let query = self
            .request_log
            .last()
            .and_then(|url| super::support::query_of(url).get("q").cloned())
            .unwrap_or_default();
        if self.load_project_list(&query).is_none() {
            return;
        }
    }

    pub fn close_and_reopen(&mut self) {
        let new_id = self.next_container_id;
        self.next_container_id += 1;
        self.list = Some(ListEl::new(new_id));
    }

    pub fn live_regions(&self) -> Vec<LiveRegion> {
        let mut regions = Vec::new();
        if let Some(list) = &self.list {
            let live = matches!(list.aria_live.as_str(), "polite" | "assertive");
            if live {
                regions.push(LiveRegion {
                    is_alert_child: false,
                    text: list.text.clone(),
                    role: None,
                });
            }
            if let Some(role) = &list.error_role {
                if LIVE_ROLES.contains(&role.as_str()) || list.aria_live == "assertive" {
                    regions.push(LiveRegion {
                        is_alert_child: true,
                        text: list.error_text.clone(),
                        role: Some(role.clone()),
                    });
                }
            }
        }
        regions
    }

    pub fn live_regions_containing(&self, text: &str) -> Vec<LiveRegion> {
        self.live_regions()
            .into_iter()
            .filter(|region| region.text.contains(text))
            .collect()
    }

    pub fn announced_once(&self, text: &str) -> LiveRegion {
        let live = self.live_regions_containing(text);
        assert_eq!(live.len(), 1, "exactly one live region may carry: {text}");
        live[0].clone()
    }
}
