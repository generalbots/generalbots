use super::*;

impl AboutModel {
    pub(super) fn new(config: Value, last_info: Option<Value>, outcome: CheckOutcome) -> Self {
        let mut elements: HashMap<String, AboutElement> = HashMap::new();
        for id in [
            "about-product-name",
            "about-summary-product",
            "about-summary-version",
            "about-summary-build",
            "about-summary-edition",
            "about-summary-channel",
            "about-summary-last-check",
            "about-check-update",
            "about-releases-link",
            "about-copy-diagnostics",
            "about-update-status",
            "about-build-status",
            "about-summary-retry",
            "about-components-list",
            "about-diagnostics",
            "about-diagnostics-text",
            "about-diagnostics-copy",
            "about-diagnostics-close",
            "about-diagnostics-status",
        ] {
            elements.insert(id.to_string(), AboutElement::new(false));
        }
        for id in [
            "about-summary-retry",
            "about-diagnostics",
            "about-diagnostics-text",
        ] {
            if let Some(element) = elements.get_mut(id) {
                element.hidden = id != "about-diagnostics-text";
            }
        }
        let mut model = Self {
            elements,
            storage: HashMap::new(),
            config: None,
            version: String::new(),
            channel: "stable".to_string(),
            stored_channel: String::new(),
            os_channel: String::new(),
            last_verified: String::new(),
            last_info,
            outcome,
            copied: None,
        };
        let version = {
            let from_config = string_field(&config, "version");
            if usable(&from_config) {
                from_config
            } else {
                "7.0.0".to_string()
            }
        };
        model.fill_summary(Some(config), &version);
        model
    }

    pub(super) fn text(&self, id: &str) -> String {
        self.elements
            .get(id)
            .map(|element| element.text.clone())
            .unwrap_or_default()
    }

    pub(super) fn set_text(&mut self, id: &str, value: &str) {
        if let Some(element) = self.elements.get_mut(id) {
            element.text = value.to_string();
        }
    }

    pub(super) fn set_dataset(&mut self, id: &str, key: &str, value: &str) {
        if let Some(element) = self.elements.get_mut(id) {
            element
                .dataset
                .insert(key.to_string(), value.to_string());
        }
    }

    pub(super) fn dataset(&self, id: &str, key: &str) -> String {
        self.elements
            .get(id)
            .and_then(|element| element.dataset.get(key).cloned())
            .unwrap_or_default()
    }

    pub(super) fn hidden(&self, id: &str) -> bool {
        self.elements
            .get(id)
            .map(|element| element.hidden)
            .unwrap_or(false)
    }

    pub(super) fn read_last_verified(&self) -> Option<Value> {
        let raw = self.storage.get(LAST_VERIFIED_KEY)?;
        if !usable(raw) {
            return None;
        }
        match serde_json::from_str::<Value>(raw) {
            Ok(Value::Object(map)) => {
                let at = map
                    .get("at")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_default();
                if usable(&at) {
                    Some(Value::Object(map))
                } else {
                    None
                }
            }
            Ok(Value::String(text)) if usable(&text) => Some(json!({ "at": text })),
            Ok(_) => None,
            Err(_) => Some(json!({ "at": raw })),
        }
    }

    pub(super) fn resolve_channel(&self, info: Option<&Value>, config: Option<&Value>) -> String {
        let mut candidates: Vec<String> = Vec::new();
        if let Some(info) = info {
            candidates.push(string_field(info, "channel"));
            candidates.push(string_field(info, "build_channel"));
        }
        candidates.push(self.os_channel.clone());
        if let Some(last) = &self.last_info {
            candidates.push(string_field(last, "channel"));
            candidates.push(string_field(last, "build_channel"));
        }
        if let Some(config) = config {
            for key in ["update_channel", "release_channel", "channel"] {
                candidates.push(string_field(config, key));
            }
        }
        candidates.push(self.stored_channel.clone());
        for candidate in candidates {
            if usable(&candidate) {
                return normalize_channel(&candidate);
            }
        }
        "stable".to_string()
    }

