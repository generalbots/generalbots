//! Port of `issue_3961_video_check_job_status_offline.js`.
//!
//! Reproduces the accepted-job flow of `video/modules/10_image_to_video.js`
//! with a Rust state machine and pins the shipped source contracts.

use super::common::{read_text, Checks};
use std::path::Path;

pub struct VideoJobModel {
    posts: usize,
    reads: Vec<String>,
    templates: usize,
    selected: Option<String>,
    submit_disabled: bool,
    check_status_disabled: bool,
    status_text: String,
    job_id: String,
    has_image: bool,
}

impl VideoJobModel {
    pub fn new() -> Self {
        Self {
            posts: 0,
            reads: Vec::new(),
            templates: 1,
            selected: None,
            submit_disabled: true,
            check_status_disabled: true,
            status_text: String::new(),
            job_id: String::new(),
            has_image: false,
        }
    }

    pub fn template_count(&self) -> usize {
        self.templates
    }

    pub fn submit_disabled(&self) -> bool {
        self.submit_disabled
    }

    pub fn check_status_disabled(&self) -> bool {
        self.check_status_disabled
    }

    pub fn status_text(&self) -> &str {
        &self.status_text
    }

    pub fn posts(&self) -> usize {
        self.posts
    }

    pub fn reads(&self) -> &[String] {
        &self.reads
    }

    fn update_submit_state(&mut self, request_pending: bool) {
        self.submit_disabled = request_pending || self.selected.is_none();
    }

    fn set_busy(&mut self, busy: bool) {
        self.update_submit_state(busy);
        self.check_status_disabled = busy || self.job_id.is_empty();
    }

    pub fn click_template(&mut self) {
        self.selected = Some("template-1".to_string());
        self.status_text = "Selected template: Pan".to_string();
        self.update_submit_state(false);
    }

    pub fn attach_image(&mut self) {
        self.has_image = true;
    }

    fn poll(&mut self, export_id: &str) -> bool {
        if export_id.is_empty() || export_id != self.job_id {
            return true;
        }
        self.reads
            .push(format!("/api/video/image-to-video/{export_id}"));
        self.status_text = "Generating the clip…".to_string();
        false
    }

    pub fn submit(&mut self) {
        if self.selected.is_none() || !self.has_image {
            return;
        }
        self.set_busy(true);
        self.status_text = "Generating the clip…".to_string();
        self.posts += 1;
        self.job_id = "job-1".to_string();
        self.check_status_disabled = true;
        let mut done = false;
        for _attempt in 0..40 {
            if done {
                break;
            }
            done = self.poll("job-1");
        }
        if !done {
            self.status_text =
                "The clip is still rendering. Use Check status to read it again.".to_string();
        }
        self.set_busy(false);
    }

    pub fn click_check_status(&mut self) {
        if self.job_id.is_empty() || self.check_status_disabled {
            return;
        }
        self.set_busy(true);
        let job_id = self.job_id.clone();
        self.poll(&job_id);
        self.set_busy(false);
    }
}

pub fn run(root: &Path, checks: &mut Checks) {
    let source = read_text(root, "botui/ui/suite/video/modules/10_image_to_video.js");
    for (needle, label) in [
        (
            "for (let attempt = 0; attempt < 40 && !done; attempt += 1)",
            "the accepted job polls for the bounded 40-read window",
        ),
        (
            "done = await poll(exportId);",
            "each poll reads the accepted job",
        ),
        (
            "The clip is still rendering. Use Check status to read it again.",
            "the UI keeps the job and points at Check status",
        ),
        (
            "async function checkCurrentJob()",
            "Check status has its own job-read flow",
        ),
        (
            "await poll(job.id);",
            "Check status reads the accepted job id",
        ),
        (
            "checkStatus.addEventListener(\"click\", checkCurrentJob);",
            "the Check status button is wired to the read flow",
        ),
        (
            "fetch(\"/api/video/image-to-video\", {",
            "creation posts to the image-to-video route",
        ),
    ] {
        checks.contains_in(&source, needle, label);
    }

    let mut model = VideoJobModel::new();
    checks.check(
        model.template_count() == 1,
        "the template card loaded",
    );
    model.click_template();
    checks.check(
        !model.submit_disabled(),
        "choosing a template enables submit",
    );
    model.attach_image();
    model.submit();

    checks.check(
        model.posts() == 1,
        format!(
            "one creation request was accepted (got {})",
            model.posts()
        ),
    );
    checks.check(
        model.reads().len() == 40,
        format!(
            "the first window performed 40 status reads (got {})",
            model.reads().len()
        ),
    );
    checks.check(
        model.status_text().contains("still rendering"),
        format!(
            "the UI says the clip is still rendering: {}",
            model.status_text()
        ),
    );
    checks.check(
        !model.check_status_disabled(),
        "Check status is enabled for the accepted job",
    );

    model.click_check_status();
    checks.check(
        model.posts() == 1,
        "Check status sent no second creation POST",
    );
    checks.check(
        model.reads().len() == 41,
        format!(
            "Check status read the existing job once (got {} reads)",
            model.reads().len()
        ),
    );
    checks.check(
        model
            .reads()
            .get(40)
            .map(|url| url.contains("/job-1"))
            == Some(true),
        "the read targets the accepted export id",
    );
}
