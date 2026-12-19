use super::support::{require_text, suite};

#[test]
fn edge_4095_job_selection_ignores_stale_resume_and_audit() {
    let state_src = suite("integrations/modules/11_jobs_state.js");
    let detail_src = suite("integrations/modules/11c_jobs_detail.js");
    let actions_src = suite("integrations/modules/11d_jobs_actions.js");
    require_text(&state_src, "selectionGeneration: 0", "selection generation state");
    require_text(&state_src, "auditStatus: \"idle\"", "audit status starts idle");
    require_text(&detail_src, "jobs.selectionGeneration += 1", "opening detail advances generation");
    require_text(&detail_src, "jobs.auditStatus = \"idle\"", "opening detail resets audit");
    require_text(&actions_src, "originSelection", "resume captures origin selection");
    require_text(&actions_src, "jobs.selectionGeneration === originSelection", "resume checks selection generation");
    require_text(&actions_src, "jobs.selectionGeneration === selectionGeneration", "audit checks selection generation");
    require_text(&actions_src, "/transfers/", "transfer endpoint used");
    require_text(&actions_src, "jobsControlUrl(id, \"audit\")", "audit endpoint used");

    #[derive(Clone)]
    struct Job {
        id: String,
        status: String,
    }
    struct Model {
        items: Vec<Job>,
        selected: Option<String>,
        detail: Option<Job>,
        generation: u64,
        audit: Vec<String>,
        audit_status: String,
        detail_loads: Vec<String>,
    }
    impl Model {
        fn open_detail(&mut self, id: &str) {
            self.selected = Some(id.to_string());
            self.generation += 1;
            self.detail = self.items.iter().find(|j| j.id == id).cloned();
            self.audit.clear();
            self.audit_status = "idle".to_string();
            self.detail_loads.push(id.to_string());
        }
        fn resume(&mut self, id: &str, origin_generation: u64, reply: Job) -> bool {
            if let Some(row) = self.items.iter_mut().find(|j| j.id == id) {
                row.status = reply.status;
            }
            self.selected.as_deref() == Some(id) && self.generation == origin_generation
        }
        fn audit_reply(&mut self, id: &str, generation: u64, events: Vec<String>) -> bool {
            if self.detail.as_ref().map(|j| j.id.as_str()) == Some(id)
                && self.generation == generation
            {
                self.audit = events;
                self.audit_status = "ready".to_string();
                return true;
            }
            false
        }
    }

    let mut model = Model {
        items: vec![
            Job { id: "job-a".to_string(), status: "running".to_string() },
            Job { id: "job-b".to_string(), status: "paused".to_string() },
        ],
        selected: Some("job-a".to_string()),
        detail: Some(Job { id: "job-a".to_string(), status: "running".to_string() }),
        generation: 1,
        audit: Vec::new(),
        audit_status: "idle".to_string(),
        detail_loads: Vec::new(),
    };
    let resume_generation = model.generation;
    let resume_id = model.selected.clone();
    model.open_detail("job-b");
    let applied = model.resume(
        resume_id.as_deref().unwrap_or(""),
        resume_generation,
        Job { id: "job-a".to_string(), status: "resumed".to_string() },
    );
    assert!(!applied);
    assert_eq!(model.detail.as_ref().map(|j| j.id.as_str()), Some("job-b"));
    assert_eq!(model.items.iter().find(|j| j.id == "job-a").map(|j| j.status.as_str()), Some("resumed"));
    assert!(!model.detail_loads.iter().any(|id| id == "job-a"));

    let mut audit_model = Model {
        items: vec![
            Job { id: "job-a".to_string(), status: "running".to_string() },
            Job { id: "job-b".to_string(), status: "paused".to_string() },
        ],
        selected: Some("job-a".to_string()),
        detail: Some(Job { id: "job-a".to_string(), status: "running".to_string() }),
        generation: 1,
        audit: Vec::new(),
        audit_status: "idle".to_string(),
        detail_loads: Vec::new(),
    };
    let audit_generation = audit_model.generation;
    audit_model.open_detail("job-b");
    assert!(!audit_model.audit_reply("job-a", audit_generation, vec!["event-a".to_string()]));
    assert_eq!(audit_model.detail.as_ref().map(|j| j.id.as_str()), Some("job-b"));
    assert!(audit_model.audit.is_empty());
    assert_eq!(audit_model.audit_status, "idle");
}

