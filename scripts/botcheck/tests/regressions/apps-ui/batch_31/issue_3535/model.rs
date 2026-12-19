use serde_json::{json, Value};
use std::collections::HashMap;

pub(super) fn services_payload() -> Value {
    json!({
        "services": [
            {
                "service": "sharepoint", "label": "SharePoint", "state": "not_configured",
                "configured": false, "sync_mode": "on_demand", "account": null,
                "last_sync": null, "last_item_at": "2026-12-01T08:00:00Z", "items": 5,
                "last_error": null, "sync_minutes": null
            },
            {
                "service": "calendar", "label": "Calendar", "state": "not_synced",
                "configured": true, "sync_mode": "none", "account": "user@example.org",
                "last_sync": null, "last_item_at": null, "items": 3,
                "sync_minutes": null
            },
            {
                "service": "onedrive", "label": "OneDrive", "state": "connected",
                "configured": true, "sync_mode": "change_feed", "account": "user@example.org",
                "last_sync": "2026-12-13T10:00:00Z", "last_item_at": "2026-12-13T09:59:00Z",
                "items": 42, "sync_minutes": 30
            },
            {
                "service": "teams", "label": "Teams", "state": "not_connected",
                "configured": true, "sync_mode": "none", "account": null,
                "last_sync": null, "last_item_at": null, "items": 0,
                "sync_minutes": null
            }
        ]
    })
}

#[derive(Clone, Debug, Default)]
struct Service {
    name: String,
    label: String,
    state: String,
    account: Option<String>,
    last_sync: Option<String>,
    last_item_at: Option<String>,
    items: Option<i64>,
    sync_minutes: Option<i64>,
}

impl Service {
    fn from_value(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
        Some(Self {
            name: text("service")?,
            label: text("label").unwrap_or_default(),
            state: text("state").unwrap_or_else(|| "unknown".to_string()),
            account: text("account"),
            last_sync: text("last_sync"),
            last_item_at: text("last_item_at"),
            items: value.get("items").and_then(Value::as_i64),
            sync_minutes: value.get("sync_minutes").and_then(Value::as_i64),
        })
    }
}

fn status_copy(state: &str) -> &'static str {
    match state {
        "loading" => "Loading…",
        "connected" => "Connected",
        "not_connected" => "Not connected",
        "not_configured" => "Not configured on this deployment",
        "reconnect_required" => "Reconnect required",
        "error" => "Could not load",
        "not_synced" => "Not synced by this deployment",
        "denied" => "Permission denied",
        "unavailable" => "Unavailable",
        "uninitialized" => "Not checked yet",
        _ => "Status unavailable",
    }
}

fn hint_copy(state: &str, service: Option<&Service>) -> Option<&'static str> {
    let key = if state == "not_connected"
        && service.map(|item| item.name.as_str()) == Some("sharepoint")
    {
        "not_connected_sharepoint"
    } else {
        state
    };
    match key {
        "not_configured" => Some("No Microsoft OAuth client is registered for this deployment. Ask an administrator."),
        "not_connected" => Some("Connect the Microsoft account in Settings to sync this service."),
        "not_connected_sharepoint" => Some("Connect SharePoint from Drive › External; the Sites read grant is requested there."),
        "reconnect_required" => Some("The Microsoft grant expired or was revoked. Reconnect the account to resume syncing."),
        "error" => Some("The last sync did not finish. Try again, or reconnect the account."),
        "denied" => Some("Check that the workspace connection grants access to this service, then try again."),
        "not_synced" => Some("This deployment does not sync this service. Only rows imported or created here are shown."),
        _ => None,
    }
}

fn last_sync_of(service: &Service) -> Option<&str> {
    match (&service.last_sync, &service.last_item_at) {
        (None, other) => other.as_deref(),
        (Some(sync), None) => Some(sync.as_str()),
        (Some(sync), Some(item)) => {
            if sync.as_str() >= item.as_str() {
                Some(sync.as_str())
            } else {
                Some(item.as_str())
            }
        }
    }
}

fn format_when(iso: Option<&str>) -> String {
    let value = match iso {
        Some(value) if !value.is_empty() => value,
        _ => return "Never".to_string(),
    };
    if let Some(stripped) = value.strip_suffix('Z') {
        if stripped.contains('.') {
            return format!("{stripped}Z");
        }
        return format!("{stripped}.000Z");
    }
    value.to_string()
}

