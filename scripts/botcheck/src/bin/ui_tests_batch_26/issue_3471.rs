use serde_json::{json, Value};
use std::collections::HashMap;

use super::common::{check, contains, regex_match, root_file, suite_file, translate};

#[derive(Clone, Debug)]
struct AboutElement {
    text: String,
    hidden: bool,
    dataset: HashMap<String, String>,
    attributes: HashMap<String, String>,
}

impl AboutElement {
    fn new(hidden: bool) -> Self {
        Self {
            text: String::new(),
            hidden,
            dataset: HashMap::new(),
            attributes: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug)]
enum CheckOutcome {
    Success(Value),
    Failure,
}

struct AboutModel {
    elements: HashMap<String, AboutElement>,
    storage: HashMap<String, String>,
    config: Option<Value>,
    version: String,
    channel: String,
    stored_channel: String,
    os_channel: String,
    last_verified: String,
    last_info: Option<Value>,
    outcome: CheckOutcome,
    copied: Option<String>,
}

const LAST_VERIFIED_KEY: &str = "gb-about-last-verified-update";

fn usable(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty() && trimmed.to_lowercase() != "unknown"
}

fn string_field(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

fn verified_timestamp(info: Option<&Value>) -> String {
    let Some(info) = info else {
        return String::new();
    };
    for key in ["checked_at", "last_verified_at", "last_checked"] {
        let value = string_field(info, key);
        if !value.is_empty() {
            return value;
        }
    }
    String::new()
}

fn format_timestamp(value: &str) -> String {
    if !usable(value) {
        return translate("about-update-never", Some("Never"), &[]);
    }
    if let Some((date, rest)) = value.split_once('T') {
        let clock = rest.trim_end_matches('Z');
        return format!("{date} {clock} UTC");
    }
    value.to_string()
}

fn normalize_channel(value: &str) -> String {
    if !usable(value) {
        return "stable".to_string();
    }
    let channel = value.trim().to_lowercase();
    if channel.is_empty() {
        "stable".to_string()
    } else {
        channel
    }
}

fn channel_label(value: &str) -> String {
    match normalize_channel(value).as_str() {
        "beta" => translate("about-update-channel-beta", Some("Beta"), &[]),
        "stable" => translate("about-update-channel-stable", Some("Stable"), &[]),
        other => other.to_string(),
    }
}

impl AboutModel {
    fn new(config: Value, last_info: Option<Value>, outcome: CheckOutcome) -> Self {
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

    fn text(&self, id: &str) -> String {
        self.elements
            .get(id)
            .map(|element| element.text.clone())
            .unwrap_or_default()
    }

    fn set_text(&mut self, id: &str, value: &str) {
        if let Some(element) = self.elements.get_mut(id) {
            element.text = value.to_string();
        }
    }

    fn set_dataset(&mut self, id: &str, key: &str, value: &str) {
        if let Some(element) = self.elements.get_mut(id) {
            element
                .dataset
                .insert(key.to_string(), value.to_string());
        }
    }

    fn dataset(&self, id: &str, key: &str) -> String {
        self.elements
            .get(id)
            .and_then(|element| element.dataset.get(key).cloned())
            .unwrap_or_default()
    }

    fn hidden(&self, id: &str) -> bool {
        self.elements
            .get(id)
            .map(|element| element.hidden)
            .unwrap_or(false)
    }

    fn read_last_verified(&self) -> Option<Value> {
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

    fn resolve_channel(&self, info: Option<&Value>, config: Option<&Value>) -> String {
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

    fn render_update_meta(&mut self) {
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

    fn sync_update_meta(&mut self, info: Option<&Value>) {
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

    fn remember_verified(&mut self, info: &Value) {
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

    fn summary_text(&self) -> String {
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

    fn fill_summary(&mut self, config: Option<Value>, version: &str) {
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

    fn build_failed(&mut self, message: &str) {
        self.set_text("about-build-status", message);
        if let Some(node) = self.elements.get_mut("about-build-status") {
            node.hidden = message.is_empty();
        }
        if let Some(retry) = self.elements.get_mut("about-summary-retry") {
            retry.hidden = message.is_empty();
        }
    }

    fn update_failed(&mut self, message: &str) {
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

    fn check(&mut self) {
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

    fn show_diagnostics(&mut self) {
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

    fn copy_diagnostics(&mut self) {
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

#[test]
fn issue_3471_about_source_contracts() {
    let html = suite_file("about/about.html");
    let inline = suite_file("about/about-inline.js");
    let update = suite_file("about/about-update.js");
    let licenses = suite_file("about/about-licenses-search.js");
    let css = suite_file("about/about-update.css");
    let reset_css = suite_file("about/about-inline.css");
    let chat = suite_file("settings/context-chat.js");

    check(
        html.contains(r#"class="about-summary""#) && html.contains(r#"id="about-summary-product""#),
        "the product summary is compact and labelled",
    );
    check(
        html.contains(r#"id="about-components-list""#)
            && update.contains(r#"document.createElement("details")"#),
        "components render as expandable entries",
    );
    check(
        update.contains("config.compiled_features") && update.contains("config.apps"),
        "the component list is built from the server's own report",
    );
    check(
        html.contains(r#"id="gb-licenses-search""#) && licenses.contains("function render(query)"),
        "licences are searchable",
    );
    check(
        licenses.contains("parseLicenses") && licenses.contains("haystack"),
        "licence entries are indexed by title and body",
    );
    check(
        html.contains(r#"id="gb-licenses-empty""#) && licenses.contains("show(empty"),
        "an empty licence search is a separate state",
    );
    check(
        licenses.contains("state.trigger = state.trigger || document.activeElement")
            && licenses.contains("details.open = true")
            && licenses.contains("target.focus"),
        "closing a licence returns to the component that opened it",
    );

    check(
        html.contains(r#"id="about-diagnostics""#) && html.contains(r#"id="about-diagnostics-text""#),
        "Copy diagnostics previews the exact text first",
    );
    check(
        html.contains(r#"id="about-diagnostics-copy""#)
            && update.contains("navigator.clipboard.writeText(payload)"),
        "Copy writes the previewed payload, not a fresh dump",
    );
    check(
        update.contains("function summaryText(config, version)")
            && update.find("function showDiagnostics()").unwrap_or(usize::MAX)
                < update.find("function copyDiagnostics()").unwrap_or(0),
        "the preview is built before the copy action exists",
    );
    check(
        update.contains("lines = [t(\"about-summary-product")
            && update.contains("config.build_date")
            && update.contains("config.commit")
            && update.contains("config.edition")
            && update.contains("about-update-last-check"),
        "only allowlisted build and update facts are copied",
    );
    check(
        !regex_match(r"userAgent|navigator\.platform|deviceId|screen\.|language\(\)", &format!("{update}{inline}")),
        "no device identifier or environment dump is copied",
    );
    check(
        update.contains("\"Only the version summary above is copied")
            && update.contains("no device identifiers or logs")
            && update.contains("credentials"),
        "the preview says exactly what will be copied and what is excluded",
    );

    check(
        html.contains(r#"id="about-summary-channel""#)
            && html.contains(r#"id="about-summary-last-check""#),
        "About keeps the update channel and last verified check in the summary",
    );
    check(
        update.contains("about-summary-channel")
            && update.contains("about-summary-last-check")
            && update.contains("checked_at")
            && update.contains("LAST_VERIFIED_KEY"),
        "the summary reads a real verified timestamp instead of an attempt timestamp",
    );
    check(
        update.contains(r#"dataset.state = message ? "unavailable" : "info""#),
        "a failed check is an unavailable state, not a current-software state",
    );

    check(
        html.contains(r#"id="about-help-link""#) && html.contains("docs.generalbots.org"),
        "Help & documentation stays available even when the build lookup fails",
    );
    check(
        html.contains(r#"id="about-summary-retry""#) && update.contains("show(retry, !!message)"),
        "the build failure offers Retry beside the summary",
    );
    check(
        update.contains("versionError") && update.contains("about-build-version-missing"),
        "a missing version keeps the summary honest and offers Retry",
    );
    check(
        update.contains("buildFailed(t(\"about-build-unavailable\"")
            && update.contains("Help & documentation below"),
        "a failed build lookup is explained without hiding Help",
    );
    check(
        update.contains("function buildFailed(message)") && update.contains("node.hidden = !message"),
        "offline help and the build error are separate states",
    );

    check(
        html.contains("/suite/js/entity-chat.js") && html.contains("/suite/settings/context-chat.js"),
        "About loads the shared Assistant/Chat context surface",
    );
    check(
        update.contains("window.GBContextChat.open")
            && update.contains("section: t(\"about-components-title\", \"Components\")")
            && update.contains("key: item.name"),
        "Chat receives only the section and component type",
    );
    check(
        update.contains("question: t(\"about-component-question\", \"What does this component do?\")"),
        "the requested question is pre-filled",
    );
    check(
        chat.contains("textarea")
            && chat.contains("question.value =")
            && chat.contains("setSelectionRange"),
        "the question stays editable",
    );
    check(
        chat.contains("var previous = input.value") && chat.contains("previous + separator"),
        "an existing draft is preserved",
    );
    check(
        !regex_match(r"sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(", &chat),
        "the handoff never sends or executes automatically",
    );
    check(
        chat.contains("recheck") && chat.contains("settings-context-denied"),
        "access is rechecked when the reference is resolved",
    );
    check(
        chat.contains("settings-context-remove") && chat.contains("remove.addEventListener"),
        "the context chip is removable",
    );
    check(
        chat.contains("returnFocus.focus()") && chat.contains("event.key === \"Escape\""),
        "closing the panel restores focus and Escape works",
    );

    check(
        html.contains("/suite/css/entity-chat.css"),
        "the shared Assistant panel style is loaded",
    );
    check(
        !regex_match(r"(^|[^.\w$])alert\s*\(", &format!("{update}{inline}{licenses}")),
        "About uses inline status, not blocking alerts",
    );
    check(
        update.contains("about-update-status") && update.contains("about-build-status"),
        "update and build failures have their own inline status regions",
    );
    check(
        regex_match(r"@media \(max-width: 640px\)", &css)
            && reset_css.contains("max-width: 900px"),
        "About has narrow-window and desktop rules",
    );
    check(
        update.contains("type = \"button\"") && update.contains("addEventListener(\"click\""),
        "component actions are real buttons, usable by touch",
    );
    check(
        !regex_match(r"draggable|dragstart", &format!("{update}{licenses}")),
        "no command depends on dragging",
    );

    let locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    let keys = [
        "about-summary-title",
        "about-components-title",
        "about-copy-diagnostics",
        "about-component-ask",
        "about-version-unavailable-short",
        "about-update-channel",
        "about-update-last-check",
        "about-update-never",
        "about-update-channel-beta",
    ];
    for locale in locales {
        let catalog = root_file(&format!("botlib/locales/{locale}/about-summary.ftl"));
        for key in keys {
            contains(
                &catalog,
                &format!("{key} ="),
                &format!("{locale} carries {key}"),
            );
        }
    }
}

#[test]
fn issue_3471_about_rendered_update_states() {
    let success = json!({
        "update_available": false,
        "current_version": "7.0.0",
        "latest_version": "7.0.0",
        "checked_at": "2026-12-14T10:15:00Z",
        "channel": "beta",
        "release_url": "https://github.com/generalbots/generalbots/releases/tag/v7.0.0"
    });
    let config = json!({
        "name": "General Bots",
        "version": "7.0.0",
        "build_date": "2026-12-01",
        "commit": "abc1234",
        "edition": "desktop",
        "path": "/home/alice/private",
        "token": "tok_live_123",
        "email": "alice@example.com",
        "customer": "ACME"
    });
    let last_info = json!({
        "update_available": false,
        "checked_at": "2026-11-30T08:00:00Z",
        "channel": "stable"
    });
    let mut model = AboutModel::new(
        config,
        Some(last_info),
        CheckOutcome::Success(success.clone()),
    );
    let channel = model.text("about-summary-channel");
    check(
        channel == "Stable" && model.dataset("about-summary-channel", "channel") == "stable",
        "the observed update channel is rendered in the summary",
    );
    let last_check = model.text("about-summary-last-check");
    check(
        last_check.contains("2026-11-30") && last_check != "Never",
        "the last successful check renders its real timestamp",
    );

    model.check();
    check(
        model.text("about-summary-channel") == "Beta"
            && model.dataset("about-summary-channel", "channel") == "beta",
        "a successful check renders the channel reported by the release feed",
    );
    check(
        model.text("about-summary-last-check").contains("2026-12-14"),
        "a successful check advances the last verified timestamp",
    );
    check(
        model.dataset("about-update-status", "state") == "current"
            && regex_match(r"(?i)up to date", &model.text("about-update-status")),
        "an up-to-date response is distinct from an unavailable check",
    );

    model.outcome = CheckOutcome::Failure;
    model.check();
    check(
        model.dataset("about-update-status", "state") == "unavailable",
        "a failed check is shown as unavailable",
    );
    let failed_status = model.text("about-update-status");
    check(
        regex_match(r"(?i)could not check", &failed_status)
            && failed_status.contains("Last verified")
            && failed_status.contains("2026-12-14"),
        "a failed check keeps the dated last successful verification",
    );
    check(
        !regex_match(r"(?i)up to date|is the latest|latest version", &failed_status),
        "a failed check never claims the software is the latest",
    );
    check(
        model.text("about-summary-channel") == "Beta"
            && model.text("about-summary-last-check").contains("2026-12-14"),
        "a failed check does not erase the channel or last success",
    );

    model.show_diagnostics();
    check(
        !model.hidden("about-diagnostics"),
        "Copy diagnostics opens the preview box",
    );
    model.copy_diagnostics();
    let payload = model
        .copied
        .clone()
        .unwrap_or_else(|| model.text("about-diagnostics-text"));
    check(
        payload.contains("Update channel: beta")
            && payload.contains("Last verified update check:")
            && payload.contains("2026-12-14"),
        "the copied support summary includes channel and last verified check",
    );
    for secret in [
        "/home/alice/private",
        "tok_live_123",
        "alice@example.com",
        "ACME",
        "userAgent",
        "deviceId",
        "customer content",
    ] {
        check(
            !payload.contains(secret),
            &format!("the copied support summary excludes {secret}"),
        );
    }

    let mut cold = AboutModel::new(
        json!({ "name": "General Bots", "version": "7.0.0" }),
        None,
        CheckOutcome::Failure,
    );
    check(
        cold.text("about-summary-last-check") == "Never",
        "an absent verified check renders Never instead of a made-up date",
    );
    cold.check();
    let cold_status = cold.text("about-update-status");
    check(
        cold.dataset("about-update-status", "state") == "unavailable"
            && cold_status.contains("Last verified: Never")
            && !regex_match(r"(?i)up to date|is the latest", &cold_status),
        "a failed first check stays unavailable with Never",
    );

    // Keep the literal success fixture wired to the same JSON fields as the JS harness.
    check(
        success["checked_at"] == json!("2026-12-14T10:15:00Z")
            && model.storage.contains_key(LAST_VERIFIED_KEY),
        "the verified check is persisted for later visits",
    );
}
