use super::*;

impl<F: FnMut(&str, &str) -> Reply> Controller<F> {
    fn apply_job(&mut self, raw: Value) -> NormalizedJob {
        let job = normalize_job(&raw);
        self.job = Some(job.clone());
        self.status = job.status.clone();
        self.error.clear();
        if is_terminal(&job.status) {
            self.stop_polling();
        } else {
            self.schedule_poll();
        }
        job
    }

    fn apply_normalized_job(&mut self, job: NormalizedJob) {
        self.job = Some(job.clone());
        self.status = job.status.clone();
        self.error.clear();
        if is_terminal(&job.status) {
            self.stop_polling();
        } else {
            self.schedule_poll();
        }
    }

    fn apply_read(&mut self, generation: u64, id: &str, answer: Reply) {
        if generation != self.generation || id != self.active_job_id {
            return;
        }
        if answer.status == 404 {
            self.status = "expired".to_string();
            self.job = None;
            self.error.clear();
            self.stop_polling();
            return;
        }
        if !answer.ok {
            self.status = "read_failed".to_string();
            self.job = None;
            self.stop_polling();
            return;
        }
        self.apply_job(answer.data);
    }

    fn read_active(&mut self) {
        let id = self.active_job_id.clone();
        if id.is_empty() {
            return;
        }
        self.generation += 1;
        let generation = self.generation;
        let url = format!("/api/vision/layout/jobs/{id}");
        let answer = (self.request)("GET", &url);
        self.apply_read(generation, &id, answer);
    }

    fn list_jobs(&mut self) -> Option<Vec<NormalizedJob>> {
        self.entries_status = "loading".to_string();
        let answer = (self.request)("GET", "/api/vision/layout/jobs");
        if !answer.ok {
            self.entries_status = "failed".to_string();
            return None;
        }
        let items = if answer.data.is_array() {
            answer.data.as_array().cloned().unwrap_or_default()
        } else {
            match answer.data.get("items").and_then(|items| items.as_array()) {
                Some(values) => values.clone(),
                None => Vec::new(),
            }
        };
        self.entries = items.iter().map(normalize_job).collect();
        self.entries_status = "ready".to_string();
        Some(self.entries.clone())
    }

    fn adopt_by_document_id(&mut self) -> bool {
        let record = match self.record.clone() {
            Some(value) => value,
            None => return false,
        };
        let document_id = truthy_string(record.get("document_id"));
        if document_id.is_empty() || !truthy_string(record.get("job_id")).is_empty() {
            return false;
        }
        let entries = match self.list_jobs() {
            Some(values) => values,
            None => return false,
        };
        let matched = match entries.iter().find(|entry| entry.document_id == document_id) {
            Some(value) => value.clone(),
            None => return false,
        };
        let mut updated = record.clone();
        updated["job_id"] = json!(matched.id);
        if truthy_string(record.get("file_name")).is_empty() {
            updated["file_name"] = json!(matched.file_name);
        }
        self.record = Some(updated.clone());
        self.write_record(&updated);
        self.active_job_id = matched.id.clone();
        self.poll_attempt = 0;
        self.apply_normalized_job(matched);
        self.read_active();
        true
    }

    fn start_submission(&mut self, prepared: &Value) {
        self.stop_polling();
        self.active_job_id.clear();
        self.job = None;
        let document_id = self.new_document_id();
        let record = json!({
            "document_id": document_id,
            "file_name": truthy_string(prepared.get("file_name")),
            "submitted_at": self.now
        });
        self.record = Some(record.clone());
        self.submitted_at = self.now;
        self.status = "submitting".to_string();
        self.write_record(&record);
        let file_name = {
            let value = truthy_string(prepared.get("file_name"));
            if value.is_empty() { "vision-document".to_string() } else { value }
        };
        let mime_type = {
            let value = truthy_string(prepared.get("mime_type"));
            if value.is_empty() { "application/octet-stream".to_string() } else { value }
        };
        let data_base64 = truthy_string(prepared.get("data_base64"));
        let options = match prepared.get("options") {
            Some(value) => value.clone(),
            None => json!({"ocr": true, "tables": true, "formulas": false, "max_pages": 20}),
        };
        let body = json!({
            "file_name": file_name,
            "mime_type": mime_type,
            "data_base64": data_base64,
            "document_id": document_id,
            "options": options
        });
        let _ = body;
        let answer = (self.request)("POST", "/api/vision/layout");
        self.pending_submit_response = Some(answer);
        self.pending_submit = true;
        if !self.hold_pending {
            self.finish_submit();
        }
    }

    pub fn finish_submit(&mut self) {
        if !self.pending_submit {
            return;
        }
        self.pending_submit = false;
        let answer = match self.pending_submit_response.take() {
            Some(value) => value,
            None => return,
        };
        let job_id = match answer.data.get("job_id").and_then(|v| v.as_str()) {
            Some(value) if !value.is_empty() => value.to_string(),
            _ => {
                self.status = "submit_failed".to_string();
                self.error = "submit_failed".to_string();
                return;
            }
        };
        if !answer.ok {
            self.status = "submit_failed".to_string();
            self.error = "submit_failed".to_string();
            return;
        }
        let mut record = match self.record.clone() {
            Some(value) => value,
            None => json!({}),
        };
        record["job_id"] = json!(job_id);
        self.record = Some(record.clone());
        self.write_record(&record);
        self.active_job_id = job_id;
        self.status = "queued".to_string();
        self.read_active();
    }

