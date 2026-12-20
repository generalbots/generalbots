use serde_json::{json, Value};

#[derive(Clone, Debug)]
pub struct Project {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Destination {
    pub project_id: String,
    pub project_name: String,
    pub kind: String,
    pub env: String,
    pub run_id: Option<String>,
    pub release: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Opening {
    pub bot: String,
    pub bot_env: String,
}

#[derive(Clone, Debug)]
pub struct Popup {
    pub href: String,
    pub closed: bool,
}

#[derive(Clone, Debug)]
pub struct Pending {
    pub run_id: String,
    pub destination: Destination,
}

#[derive(Clone, Debug)]
pub enum DeployRequestKind {
    StartRun { destination: Destination },
    Poll {
        run_id: String,
        destination: Destination,
    },
    Promote {
        destination: Destination,
        run_id: String,
    },
    Preview {
        destination: Destination,
        run_id: String,
        popup_index: usize,
    },
}

#[derive(Clone, Debug)]
pub struct DeployRequest {
    pub endpoint: String,
    pub method: String,
    pub body: Option<Value>,
    pub kind: DeployRequestKind,
    pub consumed: bool,
}

pub struct DeployModel {
    pub state_projects: Vec<Project>,
    pub state_project_id: Option<String>,
    pub state_project_name: String,
    pub state_env: String,
    pub current_project_kind: String,
    pub grid_html: String,
    pub requests: Vec<DeployRequest>,
    pub openings: Vec<Opening>,
    pub popups: Vec<Popup>,
    pub last_run: Option<Pending>,
    pub pending_deployment: Option<Pending>,
    pub pending_promotion: Option<Pending>,
}

pub(crate) fn text_at(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
}

impl DeployModel {
    pub fn new() -> Self {
        Self {
            state_projects: Vec::new(),
            state_project_id: None,
            state_project_name: String::new(),
            state_env: "production".to_string(),
            current_project_kind: "bot".to_string(),
            grid_html: String::new(),
            requests: Vec::new(),
            openings: Vec::new(),
            popups: Vec::new(),
            last_run: None,
            pending_deployment: None,
            pending_promotion: None,
        }
    }

    pub fn setup(&mut self, projects: Vec<Project>, current_id: &str, kind: &str) {
        self.state_projects = projects;
        self.state_project_id = Some(current_id.to_string());
        self.state_project_name.clear();
        self.current_project_kind = kind.to_string();
    }

    pub fn take(&mut self, part: &str, method: Option<&str>) -> Option<usize> {
        let mut found = None;
        for (index, request) in self.requests.iter_mut().enumerate() {
            let method_matches = match method {
                Some(expected) => request.method == expected,
                None => true,
            };
            if !request.consumed
                && request.endpoint.contains(part)
                && method_matches
            {
                request.consumed = true;
                found = Some(index);
                break;
            }
        }
        found
    }

    pub fn deploy_pipeline(&mut self) {
        let project_id = match &self.state_project_id {
            Some(id) if !id.is_empty() => id.clone(),
            _ => return,
        };
        let proj_name = match self
            .state_projects
            .iter()
            .find(|project| project.id == project_id)
        {
            Some(project) => project.name.clone(),
            None => {
                if self.state_project_name.is_empty() {
                    "project".to_string()
                } else {
                    self.state_project_name.clone()
                }
            }
        };
        self.state_project_name = proj_name.clone();
        let destination = Destination {
            project_id: project_id.clone(),
            project_name: proj_name.clone(),
            kind: if self.current_project_kind == "bot" {
                "bot".to_string()
            } else {
                "app".to_string()
            },
            env: self.state_env.clone(),
            run_id: None,
            release: None,
        };
        self.grid_html = "<div class=\"vibe-empty\" role=\"status\" aria-live=\"polite\">Launching deploy pipeline (fully automated)...</div>".to_string();
        let body = json!({
            "intent": format!("Deploy {proj_name}"),
            "use_case": "software_development",
            "pipeline_mode": "deploy",
            "auto_approve": false,
            "project_id": project_id,
            "project_name": proj_name
        });
        self.requests.push(DeployRequest {
            endpoint: "/api/vibe/run".to_string(),
            method: "POST".to_string(),
            body: Some(body),
            kind: DeployRequestKind::StartRun { destination },
            consumed: false,
        });
    }

