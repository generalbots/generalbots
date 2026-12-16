//! Rust counterpart of the Slides close contract verified by
//! `botui/tests/3672_slides_save_close.test.js`.
//!
//! The Node test loads `01b_save_close.js` into a VM and drives its fetch/htmx
//! queue with a fake DOM. Here the same state machine is modelled in Rust so
//! the fixture sequence (clean flush, failed write + keep editing, title flush,
//! in-flight htmx save) can be asserted without a JS engine. The test also
//! checks that the shipped module still exposes the matching hooks.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub url: String,
    pub method: String,
    pub body_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub message: String,
    pub cancel_label: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseStep {
    /// A deck write is still in flight; close must wait for it.
    Wait,
    /// The close attempt settled to `true` (allow) or `false` (keep open).
    Closed(bool),
}

#[derive(Debug, Clone)]
pub struct SlidesCloseModel {
    pub pending_count: usize,
    pub failures: usize,
    pub not_persisted: bool,
    pub title_dirty: bool,
    pub title_value: String,
    pub title_saved_name: Option<String>,
    pub htmx_in_flight: usize,
    pub requests: Vec<Request>,
    pub prompts: Vec<Prompt>,
    pub allow_discard: bool,
    pub fail_title_save: bool,
}

impl SlidesCloseModel {
    pub fn new() -> Self {
        Self {
            pending_count: 0,
            failures: 0,
            not_persisted: false,
            title_dirty: false,
            title_value: "Deck".to_string(),
            title_saved_name: None,
            htmx_in_flight: 0,
            requests: Vec::new(),
            prompts: Vec::new(),
            allow_discard: false,
            fail_title_save: false,
        }
    }

    pub fn queue_write(&mut self, url: &str, method: &str, body_name: Option<&str>) {
        self.requests.push(Request {
            url: url.to_string(),
            method: method.to_string(),
            body_name: body_name.map(|name| name.to_string()),
        });
        self.pending_count += 1;
    }

    pub fn finish_write(&mut self, ok: bool) {
        self.pending_count = self.pending_count.saturating_sub(1);
        if ok {
            self.not_persisted = false;
        } else {
            self.failures += 1;
        }
    }

    pub fn title_input(&mut self, value: &str) {
        self.title_value = value.to_string();
        self.title_dirty = true;
    }

    fn is_slides_htmx_path(path: &str) -> bool {
        path.starts_with("/api/slides/")
    }

    pub fn htmx_before_request(&mut self, path: &str) {
        if Self::is_slides_htmx_path(path) {
            if path == "/api/slides/save" {
                self.title_dirty = false;
            }
            self.pending_count += 1;
            self.htmx_in_flight += 1;
        }
    }

    pub fn htmx_after_request(&mut self, path: &str, successful: bool) {
        if Self::is_slides_htmx_path(path) {
            self.pending_count = self.pending_count.saturating_sub(1);
            self.htmx_in_flight = self.htmx_in_flight.saturating_sub(1);
            if !successful {
                self.failures += 1;
            }
        }
    }

    pub fn pending(&self) -> usize {
        self.pending_count
    }

    pub fn has_unsaved(&self) -> bool {
        self.failures > 0
            || self.title_dirty
            || self.pending_count > 0
            || self.not_persisted
    }

    /// Port of `app.gbBeforeClose` from `01b_save_close.js`.
    ///
    /// The caller repeats `begin_close()` after `Wait` once the in-flight
    /// write settles, matching the awaited `flush()` loop in JavaScript.
    pub fn begin_close(&mut self) -> CloseStep {
        if self.pending_count > 0 || self.htmx_in_flight > 0 {
            return CloseStep::Wait;
        }

        if self.title_dirty {
            self.requests.push(Request {
                url: "/api/slides/save".to_string(),
                method: "POST".to_string(),
                body_name: Some(self.title_value.clone()),
            });
            if self.fail_title_save {
                self.failures += 1;
            } else {
                self.title_dirty = false;
                self.title_saved_name = Some(self.title_value.clone());
            }
        }

        if self.pending_count == 0
            && self.failures == 0
            && !self.title_dirty
            && !self.not_persisted
        {
            return CloseStep::Closed(true);
        }

        self.prompts.push(Prompt {
            message:
                "You have unsaved changes. Are you sure you want to discard them?".to_string(),
            cancel_label: Some("Keep open".to_string()),
        });
        if self.allow_discard {
            self.failures = 0;
            self.title_dirty = false;
            self.not_persisted = false;
            CloseStep::Closed(true)
        } else {
            CloseStep::Closed(false)
        }
    }
}

impl Default for SlidesCloseModel {
    fn default() -> Self {
        Self::new()
    }
}