    pub(super) fn render_update_meta(&mut self) {
        let label = channel_label(&self.channel);
        let normalized = normalize_channel(&self.channel);
        self.set_text("about-summary-channel", &label);
        self.set_dataset("about-summary-channel", "channel", &normalized);
        let formatted = format_timestamp(&self.last_verified);
        self.set_text("about-summary-last-check", &formatted);
        if let Some(last) = self.elements.get_mut("about-summary-last-check") {
            if usable(&self.last_verified) {
                last.dataset
                    .insert("verified".to_string(), self.last_verified.clone());
            } else {
                last.dataset.remove("verified");
                last.attributes.remove("data-verified");
            }
        }
    }

    pub(super) fn sync_update_meta(&mut self, info: Option<&Value>) {
        let stored = self.read_last_verified();
        self.stored_channel = stored
            .as_ref()
            .and_then(|value| value.get("channel"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_default();
        let last_info = info
            .cloned()
            .or_else(|| self.last_info.clone());
        let config = self.config.clone();
        let channel = self.resolve_channel(last_info.as_ref(), config.as_ref());
        self.channel = channel;
        let verified = verified_timestamp(last_info.as_ref());
        if !verified.is_empty() {
            self.last_verified = verified;
        } else if !self.last_verified.is_empty() {
            // keep previous timestamp
        } else if let Some(stored_value) = stored.as_ref() {
            self.last_verified = stored_value
                .get("at")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_default();
        }
        self.render_update_meta();
    }

    pub(super) fn remember_verified(&mut self, info: &Value) {
        let at = {
            let value = verified_timestamp(Some(info));
            if value.is_empty() {
                "2026-12-14T10:15:00Z".to_string()
            } else {
                value
            }
        };
        let config = self.config.clone();
        let channel = self.resolve_channel(Some(info), config.as_ref());
        self.channel = channel.clone();
        self.stored_channel = channel.clone();
        self.last_verified = at.clone();
        self.storage.insert(
            LAST_VERIFIED_KEY.to_string(),
            json!({ "at": at, "channel": channel }).to_string(),
        );
        self.render_update_meta();
    }

    pub(super) fn summary_text(&self) -> String {
        let config = self.config.as_ref();
        let name = config
            .map(|value| string_field(value, "name"))
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "General Bots".to_string());
        let mut lines = vec![format!(
            "{}: {name}",
            translate("about-summary-product", Some("Product"), &[])
        )];
        let version = if usable(&self.version) {
            self.version.clone()
        } else {
            translate("about-version-unavailable-short", Some("unavailable"), &[])
        };
        lines.push(format!(
            "{}: {version}",
            translate("about-version", Some("Version"), &[])
        ));
        if let Some(config) = config {
            let build_date = string_field(config, "build_date");
            if usable(&build_date) {
                lines.push(format!(
                    "{}: {build_date}",
                    translate("about-summary-build", Some("Build"), &[])
                ));
            }
            let commit = string_field(config, "commit");
            if usable(&commit) {
                let commit_label = translate(
                    "about-commit",
                    Some("commit {hash}"),
                    &[("hash", commit.as_str())],
                );
                lines.push(commit_label);
            }
            let edition = string_field(config, "edition");
            if usable(&edition) {
                lines.push(format!(
                    "{}: {edition}",
                    translate("about-summary-edition", Some("Edition"), &[])
                ));
            }
        }
        lines.push(format!(
            "{}: {}",
            translate("about-update-channel", Some("Update channel"), &[]),
            normalize_channel(&self.channel)
        ));
        lines.push(format!(
            "{}: {}",
            translate(
                "about-update-last-check",
                Some("Last verified update check"),
                &[]
            ),
            format_timestamp(&self.last_verified)
        ));
        lines.join("\n")
    }

    pub(super) fn fill_summary(&mut self, config: Option<Value>, version: &str) {
        self.config = config.clone();
        self.version = version.to_string();
        let name = config
            .as_ref()
            .map(|value| string_field(value, "name"))
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "General Bots".to_string());
        self.set_text("about-summary-product", &name);
        let shown_version = if usable(version) {
            version.to_string()
        } else {
            translate("about-version-unavailable-short", Some("unavailable"), &[])
        };
        self.set_text("about-summary-version", &shown_version);
        let mut build_parts: Vec<String> = Vec::new();
        if let Some(config) = config.as_ref() {
            let build_date = string_field(config, "build_date");
            if usable(&build_date) {
                build_parts.push(build_date);
            }
            let commit = string_field(config, "commit");
            if usable(&commit) {
                build_parts.push(commit);
            }
        }
        let build = if build_parts.is_empty() {
            "—".to_string()
        } else {
            build_parts.join(" · ")
        };
        self.set_text("about-summary-build", &build);
        let edition = config
            .as_ref()
            .map(|value| {
                let edition = string_field(value, "edition");
                if !edition.is_empty() {
                    edition
                } else {
                    string_field(value, "product")
                }
            })
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "—".to_string());
        self.set_text("about-summary-edition", &edition);
        self.sync_update_meta(None);
    }

    pub(super) fn build_failed(&mut self, message: &str) {
        self.set_text("about-build-status", message);
        if let Some(node) = self.elements.get_mut("about-build-status") {
            node.hidden = message.is_empty();
        }
        if let Some(retry) = self.elements.get_mut("about-summary-retry") {
            retry.hidden = message.is_empty();
        }
    }

    pub(super) fn update_failed(&mut self, message: &str) {
        let date = format_timestamp(&self.last_verified);
        let verified = translate(
            "about-update-last-verified",
            Some("Last verified: {date}."),
            &[("date", date.as_str())],
        );
        let text = if message.is_empty() {
            verified
        } else {
            format!("{message} {verified}")
        };
        self.set_text("about-update-status", &text);
        let state = if message.is_empty() {
            "info"
        } else {
            "unavailable"
        };
        self.set_dataset("about-update-status", "state", state);
    }

    pub(super) fn check(&mut self) {
        self.set_dataset("about-update-status", "state", "checking");
        self.set_text(
            "about-update-status",
            &translate("about-update-checking", Some("Checking for updates…"), &[]),
        );
        match self.outcome.clone() {
            CheckOutcome::Failure => {
                self.update_failed(&translate(
                    "about-update-failed",
                    Some("Could not check for updates right now. Help and documentation stay available below."),
                    &[],
                ));
            }
            CheckOutcome::Success(info) => {
                if info.is_null() {
                    self.update_failed(&translate(
                        "about-update-failed",
                        Some("Could not check for updates right now. Help and documentation stay available below."),
                        &[],
                    ));
                    return;
                }
                self.remember_verified(&info);
                let available = info
                    .get("update_available")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if available {
                    let version = string_field(&info, "latest_version");
                    self.set_dataset("about-update-status", "state", "available");
                    self.set_text(
                        "about-update-status",
                        &translate(
                            "about-update-available",
                            Some("Update v{version} is available."),
                            &[("version", version.as_str())],
                        ),
                    );
                } else {
                    self.set_dataset("about-update-status", "state", "current");
                    self.set_text(
                        "about-update-status",
                        &translate("about-update-current", Some("This build is up to date."), &[]),
                    );
                }
            }
        }
    }

    pub(super) fn show_diagnostics(&mut self) {
        let summary = self.summary_text();
        self.set_text("about-diagnostics-text", &summary);
        if let Some(box_node) = self.elements.get_mut("about-diagnostics") {
            box_node.hidden = false;
        }
        self.set_text(
            "about-diagnostics-status",
            &translate(
                "about-diagnostics-preview",
                Some("Only the version summary above is copied — no device identifiers or logs. Paths, credentials and customer content are never included."),
                &[],
            ),
        );
    }

    pub(super) fn copy_diagnostics(&mut self) {
        let payload = self.text("about-diagnostics-text");
        self.copied = Some(payload);
        self.set_text(
            "about-diagnostics-status",
            &translate(
                "about-diagnostics-copied",
                Some("Copied the version summary."),
                &[],
            ),
        );
    }
}
