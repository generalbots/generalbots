use crate::support::{suite, Checks};
use serde_json::{json, Value};

#[derive(Clone, Debug)]
struct Job {
    id: String,
    provider: String,
    direction: String,
    status: String,
    progress: f64,
}

impl Job {
    fn new(id: &str, status: &str) -> Self {
        Self {
            id: id.to_string(),
            provider: "gdrive".to_string(),
            direction: "import".to_string(),
            status: status.to_string(),
            progress: 40.0,
        }
    }
}

#[derive(Clone)]
struct PendingJobRequest {
    url: String,
    origin_id: String,
    selection_generation: usize,
    audit_request: usize,
    is_audit: bool,
}

struct JobsModel {
    items: Vec<Job>,
    selected_id: String,
    selection_generation: usize,
    detail: Option<Job>,
    action_busy: bool,
    notice: String,
    notice_error: bool,
    audit: Vec<Value>,
    audit_status: String,
    audit_request: usize,
    load_detail_calls: Vec<String>,
    load_list_calls: usize,
    render_detail_calls: usize,
    render_notice_calls: usize,
    pending: Vec<PendingJobRequest>,
}

impl JobsModel {
    fn new() -> Self {
        Self {
            items: Vec::new(),
            selected_id: String::new(),
            selection_generation: 0,
            detail: None,
            action_busy: false,
            notice: String::new(),
            notice_error: false,
            audit: Vec::new(),
            audit_status: "idle".to_string(),
            audit_request: 0,
            load_detail_calls: Vec::new(),
            load_list_calls: 0,
            render_detail_calls: 0,
            render_notice_calls: 0,
            pending: Vec::new(),
        }
    }

    fn active_job(&self) -> Self {
        let mut model = Self::new();
        model.items = vec![
            Job::new("job-a", "running"),
            Job::new("job-b", "paused"),
        ];
        model.selected_id = "job-a".to_string();
        model.selection_generation = 1;
        model.detail = Some(Job::new("job-a", "running"));
        model
    }

    fn control_url(id: &str, action: &str) -> String {
        format!("/api/external-drives/transfers/{id}/{action}")
    }

    fn open_detail(&mut self, id: &str) {
        if id.is_empty() {
            return;
        }
        self.selected_id = id.to_string();
        self.selection_generation += 1;
        self.audit_request += 1;
        self.detail = None;
        self.audit.clear();
        self.audit_status = "idle".to_string();
        self.load_detail_calls.push(id.to_string());
    }

    fn control(&mut self, action: &str) -> Option<usize> {
        let job = match &self.detail {
            Some(value) => value.clone(),
            None => return None,
        };
        if self.action_busy {
            return None;
        }
        let origin_id = job.id.clone();
        let origin_selection = self.selection_generation;
        self.action_busy = true;
        self.notice = "Updating the job…".to_string();
        self.notice_error = false;
        self.render_notice_calls += 1;
        let url = Self::control_url(&origin_id, action);
        self.pending.push(PendingJobRequest {
            url,
            origin_id,
            selection_generation: origin_selection,
            audit_request: 0,
            is_audit: false,
        });
        let index = self.pending.len() - 1;
        Some(index)
    }

    fn resolve_control(&mut self, index: usize, updated: Job) {
        let pending = match self.pending.get(index) {
            Some(value) => value.clone(),
            None => return,
        };
        let origin_id = pending.origin_id;
        let origin_selection = pending.selection_generation;
        let status = updated.status.clone();
        let progress = updated.progress;
        if let Some(item) = self.items.iter_mut().find(|item| item.id == origin_id) {
            item.status = status;
            item.progress = progress;
        }
        let still_selected = self.selected_id == origin_id
            && self.selection_generation == origin_selection
            && self
                .detail
                .as_ref()
                .map(|job| job.id == origin_id)
                == Some(true);
        if still_selected {
            self.detail = Some(updated);
        }
        self.audit.push(json!({
            "action": format!("integrations.jobs.control_{}", pending.url),
            "job": origin_id,
        }));
        self.notice = format!("Job {origin_id} is now {status}.");
        self.notice_error = false;
        self.action_busy = false;
        self.render_detail_calls += 1;
        self.load_list_calls += 1;
        if still_selected {
            self.load_detail_calls.push(origin_id);
        }
    }

