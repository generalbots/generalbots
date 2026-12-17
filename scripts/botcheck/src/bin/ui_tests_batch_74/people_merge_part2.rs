use super::*;

impl MergePreviewApp {
    pub fn scope_line(&self) -> String {
        match &self.operation {
            Some(operation) => format!(
                "These two records are in scope: {} (kept) and {} (deleted).",
                format!("{} ({})", operation.keep.label(), operation.keep.id),
                format!("{} ({})", operation.duplicate.label(), operation.duplicate.id)
            ),
            None => String::new(),
        }
    }

    pub fn select_candidates_len(&self) -> usize {
        match &self.operation {
            Some(operation) => operation.duplicates.len(),
            None => 0,
        }
    }

    pub fn conflict_fields(&self) -> Vec<String> {
        match &self.operation {
            Some(operation) => conflicts(&operation.keep, &operation.duplicate)
                .into_iter()
                .map(|conflict| conflict.field)
                .collect(),
            None => Vec::new(),
        }
    }

    pub fn submit_disabled(&self) -> bool {
        match &self.operation {
            Some(operation) => {
                operation.busy
                    || !choices_complete(&operation.keep, &operation.duplicate, &operation.choices)
            }
            None => true,
        }
    }

    pub fn submit_text(&self) -> String {
        match &self.operation {
            Some(operation) if operation.stage == "delete" => "Retry removal".to_string(),
            _ => "Merge records".to_string(),
        }
    }

    pub fn status(&self) -> String {
        match &self.operation {
            Some(operation) => operation.status.clone(),
            None => String::new(),
        }
    }

    pub fn choose(&mut self, field: &str, value: &str) {
        let Some(operation) = self.operation.as_mut() else {
            return;
        };
        if !FIELDS.contains(&field) {
            return;
        }
        operation
            .choices
            .insert(field.to_string(), value.to_string());
    }

    pub fn joined_preview(&self) -> Option<(bool, String)> {
        let operation = self.operation.as_ref()?;
        let conflict = conflicts(&operation.keep, &operation.duplicate)
            .into_iter()
            .find(|entry| entry.field == "notes")?;
        let hidden = operation.choices.get("notes").map(|value| value.as_str()) != Some("joined");
        Some((hidden, join_notes(&conflict.left, &conflict.right)))
    }

    pub fn result_preview(&self) -> String {
        let operation = match &self.operation {
            Some(operation) => operation,
            None => return String::new(),
        };
        let mut parts = Vec::new();
        for field in FIELDS {
            let value = preview_value(field, &operation.keep, &operation.duplicate, &operation.choices);
            if !value.pending && !value.text.is_empty() {
                parts.push(value.text);
            }
        }
        parts.join(" ")
    }

    pub fn set_status(&mut self, message: &str) {
        if let Some(operation) = self.operation.as_mut() {
            operation.status = message.to_string();
        }
    }

    fn fetch_fresh(&self, id: &str) -> Result<Contact, String> {
        if self.behavior.get_fails {
            return Err("HTTP 503: unavailable".to_string());
        }
        if self.behavior.stale && id == "101" {
            if let Some(contact) = self.store.get(id) {
                let mut fresh = contact.clone();
                fresh.phone = "11099".to_string();
                fresh.updated_at = "2026-12-15T21:00:00Z".to_string();
                return Ok(fresh);
            }
        }
        match self.store.get(id) {
            Some(contact) => Ok(contact.clone()),
            None => Err("HTTP 404: missing".to_string()),
        }
    }

    fn reconcile(&mut self) -> bool {
        let (keep_id, duplicate_id, keep_revision, duplicate_revision, old_keep, duplicates) =
            match &self.operation {
                Some(operation) => (
                    operation.keep.id.clone(),
                    operation.duplicate.id.clone(),
                    operation.keep_revision.clone(),
                    operation.duplicate_revision.clone(),
                    operation.keep.clone(),
                    operation.duplicates.clone(),
                ),
                None => return false,
            };
        let fresh_keep = match self.fetch_fresh(&keep_id) {
            Ok(contact) => contact,
            Err(message) => {
                if let Some(operation) = self.operation.as_mut() {
                    operation.outcome = Some("unverified".to_string());
                }
                self.set_status(&format!(
                    "Could not verify the records before merging ({message}). No changes were made."
                ));
                return false;
            }
        };
        let fresh_duplicate = match self.fetch_fresh(&duplicate_id) {
            Ok(contact) => contact,
            Err(message) => {
                if let Some(operation) = self.operation.as_mut() {
                    operation.outcome = Some("unverified".to_string());
                }
                self.set_status(&format!(
                    "Could not verify the records before merging ({message}). No changes were made."
                ));
                return false;
            }
        };
        if revision_of(&fresh_keep) != keep_revision
            || revision_of(&fresh_duplicate) != duplicate_revision
        {
            let message = "One of these records changed. Review the updated comparison before merging again.";
            let new_duplicates: Vec<Contact> = duplicates
                .into_iter()
                .map(|contact| {
                    if contact.id == fresh_duplicate.id {
                        fresh_duplicate.clone()
                    } else {
                        contact
                    }
                })
                .collect();
            if let Some(operation) = self.operation.as_mut() {
                operation.outcome = Some("stale".to_string());
            }
            let mut fresh_keep = fresh_keep;
            if !old_keep.duplicate_ids.is_empty() && fresh_keep.duplicate_ids.is_empty() {
                fresh_keep.duplicate_ids = old_keep.duplicate_ids.clone();
            }
            self.open_preview(
                fresh_keep,
                new_duplicates,
                Some(fresh_duplicate.id.clone()),
                message,
            );
            return false;
        }
        let mut fresh_keep = fresh_keep;
        if !old_keep.duplicate_ids.is_empty() && fresh_keep.duplicate_ids.is_empty() {
            fresh_keep.duplicate_ids = old_keep.duplicate_ids.clone();
        }
        if let Some(operation) = self.operation.as_mut() {
            operation.keep_revision = revision_of(&fresh_keep);
            operation.duplicate_revision = revision_of(&fresh_duplicate);
            operation.keep = fresh_keep;
            operation.duplicate = fresh_duplicate;
        }
        true
    }