    pub fn wait_deploy_finished(
        &mut self,
        run_id: &str,
        attempt: u32,
        destination: Option<Destination>,
    ) {
        if run_id.is_empty() {
            self.grid_html = "Deploy stopped: the run reference is missing. Review the Run Dock.".to_string();
            return;
        }
        let destination = match destination {
            Some(destination) if !destination.project_id.is_empty() => destination,
            _ => {
                self.grid_html = format!(
                    "Deploy run #{run_id} has no stored destination — review the run before promoting anything."
                );
                return;
            }
        };
        if attempt > 120 {
            self.pending_deployment = Some(Pending {
                run_id: run_id.to_string(),
                destination: destination.clone(),
            });
            self.grid_html = format!(
                "Deploy run #{run_id} for <b>{}</b> is still running — monitoring timed out. Resume without repeating completed steps. <button type=\"button\" class=\"vibe-btn\" id=\"vibeDeployResume\">Resume monitoring</button>",
                destination.project_name
            );
            return;
        }
        self.requests.push(DeployRequest {
            endpoint: format!("/api/vibe/run/{run_id}"),
            method: "GET".to_string(),
            body: None,
            kind: DeployRequestKind::Poll {
                run_id: run_id.to_string(),
                destination,
            },
            consumed: false,
        });
    }

    pub fn promote_bot_prod(&mut self, destination: &Destination, run_id: &str) {
        if destination.project_id.is_empty() {
            self.grid_html = "Promotion needs the completed run's project destination. Review the Run Dock.".to_string();
            return;
        }
        let reference = if !run_id.is_empty() {
            run_id.to_string()
        } else {
            match &destination.run_id {
                Some(value) => value.clone(),
                None => String::new(),
            }
        };
        self.requests.push(DeployRequest {
            endpoint: format!(
                "/api/vibe/projects/{}/bot/deploy-prod",
                destination.project_id
            ),
            method: "POST".to_string(),
            body: None,
            kind: DeployRequestKind::Promote {
                destination: destination.clone(),
                run_id: reference,
            },
            consumed: false,
        });
    }

    pub fn retry_promotion(&mut self) {
        let pending = match self.pending_promotion.take() {
            Some(pending) => pending,
            None => return,
        };
        self.promote_bot_prod(&pending.destination, &pending.run_id);
    }

    pub fn open_app_tab(
        &mut self,
        env_name: &str,
        destination: &Destination,
        run_id: &str,
    ) {
        if destination.project_id.is_empty() {
            self.grid_html = "Deploy completed, but the run has no stored project destination. Review the Run Dock.".to_string();
            return;
        }
        let reference = if !run_id.is_empty() {
            run_id.to_string()
        } else {
            match &destination.run_id {
                Some(value) => value.clone(),
                None => String::new(),
            }
        };
        let popup_index = self.popups.len();
        self.popups.push(Popup {
            href: String::new(),
            closed: false,
        });
        self.requests.push(DeployRequest {
            endpoint: format!(
                "/api/vibe/projects/{}/preview?env={}",
                destination.project_id, env_name
            ),
            method: "GET".to_string(),
            body: None,
            kind: DeployRequestKind::Preview {
                destination: destination.clone(),
                run_id: reference,
                popup_index,
            },
            consumed: false,
        });
    }

    pub fn resume_deployment(&mut self) {
        let pending = match self.pending_deployment.take() {
            Some(pending) => pending,
            None => match self.last_run.take() {
                Some(pending) => pending,
                None => return,
            },
        };
        self.wait_deploy_finished(&pending.run_id, 0, Some(pending.destination));
    }
}
