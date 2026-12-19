use crate::business::batch_30::batch_common::common::{attr, esc_html};
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Debug)]
struct Card {
    attrs: HashMap<String, String>,
}

impl Card {
    fn get(&self, name: &str) -> Option<&str> {
        self.attrs.get(name).map(String::as_str)
    }
}

#[derive(Clone, Debug)]
pub struct ListFragment {
    attrs: HashMap<String, String>,
    cards: Vec<Card>,
    has_alert_error: bool,
}

impl ListFragment {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attrs.get(name).map(String::as_str)
    }
}

fn parse_list(html: &str) -> ListFragment {
    let mut attrs = HashMap::new();
    let root_pattern = Regex::new(r#"<div\b([^>]*\bid="plugin-list"[^>]*)>"#)
        .map_err(|error| error.to_string());
    if let Ok(pattern) = root_pattern {
        if let Some(captures) = pattern.captures(html) {
            if let Some(tag) = captures.get(1) {
                for name in ["data-plugin-upload", "data-signing", "data-support"] {
                    if let Some(value) = attr(tag.as_str(), name) {
                        attrs.insert(name.to_string(), value);
                    }
                }
            }
        }
    }
    let mut cards = Vec::new();
    if let Ok(pattern) = Regex::new(r#"<div\b([^>]*class="[^"]*plugin-card[^"]*"[^>]*)>"#) {
        for captures in pattern.captures_iter(html) {
            let Some(tag) = captures.get(1) else {
                continue;
            };
            let mut card_attrs = HashMap::new();
            for name in [
                "data-plugin-name",
                "data-plugin-version",
                "data-plugin-status",
                "data-plugin-installed",
                "data-plugin-runtime",
                "data-plugin-permissions",
                "data-plugin-functions",
            ] {
                if let Some(value) = attr(tag.as_str(), name) {
                    card_attrs.insert(name.to_string(), value);
                }
            }
            cards.push(Card { attrs: card_attrs });
        }
    }
    ListFragment {
        attrs,
        cards,
        has_alert_error: html.contains("alert-error"),
    }
}

fn capability_list(value: &str) -> String {
    let items: Vec<&str> = value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect();
    if items.is_empty() {
        return "—".into();
    }
    items
        .iter()
        .map(|item| format!("<span class=\"meta-item\">{}</span>", esc_html(item)))
        .collect::<Vec<_>>()
        .join(" ")
}

fn detail_row(label: &str, value: &str) -> String {
    format!(
        "<div><dt>{}</dt><dd>{}</dd></div>",
        esc_html(label),
        esc_html(value)
    )
}

#[derive(Debug)]
pub struct Workflow {
    pub list: ListFragment,
    pub upload_disabled: bool,
    pub upload_aria_disabled: String,
    pub upload_title: Option<String>,
    pub status: String,
    pub calls: usize,
    pub readers: usize,
    pub preview_hidden: bool,
    pub detail_hidden: bool,
    pub preview_body: String,
    pub detail_body: String,
    pending_manifest: Option<Value>,
    pending_name: String,
    pending_version: String,
}

impl Workflow {
    pub fn boot(signing: &str, support: Option<&str>) -> Self {
        let mut attrs = HashMap::new();
        attrs.insert("data-signing".to_string(), signing.to_string());
        if let Some(support) = support {
            attrs.insert("data-support".to_string(), support.to_string());
        }
        let mut workflow = Self {
            list: ListFragment {
                attrs,
                cards: Vec::new(),
                has_alert_error: false,
            },
            upload_disabled: false,
            upload_aria_disabled: String::new(),
            upload_title: None,
            status: String::new(),
            calls: 0,
            readers: 0,
            preview_hidden: true,
            detail_hidden: true,
            preview_body: String::new(),
            detail_body: String::new(),
            pending_manifest: None,
            pending_name: String::new(),
            pending_version: String::new(),
        };
        workflow.sync_signing_state();
        workflow
    }

    fn signing_missing(&self) -> bool {
        self.list.get("data-signing") != Some("configured")
    }

    fn supported(&self) -> bool {
        self.list.get("data-support") != Some("unsupported")
    }

    fn sync_signing_state(&mut self) {
        let missing = self.signing_missing();
        let unsupported = !self.supported();
        self.upload_disabled = missing || unsupported;
        self.upload_aria_disabled = if self.upload_disabled { "true" } else { "false" }.into();
        self.upload_title = if unsupported {
            Some("This service does not support plugin installation. No file was accepted.".into())
        } else if missing {
            Some("Plugin signing is not configured".into())
        } else {
            None
        };
    }

    fn refuse_signing(&mut self) {
        self.status = "Plugin signing is not configured on the server".into();
        self.sync_signing_state();
    }

    fn validate_manifest(text: &str) -> Result<Value, String> {
        let parsed: Value =
            serde_json::from_str(text).map_err(|_| "The file is not valid JSON.".to_string())?;
        let Some(object) = parsed.as_object() else {
            return Err("The file is not valid JSON.".into());
        };
        let name = object
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if name.is_empty() {
            return Err("The manifest needs a plugin name.".into());
        }
        let version = object
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if version.is_empty() {
            return Err("The manifest needs a version.".into());
        }
        if let Some(functions) = object.get("functions") {
            if !functions.is_null() && !functions.is_array() {
                return Err("Functions must be a list.".into());
            }
        }
        if let Some(permissions) = object.get("permissions") {
            if !permissions.is_null() && !permissions.is_array() {
                return Err("Permissions must be a list.".into());
            }
        }
        Ok(parsed)
    }

    fn card_by_name(&self, name: &str) -> Option<&Card> {
        self.list
            .cards
            .iter()
            .find(|card| card.get("data-plugin-name") == Some(name))
    }

    fn render_preview(&mut self, manifest: &Value) {
        let name = manifest.get("name").and_then(Value::as_str).unwrap_or("");
        let version = manifest
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("?");
        let description = manifest
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("");
        let current = self.card_by_name(name);
        let current_version = match current {
            Some(card) => format!("v{}", card.get("data-plugin-version").unwrap_or("?")),
            None => "Not installed".into(),
        };
        let permissions = manifest
            .get("permissions")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let functions = manifest
            .get("functions")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|item| {
                        item.get("name")
                            .and_then(Value::as_str)
                            .or_else(|| item.as_str())
                            .unwrap_or("")
                            .to_string()
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let note = if self.signing_missing() {
            "No manifest can be installed until the server has a signing key."
        } else {
            "Installation is separate from activation. Only a manifest signed by the server is accepted."
        };
        self.preview_body = format!(
            "<h3>{} <span class=\"plugin-version\">v{}</span></h3><p>{}</p><h4>Requested changes</h4><dl class=\"plugin-preview-list\">{}{}<div><dt>Permissions</dt><dd>{}</dd></div><div><dt>Functions</dt><dd>{}</dd></div></dl><p class=\"plugins-preview-note\">{}</p>",
            esc_html(name),
            esc_html(version),
            esc_html(description),
            detail_row(
                "Manifest version",
                &format!("v{}", if version.is_empty() { "?" } else { version })
            ),
            detail_row("Current installed version", &current_version),
            capability_list(&permissions),
            capability_list(&functions),
            esc_html(note),
        );
    }

    pub fn change_input(&mut self, file_text: &str) {
        if self.signing_missing() {
            self.refuse_signing();
            return;
        }
        if !self.supported() {
            self.status =
                "This service does not support plugin installation. No file was accepted.".into();
            return;
        }
        self.readers += 1;
        match Self::validate_manifest(file_text) {
            Err(error) => self.status = error,
            Ok(manifest) => {
                if self.signing_missing() {
                    self.refuse_signing();
                    return;
                }
                self.pending_name = manifest
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                self.pending_version = manifest
                    .get("version")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                self.render_preview(&manifest);
                self.pending_manifest = Some(manifest);
                self.preview_hidden = false;
            }
        }
    }

    fn upload_outcome(root: &ListFragment, name: &str, version: &str) -> &'static str {
        let marker = root.get("data-plugin-upload");
        if marker == Some("denied") {
            return "denied";
        }
        if root.get("data-signing") == Some("missing") {
            return "denied";
        }
        if root.has_alert_error {
            return "denied";
        }
        let has_card = root.cards.iter().any(|card| {
            card.get("data-plugin-name") == Some(name)
                && card.get("data-plugin-version") == Some(version)
        });
        if marker == Some("installed") {
            return if has_card { "installed" } else { "denied" };
        }
        if marker.is_some() {
            return "denied";
        }
        if has_card {
            "installed"
        } else {
            "denied"
        }
    }

    fn commit_list(&mut self, mut next: ListFragment) {
        for name in ["data-signing", "data-support"] {
            if let Some(value) = self.list.get(name) {
                if !value.is_empty() && next.get(name).is_none() {
                    next.attrs.insert(name.to_string(), value.to_string());
                }
            }
        }
        self.list = next;
        self.sync_signing_state();
    }

    fn close_preview(&mut self) {
        self.preview_hidden = true;
        self.pending_manifest = None;
        self.pending_name.clear();
        self.pending_version.clear();
    }

    pub fn install_pending(&mut self, response_html: &str) {
        if self.pending_manifest.is_none() || !self.supported() {
            return;
        }
        if self.signing_missing() {
            self.refuse_signing();
            return;
        }
        let name = self.pending_name.clone();
        let version = self.pending_version.clone();
        self.calls += 1;
        let parsed = parse_list(response_html);
        let outcome = Self::upload_outcome(&parsed, &name, &version);
        if outcome == "installed" {
            self.commit_list(parsed);
            self.close_preview();
            self.status = "Plugin installed. Activation is a separate step.".into();
            return;
        }
        if parsed.get("data-signing") == Some("missing") {
            self.commit_list(parsed);
            self.close_preview();
            self.status =
                "No manifest can be installed until the server has a signing key.".into();
            return;
        }
        self.status = "The server did not accept the manifest. Nothing was installed.".into();
    }

    pub fn open_first_details(&mut self) {
        let Some(card) = self.list.cards.first().cloned() else {
            return;
        };
        let name = card.get("data-plugin-name").unwrap_or("");
        let version = card.get("data-plugin-version").unwrap_or("?");
        let activation = if card.get("data-plugin-status") == Some("enabled") {
            "Enabled"
        } else {
            "Disabled"
        };
        let runtime = if card.get("data-plugin-runtime") == Some("registered") {
            "Registered in this server process"
        } else {
            "Not registered in this server process"
        };
        let installed = if card.get("data-plugin-installed") == Some("signed") {
            "Installed — signature verified"
        } else {
            "Installed state unknown"
        };
        self.detail_body = format!(
            "<h3>{} <span class=\"plugin-version\">v{}</span></h3><dl class=\"plugin-detail-list\">{}{}{}{}<div><dt>Permissions</dt><dd>{}</dd></div><div><dt>Functions</dt><dd>{}</dd></div></dl>",
            esc_html(name),
            esc_html(version),
            detail_row("Detected runtime support", runtime),
            detail_row("Installation status", installed),
            detail_row(
                "Installed version",
                &format!("v{}", if version.is_empty() { "?" } else { version })
            ),
            detail_row("Activation status", activation),
            capability_list(card.get("data-plugin-permissions").unwrap_or("")),
            capability_list(card.get("data-plugin-functions").unwrap_or("")),
        );
        self.detail_hidden = false;
    }
}
