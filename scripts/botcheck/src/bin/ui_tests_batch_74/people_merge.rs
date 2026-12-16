use std::collections::HashMap;

pub const FIELDS: [&str; 7] = [
    "firstName",
    "lastName",
    "email",
    "phone",
    "company",
    "title",
    "notes",
];

#[derive(Clone, Debug)]
pub struct Contact {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub company: String,
    pub title: String,
    pub notes: String,
    pub tags: Vec<String>,
    pub updated_at: String,
    pub duplicate_ids: Vec<String>,
}

impl Contact {
    fn new(
        id: &str,
        phone: &str,
        notes: &str,
        tags: &[&str],
        updated_at: &str,
    ) -> Self {
        Self {
            id: id.to_string(),
            first_name: "Ana".to_string(),
            last_name: "Lago".to_string(),
            email: "ana@example.invalid".to_string(),
            phone: phone.to_string(),
            company: "Acme".to_string(),
            title: "Analyst".to_string(),
            notes: notes.to_string(),
            tags: tags.iter().map(|tag| tag.to_string()).collect(),
            updated_at: updated_at.to_string(),
            duplicate_ids: Vec::new(),
        }
    }

    fn field_value(&self, field: &str) -> String {
        let value = match field {
            "firstName" => &self.first_name,
            "lastName" => &self.last_name,
            "email" => &self.email,
            "phone" => &self.phone,
            "company" => &self.company,
            "title" => &self.title,
            "notes" => &self.notes,
            _ => "",
        };
        value.trim().to_string()
    }

    pub fn label(&self) -> String {
        let name = format!("{} {}", self.first_name, self.last_name)
            .trim()
            .to_string();
        if !name.is_empty() {
            name
        } else if !self.email.is_empty() {
            self.email.clone()
        } else {
            self.id.clone()
        }
    }
}

#[derive(Clone, Debug)]
pub struct Conflict {
    pub field: String,
    pub left: String,
    pub right: String,
}