    fn load_audit(&mut self) -> Option<usize> {
        let job = match &self.detail {
            Some(value) => value.clone(),
            None => return None,
        };
        let id = job.id;
        self.audit_request += 1;
        let request_id = self.audit_request;
        let selection_generation = self.selection_generation;
        self.audit_status = "loading".to_string();
        self.render_detail_calls += 1;
        let url = Self::control_url(&id, "audit");
        self.pending.push(PendingJobRequest {
            url,
            origin_id: id,
            selection_generation,
            audit_request: request_id,
            is_audit: true,
        });
        Some(self.pending.len() - 1)
    }

    fn resolve_audit(&mut self, index: usize, events: Vec<Value>) {
        let pending = match self.pending.get(index) {
            Some(value) => value.clone(),
            None => return,
        };
        let is_current = pending.audit_request == self.audit_request
            && self.selected_id == pending.origin_id
            && self
                .detail
                .as_ref()
                .map(|job| job.id == pending.origin_id)
                == Some(true)
            && self.selection_generation == pending.selection_generation;
        if !is_current {
            return;
        }
        self.audit = events;
        self.audit_status = "ready".to_string();
        self.render_detail_calls += 1;
    }

    fn pending_url(&self, index: usize) -> String {
        match self.pending.get(index) {
            Some(value) => value.url.clone(),
            None => String::new(),
        }
    }
}

fn check_selection(checks: &mut Checks) {
    let mut run = JobsModel::active_job();
    let resume = match run.control("resume") {
        Some(index) => index,
        None => {
            checks.check(false, "resume request is created");
            return;
        }
    };
    checks.check(run.pending.len() == 1, "resume request is in flight");
    checks.check(
        run.pending_url(resume).contains("/transfers/job-a/resume"),
        "resume targets job A",
    );
    run.open_detail("job-b");
    run.detail = Some(Job::new("job-b", "paused"));
    run.resolve_control(resume, Job::new("job-a", "resumed"));
    checks.check(
        run.detail.as_ref().map(|job| job.id.as_str()) == Some("job-b"),
        "job B stays open after job A resume completes",
    );
    checks.check(
        !run.load_detail_calls.iter().any(|id| id == "job-a"),
        "job A detail is not reloaded over job B",
    );
    let list_a = run.items.iter().find(|item| item.id == "job-a");
    checks.check(
        list_a.map(|item| item.status.as_str()) == Some("resumed"),
        "job A list row records new status",
    );

    let mut audit_run = JobsModel::active_job();
    let audit = match audit_run.load_audit() {
        Some(index) => index,
        None => {
            checks.check(false, "audit request is created");
            return;
        }
    };
    checks.check(audit_run.pending.len() == 1, "audit request is in flight");
    checks.check(
        audit_run.pending_url(audit).contains("/transfers/job-a/audit"),
        "audit targets job A",
    );
    audit_run.open_detail("job-b");
    audit_run.detail = Some(Job::new("job-b", "paused"));
    audit_run.resolve_audit(audit, vec![json!({"id": "event-a"})]);
    checks.check(
        audit_run.detail.as_ref().map(|job| job.id.as_str()) == Some("job-b"),
        "job B stays open after job A audit reply",
    );
    checks.check(
        audit_run.audit.is_empty(),
        "job A audit events are not shown under job B",
    );
    checks.check(
        audit_run.audit_status == "idle",
        "job B audit stays idle",
    );
}

#[test]
fn integrations_job_selection_4095() {
    let mut checks = Checks::new();
    check_selection(&mut checks);
    let state_js = suite("integrations/modules/11_jobs_state.js");
    let detail_js = suite("integrations/modules/11c_jobs_detail.js");
    let actions_js = suite("integrations/modules/11d_jobs_actions.js");
    checks.contains(&state_js, "selectionGeneration", "jobs state tracks selection generation");
    checks.contains(&detail_js, "selectionGeneration += 1", "opening detail bumps generation");
    checks.contains(&actions_js, "originSelection", "control captures origin selection");
    checks.contains(&actions_js, "stillSelected", "control checks selection before applying");
    checks.contains(&actions_js, "auditRequest", "audit captures request generation");
    checks.contains(&actions_js, "isCurrent", "audit reply checks selection");
    checks.finish("4095_integrations_job_selection");
}