    pub fn submit(&mut self, prepared: &Value) {
        if self.pending_submit {
            return;
        }
        let needs_adopt = match self.record.as_ref() {
            Some(record) => {
                !truthy_string(record.get("document_id")).is_empty()
                    && truthy_string(record.get("job_id")).is_empty()
            }
            None => false,
        };
        if needs_adopt && self.adopt_by_document_id() {
            return;
        }
        self.start_submission(prepared);
    }

    pub fn resume(&mut self) {
        let record = self.read_record().or_else(|| self.record.clone());
        self.record = record.clone();
        let record = match record {
            Some(value) => value,
            None => return,
        };
        let job_id = truthy_string(record.get("job_id"));
        if !job_id.is_empty() {
            self.reattach(&job_id);
            return;
        }
        let document_id = truthy_string(record.get("document_id"));
        if !document_id.is_empty() {
            self.submitted_at = match number_f64(record.get("submitted_at")) {
                Some(value) => value as i64,
                None => 0,
            };
            self.status = "waiting".to_string();
            let adopted = self.adopt_by_document_id();
            if !adopted
                && self.submitted_at > 0
                && self.now - self.submitted_at > INTENT_TTL_MS
            {
                self.status = "expired".to_string();
            }
        }
    }

    pub fn reattach(&mut self, job_id: &str) {
        let id = job_id.trim().to_string();
        if !is_valid_job_id(&id) {
            self.status = "invalid_id".to_string();
            self.error = "invalid_id".to_string();
            return;
        }
        self.stop_polling();
        self.active_job_id = id.clone();
        self.job = None;
        self.status = "queued".to_string();
        self.error.clear();
        self.poll_attempt = 0;
        let mut record = match self.record.clone() {
            Some(value) => value,
            None => json!({}),
        };
        record["job_id"] = json!(id);
        let submitted = truthy_string(record.get("submitted_at"));
        if submitted.is_empty() || submitted == "0" {
            record["submitted_at"] = json!(self.now);
        }
        self.record = Some(record.clone());
        self.write_record(&record);
        self.read_active();
    }

    pub fn reattach_pending(&mut self, job_id: &str) -> (u64, String) {
        let id = job_id.trim().to_string();
        if !is_valid_job_id(&id) {
            self.status = "invalid_id".to_string();
            self.error = "invalid_id".to_string();
            return (self.generation, String::new());
        }
        self.stop_polling();
        self.active_job_id = id.clone();
        self.job = None;
        self.status = "queued".to_string();
        self.error.clear();
        self.poll_attempt = 0;
        let mut record = match self.record.clone() {
            Some(value) => value,
            None => json!({}),
        };
        record["job_id"] = json!(id);
        let submitted = truthy_string(record.get("submitted_at"));
        if submitted.is_empty() || submitted == "0" {
            record["submitted_at"] = json!(self.now);
        }
        self.record = Some(record.clone());
        self.write_record(&record);
        self.generation += 1;
        (self.generation, id)
    }

    pub fn resolve_pending(&mut self, pending: (u64, String), answer: Reply) {
        self.apply_read(pending.0, &pending.1, answer);
    }

    pub fn refresh(&mut self) {
        self.read_active();
    }

    pub fn retry_status(&mut self) {
        if self.active_job_id.is_empty() {
            let needs_adopt = match self.record.as_ref() {
                Some(record) => {
                    !truthy_string(record.get("document_id")).is_empty()
                        && truthy_string(record.get("job_id")).is_empty()
                }
                None => false,
            };
            if needs_adopt {
                self.status = "waiting".to_string();
                self.adopt_by_document_id();
            }
            return;
        }
        self.poll_attempt = 0;
        self.status = "queued".to_string();
        self.read_active();
    }

    pub fn new_scan(&mut self) {
        self.stop_polling();
        self.clear_record();
        self.active_job_id.clear();
        self.job = None;
        self.record = None;
        self.status = "idle".to_string();
        self.error.clear();
        self.submitted_at = 0;
        self.poll_attempt = 0;
        self.generation += 1;
    }

    pub fn on_visible(&mut self) {
        if self.hidden {
            self.stop_polling();
            return;
        }
        let needs_adopt = match self.record.as_ref() {
            Some(record) => {
                (self.status == "waiting" || self.status == "submit_unknown")
                    && !truthy_string(record.get("document_id")).is_empty()
                    && truthy_string(record.get("job_id")).is_empty()
            }
            None => false,
        };
        if needs_adopt {
            self.adopt_by_document_id();
            return;
        }
        if !self.active_job_id.is_empty()
            && !is_terminal(&self.status)
            && self.status != "expired"
            && self.status != "read_failed"
        {
            self.poll_attempt = 0;
            self.read_active();
        }
    }
}