    fn close_dialog(&mut self) {
        self.dialog_open = false;
        self.operation = None;
    }

    pub fn cancel_click(&mut self) {
        if self.operation.is_some() {
            self.close_dialog();
        }
    }

    pub fn submit(&mut self) {
        let has_operation = self.operation.is_some();
        if !has_operation {
            return;
        }
        let missing = match &self.operation {
            Some(operation) => conflicts(&operation.keep, &operation.duplicate)
                .into_iter()
                .filter(|conflict| !operation.choices.contains_key(&conflict.field))
                .count(),
            None => 0,
        };
        if missing > 0 {
            self.set_status("Choose a value for every conflicting field before merging.");
            return;
        }
        if let Some(operation) = self.operation.as_mut() {
            if operation.busy {
                return;
            }
            operation.busy = true;
        }
        let stage = match &self.operation {
            Some(operation) => operation.stage.clone(),
            None => return,
        };
        if stage == "review" && !self.reconcile() {
            if let Some(operation) = self.operation.as_mut() {
                operation.busy = false;
            }
            return;
        }
        let current_stage = match &self.operation {
            Some(operation) => operation.stage.clone(),
            None => return,
        };
        if current_stage == "review" || current_stage == "put" {
            if let Some(operation) = self.operation.as_mut() {
                operation.stage = "put".to_string();
            }
            self.set_status("Saving the kept record…");
            let body = match &self.operation {
                Some(operation) => {
                    WriteBody::merged(&operation.keep, &operation.duplicate, &operation.choices)
                }
                None => return,
            };
            let keep_id = match &self.operation {
                Some(operation) => operation.keep.id.clone(),
                None => return,
            };
            self.writes.push(Write {
                method: "PUT".to_string(),
                id: keep_id.clone(),
                body: Some(body.clone()),
            });
            if self.behavior.put_fails {
                if let Some(operation) = self.operation.as_mut() {
                    operation.outcome = Some("failed".to_string());
                    operation.busy = false;
                }
                self.set_status(
                    "Could not merge the duplicate (HTTP 500: write failed).",
                );
                return;
            }
            if let Some(contact) = self.store.get_mut(&keep_id) {
                contact.first_name = body.first_name.clone();
                contact.last_name = body.last_name.clone();
                contact.email = body.email.clone();
                contact.phone = body.phone.clone();
                contact.company = body.company.clone();
                contact.title = body.job_title.clone();
                contact.notes = body.notes.clone();
                contact.tags = body.tags.clone();
                contact.updated_at = "2026-12-15T20:00:00Z".to_string();
            }
            if let Some(operation) = self.operation.as_mut() {
                operation.stage = "delete".to_string();
                operation.outcome = Some("survivor-saved".to_string());
            }
        }
        let delete_stage = match &self.operation {
            Some(operation) => operation.stage.clone(),
            None => return,
        };
        if delete_stage == "delete" {
            self.set_status("Removing the duplicate…");
            let duplicate_id = match &self.operation {
                Some(operation) => operation.duplicate.id.clone(),
                None => return,
            };
            self.writes.push(Write {
                method: "DELETE".to_string(),
                id: duplicate_id.clone(),
                body: None,
            });
            self.delete_attempts += 1;
            let fail = self.behavior.delete_fails > 0
                && self.delete_attempts == self.behavior.delete_fails;
            if fail {
                if let Some(operation) = self.operation.as_mut() {
                    operation.outcome = Some("partial".to_string());
                    operation.busy = false;
                }
                self.set_status(
                    "The kept record was saved, but the duplicate still exists. Retry removes only the duplicate.",
                );
                return;
            }
            self.store.remove(&duplicate_id);
            if let Some(operation) = self.operation.as_mut() {
                operation.stage = "done".to_string();
            }
        }
        self.finish_merged();
    }

    fn finish_merged(&mut self) {
        if let Some(operation) = self.operation.as_mut() {
            let keep_id = operation.keep.id.clone();
            let duplicate_id = operation.duplicate.id.clone();
            if let Some(contact) = self.store.get_mut(&keep_id) {
                contact.duplicate_ids.retain(|id| id != &duplicate_id);
            }
            operation.outcome = Some("merged".to_string());
        }
        self.close_dialog();
    }

    pub fn store_phone(&self, id: &str) -> Option<String> {
        self.store.get(id).map(|contact| contact.phone.clone())
    }
}