fn normalized(value: &str) -> String {
    value
        .trim()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn digits(value: &str) -> String {
    value.chars().filter(|ch| ch.is_ascii_digit()).collect()
}

fn equivalent(field: &str, left: &str, right: &str) -> bool {
    if field == "phone" {
        digits(left) == digits(right)
    } else {
        normalized(left) == normalized(right)
    }
}

pub fn tags_of(contact: &Contact) -> Vec<String> {
    contact
        .tags
        .iter()
        .map(|tag| tag.trim().to_string())
        .filter(|tag| !tag.is_empty())
        .collect()
}

pub fn union_tags(left: &Contact, right: &Contact) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in tags_of(left).into_iter().chain(tags_of(right)) {
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    tags
}

pub fn join_notes(left: &str, right: &str) -> String {
    let first = left.trim();
    let second = right.trim();
    if first.is_empty() {
        return second.to_string();
    }
    if second.is_empty() {
        return first.to_string();
    }
    if normalized(first) == normalized(second) {
        return first.to_string();
    }
    format!("{first}\n\n{second}")
}

pub fn conflicts(keep: &Contact, duplicate: &Contact) -> Vec<Conflict> {
    let mut result = Vec::new();
    for field in FIELDS {
        let left = keep.field_value(field);
        let right = duplicate.field_value(field);
        if !left.is_empty() && !right.is_empty() && !equivalent(field, &left, &right) {
            result.push(Conflict {
                field: field.to_string(),
                left,
                right,
            });
        }
    }
    result
}

pub fn choices_complete(
    keep: &Contact,
    duplicate: &Contact,
    choices: &HashMap<String, String>,
) -> bool {
    conflicts(keep, duplicate)
        .iter()
        .all(|conflict| choices.contains_key(&conflict.field))
}

#[derive(Clone, Debug)]
pub struct PreviewValue {
    pub text: String,
    pub pending: bool,
}

pub fn preview_value(
    field: &str,
    keep: &Contact,
    duplicate: &Contact,
    choices: &HashMap<String, String>,
) -> PreviewValue {
    let left = keep.field_value(field);
    let right = duplicate.field_value(field);
    if !left.is_empty() && !right.is_empty() && !equivalent(field, &left, &right) {
        let choice = choices.get(field).map(|value| value.as_str());
        if choice == Some("deleted") {
            return PreviewValue {
                text: right,
                pending: false,
            };
        }
        if choice == Some("joined") && field == "notes" {
            return PreviewValue {
                text: join_notes(&left, &right),
                pending: false,
            };
        }
        if choice == Some("kept") {
            return PreviewValue {
                text: left,
                pending: false,
            };
        }
        return PreviewValue {
            text: String::new(),
            pending: true,
        };
    }
    PreviewValue {
        text: if left.is_empty() { right } else { left },
        pending: false,
    }
}

pub fn revision_of(contact: &Contact) -> String {
    if !contact.updated_at.trim().is_empty() {
        return contact.updated_at.trim().to_string();
    }
    let fields: Vec<String> = FIELDS
        .iter()
        .map(|field| contact.field_value(field))
        .collect();
    format!("{:?}|{:?}", contact.id, fields)
}

#[derive(Clone, Debug)]
pub struct WriteBody {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub company: String,
    pub job_title: String,
    pub notes: String,
    pub tags: Vec<String>,
}

impl WriteBody {
    fn merged(keep: &Contact, duplicate: &Contact, choices: &HashMap<String, String>) -> Self {
        let mut values: HashMap<String, String> = HashMap::new();
        for field in FIELDS {
            let value = preview_value(field, keep, duplicate, choices);
            let text = if value.pending {
                keep.field_value(field)
            } else {
                value.text
            };
            values.insert(field.to_string(), text);
        }
        Self {
            first_name: values.get("firstName").cloned().map_or(String::new(), |value| value),
            last_name: values.get("lastName").cloned().map_or(String::new(), |value| value),
            email: values.get("email").cloned().map_or(String::new(), |value| value),
            phone: values.get("phone").cloned().map_or(String::new(), |value| value),
            company: values.get("company").cloned().map_or(String::new(), |value| value),
            job_title: values.get("title").cloned().map_or(String::new(), |value| value),
            notes: values.get("notes").cloned().map_or(String::new(), |value| value),
            tags: union_tags(keep, duplicate),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Write {
    pub method: String,
    pub id: String,
    pub body: Option<WriteBody>,
}

#[derive(Clone, Debug, Default)]
pub struct Behavior {
    pub stale: bool,
    pub put_fails: bool,
    pub delete_fails: u32,
    pub get_fails: bool,
}

#[derive(Clone, Debug)]
pub struct Operation {
    pub keep: Contact,
    pub duplicate: Contact,
    pub duplicates: Vec<Contact>,
    pub keep_revision: String,
    pub duplicate_revision: String,
    pub choices: HashMap<String, String>,
    pub stage: String,
    pub outcome: Option<String>,
    pub status: String,
    pub busy: bool,
}

pub struct MergePreviewApp {
    store: HashMap<String, Contact>,
    pub writes: Vec<Write>,
    pub behavior: Behavior,
    delete_attempts: u32,
    pub dialog_open: bool,
    pub operation: Option<Operation>,
}

impl MergePreviewApp {
    pub fn new() -> Self {
        let mut store = HashMap::new();
        store.insert(
            "101".to_string(),
            Contact::new(
                "101",
                "11002",
                "First notes",
                &["alpha"],
                "2026-12-15T10:00:00Z",
            ),
        );
        store.insert(
            "102".to_string(),
            Contact::new(
                "102",
                "11008",
                "Other notes",
                &["beta", "alpha"],
                "2026-12-15T10:05:00Z",
            ),
        );
        store.insert(
            "103".to_string(),
            Contact::new(
                "103",
                "11012",
                "Third notes",
                &["gamma"],
                "2026-12-15T10:10:00Z",
            ),
        );
        Self {
            store,
            writes: Vec::new(),
            behavior: Behavior::default(),
            delete_attempts: 0,
            dialog_open: false,
            operation: None,
        }
    }

    pub fn open_merge(&mut self) -> bool {
        let mut keep = match self.store.get("101") {
            Some(contact) => contact.clone(),
            None => return false,
        };
        keep.duplicate_ids = vec!["102".to_string(), "103".to_string()];
        let duplicates: Vec<Contact> = self
            .store
            .values()
            .filter(|contact| {
                contact.id != keep.id
                    && contact.label().to_lowercase() == keep.label().to_lowercase()
                    && contact.email.trim().to_lowercase() == keep.email.trim().to_lowercase()
            })
            .cloned()
            .collect();
        let mut sorted = duplicates;
        sorted.sort_by(|left, right| left.id.cmp(&right.id));
        self.open_preview(keep, sorted, None, "")
    }

    fn open_preview(
        &mut self,
        keep: Contact,
        duplicates: Vec<Contact>,
        selected_id: Option<String>,
        status: &str,
    ) -> bool {
        let list: Vec<Contact> = duplicates
            .into_iter()
            .filter(|contact| contact.id != keep.id)
            .collect();
        if list.is_empty() {
            self.operation = None;
            return false;
        }
        let selected = match &selected_id {
            Some(wanted) => match list.iter().find(|contact| &contact.id == wanted) {
                Some(contact) => contact.clone(),
                None => list[0].clone(),
            },
            None => list[0].clone(),
        };
        self.operation = Some(Operation {
            keep_revision: revision_of(&keep),
            duplicate_revision: revision_of(&selected),
            keep,
            duplicate: selected,
            duplicates: list,
            choices: HashMap::new(),
            stage: "review".to_string(),
            outcome: None,
            status: status.to_string(),
            busy: false,
        });
        self.dialog_open = true;
        true
    }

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
