use std::collections::BTreeMap;

pub const LEVELS: [&str; 4] = ["public", "internal", "confidential", "restricted"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Destination {
    pub scope: String,
    pub host: String,
    pub provider: String,
    pub region: String,
    pub model: String,
}

impl Destination {
    pub fn new(scope: &str, host: &str, provider: &str, region: &str) -> Self {
        Self {
            scope: normalize_scope(scope),
            host: host.to_string(),
            provider: provider.to_string(),
            region: region.to_string(),
            model: String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub state: String,
    pub allowed: bool,
    pub level: String,
    pub destination: Destination,
}

pub fn normalize_level(value: &str) -> String {
    let level = value.trim().to_lowercase();
    if LEVELS.contains(&level.as_str()) {
        level
    } else {
        "unclassified".to_string()
    }
}

pub fn normalize_scope(value: &str) -> String {
    let scope = value.trim().to_lowercase();
    if matches!(scope.as_str(), "machine" | "network" | "external") {
        scope
    } else {
        "unknown".to_string()
    }
}

fn policy_scopes(level: &str) -> &'static [&'static str] {
    match level {
        "public" | "internal" => &["machine", "network", "external"],
        "confidential" => &["machine", "network"],
        "restricted" => &["machine"],
        _ => &[],
    }
}

pub fn decide(destination: Option<&Destination>, classification: &str) -> Decision {
    let level = normalize_level(classification);
    let dest = destination
        .cloned()
        .unwrap_or_else(|| Destination::new("unknown", "", "", ""));
    let scope = normalize_scope(&dest.scope);
    if scope == "unknown" {
        return Decision {
            state: "unknown".to_string(),
            allowed: false,
            level,
            destination: dest,
        };
    }
    let allowed_scopes = policy_scopes(&level);
    if !allowed_scopes.contains(&scope.as_str()) {
        return Decision {
            state: "blocked".to_string(),
            allowed: false,
            level,
            destination: dest,
        };
    }
    Decision {
        state: "allowed".to_string(),
        allowed: true,
        level,
        destination: dest,
    }
}

pub fn level_label(level: &str) -> String {
    match level {
        "public" => "Public".to_string(),
        "internal" => "Internal".to_string(),
        "confidential" => "Confidential".to_string(),
        "restricted" => "Restricted".to_string(),
        _ => "Unclassified".to_string(),
    }
}

pub fn destination_label(destination: &Destination) -> String {
    let host = if destination.host.is_empty() {
        destination.provider.clone()
    } else {
        destination.host.clone()
    };
    match destination.scope.as_str() {
        "machine" => "This computer".to_string(),
        "network" => {
            if host.is_empty() {
                "Your network".to_string()
            } else {
                format!("Your network ({host})")
            }
        }
        "external" => {
            if host.is_empty() {
                "External provider".to_string()
            } else {
                format!("External provider ({host})")
            }
        }
        _ => "Unknown destination".to_string(),
    }
}

pub fn region_label(destination: &Destination) -> String {
    if !destination.region.is_empty() {
        return destination.region.clone();
    }
    match destination.scope.as_str() {
        "machine" => "This computer".to_string(),
        "network" => "Your network".to_string(),
        "external" => "External provider".to_string(),
        _ => "Unknown destination".to_string(),
    }
}

pub fn selection_label(text: &str, live_selection: bool) -> String {
    let selected = live_selection && !text.trim().is_empty();
    let count = text.chars().count();
    if selected {
        format!("Selected passage · {count} characters")
    } else {
        format!("Whole document · {count} characters")
    }
}

pub fn consent_label(destination: &Destination) -> String {
    let provider = if destination.provider.is_empty() && destination.model.is_empty() {
        "the configured model".to_string()
    } else if !destination.provider.is_empty() {
        destination.provider.clone()
    } else {
        destination.model.clone()
    };
    let where_ = destination_label(destination);
    if destination.scope == "external" {
        format!(
            "I understand the selected text leaves my organization's network and will be processed by {provider} at {where_}."
        )
    } else {
        format!("I understand the selected text will be processed by {provider} at {where_}.")
    }
}

pub fn status_for(decision: &Decision) -> String {
    if decision.state == "unknown" {
        return "The AI destination could not be confirmed, so the selected text will not be sent."
            .to_string();
    }
    if decision.state == "blocked" {
        return format!(
            "{} content cannot be sent to {}. Choose a closer model or ask an administrator.",
            level_label(&decision.level),
            destination_label(&decision.destination)
        );
    }
    format!(
        "This destination is allowed for {} content.",
        level_label(&decision.level)
    )
}

pub fn grant_key(destination: &Destination, level: &str, document_id: &str) -> String {
    [
        destination.scope.as_str(),
        destination.host.as_str(),
        destination.provider.as_str(),
        level,
        document_id,
    ]
    .join("|")
}

#[derive(Clone)]
pub struct NoticeForm {
    pub destination: Option<Destination>,
    pub classification: String,
    pub doc_id: String,
    pub source_text: String,
    pub live_selection: bool,
    pub last_source: Option<String>,
    pub checked: bool,
    pub consent_disabled: bool,
    pub submit_disabled: bool,
    pub state: String,
    pub destination_value: String,
    pub provider_value: String,
    pub region_value: String,
    pub classification_value: String,
    pub selection_value: String,
    pub status_text: String,
    pub consent_text: String,
}

pub struct World {
    pub forms: Vec<NoticeForm>,
    pub grants: Vec<String>,
}

impl NoticeForm {
    fn decision(&self) -> Decision {
        decide(self.destination.as_ref(), &self.classification)
    }
}

impl World {
    pub fn new() -> Self {
        Self {
            forms: Vec::new(),
            grants: Vec::new(),
        }
    }

    pub fn mount_form(
        &mut self,
        destination: Option<Destination>,
        classification: Option<&str>,
        text: &str,
        doc_id: &str,
    ) -> usize {
        let form = NoticeForm {
            destination,
            classification: classification.unwrap_or("internal").to_string(),
            doc_id: if doc_id.is_empty() {
                "d1".to_string()
            } else {
                doc_id.to_string()
            },
            source_text: text.to_string(),
            live_selection: true,
            last_source: None,
            checked: false,
            consent_disabled: false,
            submit_disabled: true,
            state: String::new(),
            destination_value: String::new(),
            provider_value: String::new(),
            region_value: String::new(),
            classification_value: String::new(),
            selection_value: String::new(),
            status_text: String::new(),
            consent_text: String::new(),
        };
        self.forms.push(form);
        let index = self.forms.len() - 1;
        self.render(index);
        index
    }

    pub fn render(&mut self, index: usize) {
        let Some(form) = self.forms.get_mut(index) else {
            return;
        };
        let decision = form.decision();
        let text_changed = match &form.last_source {
            Some(last) => last != &form.source_text,
            None => false,
        };
        if text_changed {
            form.checked = false;
        }
        form.last_source = Some(form.source_text.clone());
        if !decision.allowed {
            form.checked = false;
        }
        form.state = decision.state.clone();
        form.destination_value = destination_label(&decision.destination);
        form.provider_value = if !decision.destination.provider.is_empty() {
            decision.destination.provider.clone()
        } else if !decision.destination.model.is_empty() {
            decision.destination.model.clone()
        } else {
            "not reported".to_string()
        };
        form.region_value = region_label(&decision.destination);
        form.classification_value = level_label(&decision.level);
        form.selection_value = selection_label(&form.source_text, form.live_selection);
        form.status_text = status_for(&decision);
        form.consent_text = if decision.allowed {
            consent_label(&decision.destination)
        } else {
            "Sending is blocked for this destination.".to_string()
        };
        form.consent_disabled = !decision.allowed;
        form.submit_disabled = !decision.allowed || !form.checked;
    }

    pub fn accept(&mut self, index: usize) -> bool {
        if let Some(form) = self.forms.get_mut(index) {
            form.checked = true;
        }
        self.render(index);
        self.forms
            .get(index)
            .map(|form| form.checked)
            .unwrap_or(false)
    }

    pub fn request(
        &mut self,
        index: usize,
        parameters: &mut BTreeMap<String, String>,
    ) -> bool {
        self.render(index);
        let Some(form) = self.forms.get(index).cloned() else {
            return true;
        };
        let decision = form.decision();
        if !decision.allowed {
            return true;
        }
        if !form.checked {
            if let Some(target) = self.forms.get_mut(index) {
                target.status_text =
                    "Accept the destination notice before sending the selected text.".to_string();
            }
            return true;
        }
        let key = grant_key(&decision.destination, &decision.level, &form.doc_id);
        if !self.grants.contains(&key) {
            self.grants.push(key);
        }
        parameters.insert("classification".to_string(), decision.level.clone());
        parameters.insert(
            "destination_scope".to_string(),
            decision.destination.scope.clone(),
        );
        parameters.insert(
            "destination_host".to_string(),
            decision.destination.host.clone(),
        );
        if let Some(target) = self.forms.get_mut(index) {
            target.status_text = format!(
                "Sending {} characters to {}.",
                target.source_text.chars().count(),
                destination_label(&decision.destination)
            );
        }
        false
    }

    pub fn edit_source(&mut self, index: usize, text: &str) {
        if let Some(form) = self.forms.get_mut(index) {
            form.source_text = text.to_string();
        }
        self.render(index);
    }

    pub fn authorize(&self, body_document_id: Option<&str>) -> bool {
        let Some(form) = self.forms.first() else {
            return false;
        };
        let decision = form.decision();
        if !decision.allowed {
            return false;
        }
        let document_id = body_document_id.unwrap_or(&form.doc_id);
        let key = grant_key(&decision.destination, &decision.level, document_id);
        self.grants.iter().any(|item| item == &key)
    }

    pub fn notice_state(&self, index: usize) -> String {
        self.forms
            .get(index)
            .map(|form| form.state.clone())
            .unwrap_or_default()
    }

    pub fn field(&self, index: usize, name: &str) -> String {
        match self.forms.get(index) {
            Some(form) => match name {
                "destination" => form.destination_value.clone(),
                "provider" => form.provider_value.clone(),
                "region" => form.region_value.clone(),
                "classification" => form.classification_value.clone(),
                "selection" => form.selection_value.clone(),
                "status" => form.status_text.clone(),
                "consent_text" => form.consent_text.clone(),
                _ => String::new(),
            },
            None => String::new(),
        }
    }

    pub fn submit_disabled(&self, index: usize) -> bool {
        self.forms
            .get(index)
            .map(|form| form.submit_disabled)
            .unwrap_or(true)
    }

    pub fn consent_disabled(&self, index: usize) -> bool {
        self.forms
            .get(index)
            .map(|form| form.consent_disabled)
            .unwrap_or(true)
    }

    pub fn consent_checked(&self, index: usize) -> bool {
        self.forms
            .get(index)
            .map(|form| form.checked)
            .unwrap_or(false)
    }
}