fn items_text(service: &Service) -> String {
    match service.items {
        Some(count) => format!("{count} items"),
        None => String::new(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum ServicesFixture {
    Default,
    Payload(Value),
    Null,
}

#[derive(Clone, Debug)]
pub(super) struct BootOptions {
    pub(super) services: ServicesFixture,
    pub(super) sync_error: Option<String>,
    pub(super) sync_applied: Option<bool>,
}

impl Default for BootOptions {
    fn default() -> Self {
        Self {
            services: ServicesFixture::Default,
            sync_error: None,
            sync_applied: None,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Feedback {
    pub(super) app: String,
    pub(super) message: String,
    pub(super) kind: String,
}

pub(super) struct O365App {
    services: HashMap<String, Service>,
    services_loaded: bool,
    pub(super) stat_values: HashMap<String, String>,
    pub(super) feedback: Vec<Feedback>,
    pub(super) drive_select_value: String,
    options: BootOptions,
}

impl O365App {
    pub(super) fn boot(options: BootOptions) -> Self {
        let mut app = Self {
            services: HashMap::new(),
            services_loaded: false,
            stat_values: HashMap::new(),
            feedback: Vec::new(),
            drive_select_value: String::new(),
            options,
        };
        app.load_services();
        app
    }

    fn api_call(&self, url: &str) -> Value {
        if url.ends_with("/api/o365/services") {
            return match &self.options.services {
                ServicesFixture::Default => services_payload(),
                ServicesFixture::Payload(value) => value.clone(),
                ServicesFixture::Null => Value::Null,
            };
        }
        if url.ends_with("/api/o365/settings") {
            return json!({
                "connected": true,
                "account": "user@example.org",
                "last_sync": "2026-12-13T10:00:00Z"
            });
        }
        if url.ends_with("/api/o365/sync") {
            let error = match &self.options.sync_error {
                Some(message) => Value::String(message.clone()),
                None => Value::Null,
            };
            return json!({"provider": "onedrive", "upserted": 2, "error": error});
        }
        if url.ends_with("/api/o365/settings/sync") {
            return json!({"applied": self.options.sync_applied.unwrap_or(true)});
        }
        Value::Array(Vec::new())
    }

    fn show_feedback(&mut self, message: &str, kind: &str) {
        self.feedback.push(Feedback {
            app: "o365".to_string(),
            message: message.to_string(),
            kind: kind.to_string(),
        });
    }

    fn load_services(&mut self) {
        let data = self.api_call("/api/o365/services");
        self.services.clear();
        let list = data.get("services").and_then(Value::as_array);
        if let Some(items) = list {
            for item in items {
                if let Some(service) = Service::from_value(item) {
                    self.services.insert(service.name.clone(), service);
                }
            }
            self.services_loaded = true;
        } else {
            self.services_loaded = false;
        }
        self.apply_sync_settings();
        self.update_stats();
    }

    fn apply_sync_settings(&mut self) {
        let wanted = match self.services.get("onedrive").and_then(|service| service.sync_minutes) {
            Some(minutes) => minutes.to_string(),
            None => return,
        };
        for option in ["5", "15", "30", "60"] {
            if option == wanted {
                self.drive_select_value = option.to_string();
            }
        }
    }

    fn stat_value(&self, id: &str, fallback: i64) -> String {
        if let Some(service) = self.services.get(id) {
            if let Some(items) = service.items {
                return items.to_string();
            }
        }
        if self.services_loaded {
            return "—".to_string();
        }
        fallback.to_string()
    }

    fn update_stats(&mut self) {
        self.stat_values = HashMap::new();
        self.stat_values
            .insert("stat-sites".to_string(), self.stat_value("sharepoint", 0));
        self.stat_values
            .insert("stat-events".to_string(), self.stat_value("calendar", 0));
        self.stat_values
            .insert("stat-files".to_string(), self.stat_value("onedrive", 0));
        self.stat_values
            .insert("stat-teams".to_string(), self.stat_value("teams", 0));
    }

    fn info_for(&self, id: &str) -> (String, Option<&Service>) {
        if let Some(service) = self.services.get(id) {
            return (service.state.clone(), Some(service));
        }
        ("unknown".to_string(), None)
    }

    pub(super) fn bar_text(&self, id: &str) -> String {
        let (state, service) = self.info_for(id);
        let mut text = status_copy(&state).to_string();
        if let Some(service) = service {
            text.push(' ');
            text.push_str(&items_text(service));
            text.push_str(&format!(
                " Last Sync: {}",
                format_when(last_sync_of(service))
            ));
        } else {
            text.push_str(" Last Sync: Never");
        }
        text.push_str(" Refresh this tab");
        if let Some(hint) = hint_copy(&state, service) {
            text.push(' ');
            text.push_str(hint);
        }
        text
    }

    pub(super) fn settings_services_text(&self) -> String {
        if !self.services_loaded || self.services.is_empty() {
            return "Status unavailable".to_string();
        }
        let mut rows = Vec::new();
        for id in ["onedrive", "sharepoint", "calendar", "teams"] {
            if let Some(service) = self.services.get(id) {
                let label = if service.label.is_empty() {
                    id
                } else {
                    service.label.as_str()
                };
                let mut detail = Vec::new();
                if let Some(account) = &service.account {
                    detail.push(account.clone());
                }
                if service.items.is_some() {
                    detail.push(items_text(service));
                }
                detail.push(format!(
                    "Last Sync: {}",
                    format_when(last_sync_of(service))
                ));
                rows.push(format!(
                    "{label} {} {}",
                    status_copy(&service.state),
                    detail.join(" · ")
                ));
            }
        }
        rows.join(" ")
    }

    pub(super) fn sync_now(&mut self) {
        self.show_feedback("Syncing…", "success");
        let data = self.api_call("/api/o365/sync");
        let failed = match data.get("error") {
            Some(Value::String(message)) => !message.is_empty(),
            Some(Value::Null) | None => false,
            Some(_) => true,
        };
        if failed {
            self.show_feedback(
                "Sync did not complete. Check the connection and try again.",
                "error",
            );
        } else {
            self.show_feedback("Sync complete.", "success");
        }
        self.load_services();
    }

    pub(super) fn update_sync(&mut self, sync_type: &str, frequency: i64) {
        let data = self.api_call("/api/o365/settings/sync");
        let applied = data.get("applied").and_then(Value::as_bool).unwrap_or(false);
        if !applied {
            self.show_feedback("This setting is not available for this service.", "error");
        } else {
            self.show_feedback(
                &format!("Sync frequency updated for {sync_type} ({frequency})."),
                "success",
            );
        }
        self.load_services();
    }
}
