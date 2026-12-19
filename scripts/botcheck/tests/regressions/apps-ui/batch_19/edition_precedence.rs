use serde_json::Value;
use std::collections::BTreeMap;

const ALL: [&str; 3] = ["cloud", "desktop", "os"];
pub(crate) const OS_IDS: [&str; 8] = [
    "os-network",
    "os-power",
    "os-display",
    "os-sound",
    "os-keyboard",
    "os-storage-reset",
    "os-users",
    "os-diagnostics",
];

#[derive(Clone)]
struct NodeDef {
    id: &'static str,
    editions: &'static [&'static str],
    scope: &'static str,
    depth: &'static str,
    control: &'static str,
}

fn node_def(id: &str) -> Option<NodeDef> {
    match id {
        "profile" => Some(NodeDef {
            id: "profile",
            editions: &ALL,
            scope: "personal",
            depth: "essential",
            control: "",
        }),
        "billing" => Some(NodeDef {
            id: "billing",
            editions: &["cloud"],
            scope: "personal",
            depth: "advanced",
            control: "",
        }),
        "dns" => Some(NodeDef {
            id: "dns",
            editions: &["cloud", "os"],
            scope: "admin",
            depth: "advanced",
            control: "",
        }),
        id if OS_IDS.contains(&id) => Some(NodeDef {
            id: "os",
            editions: &["os"],
            scope: "admin",
            depth: "advanced",
            control: "shell",
        }),
        _ => None,
    }
}

struct NavItem {
    id: String,
    hidden: bool,
    attrs: BTreeMap<String, String>,
}

impl NavItem {
    fn new(id: &str) -> Self {
        let mut attrs = BTreeMap::new();
        attrs.insert("href".to_string(), format!("#{id}"));
        Self {
            id: id.to_string(),
            hidden: false,
            attrs,
        }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.attrs.get(key).map(String::as_str)
    }
}

#[derive(Clone)]
struct PendingFetch {
    url: String,
    outcome: FetchOutcome,
}

fn is_visible_for(id: &str, edition: &str, admin: bool, preview: bool) -> bool {
    let Some(node) = node_def(id) else {
        return true;
    };
    if !node.editions.contains(&edition) {
        return false;
    }
    if node.control == "shell" && edition != "os" && edition != "desktop" {
        return false;
    }
    if node.scope == "admin" && !admin {
        return false;
    }
    if node.scope == "admin" {
        return true;
    }
    if node.depth == "advanced" && !preview {
        return false;
    }
    true
}

#[derive(Clone)]
pub(crate) enum FetchOutcome {
    Body(Value),
    Reject(String),
    NotFound,
}

pub(crate) struct Host {
    product_config: Option<Value>,
    tauri: Option<Value>,
    storage: BTreeMap<String, String>,
    nav: Vec<NavItem>,
    pub(crate) body_attrs: BTreeMap<String, String>,
    pub(crate) calls: Vec<String>,
    pub(crate) logs: Vec<String>,
    profile: Option<Value>,
    profile_asked: bool,
    pending: Vec<PendingFetch>,
    fetch_routes: BTreeMap<String, FetchOutcome>,
}

impl Host {
    pub(crate) fn load(
        ids: &[&str],
        product_config: Option<Value>,
        tauri: Option<Value>,
        storage: &[(&str, &str)],
        fetch: &[(&str, FetchOutcome)],
    ) -> Self {
        let mut host = Self {
            product_config,
            tauri,
            storage: storage
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
            nav: ids.iter().map(|id| NavItem::new(id)).collect(),
            body_attrs: BTreeMap::new(),
            calls: Vec::new(),
            logs: Vec::new(),
            profile: None,
            profile_asked: false,
            pending: Vec::new(),
            fetch_routes: fetch
                .iter()
                .map(|(url, outcome)| (url.to_string(), outcome.clone()))
                .collect(),
        };
        host.resolve_product_profile();
        host
    }

    fn preview_stored(&self) -> bool {
        self.storage.get("gb-preview-mode").map(String::as_str) == Some("1")
    }

    fn profile_answers(candidate: &Value) -> bool {
        let Some(map) = candidate.as_object() else {
            return false;
        };
        map.contains_key("edition")
            || map.get("shell_mode") == Some(&Value::Bool(true))
            || map.get("no_security") == Some(&Value::Bool(true))
            || map.get("desktop") == Some(&Value::Bool(true))
            || map.get("desktop_local") == Some(&Value::Bool(true))
            || map.get("is_desktop") == Some(&Value::Bool(true))
    }

    fn product_profile(&self) -> Option<&Value> {
        if let Some(config) = self.product_config.as_ref() {
            if Self::profile_answers(config) {
                return Some(config);
            }
        }
        if let Some(profile) = self.profile.as_ref() {
            if Self::profile_answers(profile) {
                return Some(profile);
            }
        }
        None
    }

    fn tauri_present(&self) -> bool {
        match self.tauri.as_ref() {
            None => false,
            Some(Value::Bool(true)) => true,
            Some(Value::Object(map)) => map.get("available") != Some(&Value::Bool(false)),
            Some(_) => true,
        }
    }

    pub(crate) fn edition(&self) -> String {
        if let Some(product) = self.product_profile() {
            let declared = product
                .get("edition")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_lowercase();
            if declared == "cloud" || declared == "desktop" || declared == "os" {
                return declared;
            }
            if product.get("shell_mode") == Some(&Value::Bool(true))
                || product.get("no_security") == Some(&Value::Bool(true))
            {
                return "os".to_string();
            }
            if product.get("desktop") == Some(&Value::Bool(true))
                || product.get("desktop_local") == Some(&Value::Bool(true))
                || product.get("is_desktop") == Some(&Value::Bool(true))
            {
                return "desktop".to_string();
            }
            return "cloud".to_string();
        }
        if self.tauri_present() {
            return "desktop".to_string();
        }
        "cloud".to_string()
    }

    fn is_admin(&self) -> bool {
        if let Some(raw) = self.storage.get("gb-user") {
            if let Ok(Value::Object(user)) = serde_json::from_str::<Value>(raw) {
                if let Some(Value::Array(roles)) = user.get("roles") {
                    if !roles.is_empty() {
                        return roles.iter().any(|role| {
                            let value = role.as_str().unwrap_or("").to_lowercase();
                            value.contains("admin") || value.contains("super")
                        });
                    }
                }
                if user.get("is_admin") == Some(&Value::Bool(true)) {
                    return true;
                }
            }
        }
        let flag = self.storage.get("management_is_admin").map(String::as_str);
        flag == Some("true")
    }

    fn resolve_product_profile(&mut self) {
        if self.profile_asked {
            return;
        }
        self.profile_asked = true;
        if self.product_profile().is_some() {
            return;
        }
        let url = "/api/product".to_string();
        self.calls.push(url.clone());
        let outcome = self
            .fetch_routes
            .get(&url)
            .cloned()
            .unwrap_or(FetchOutcome::NotFound);
        self.pending.push(PendingFetch { url, outcome });
    }

    pub(crate) fn settle(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        for item in pending {
            match item.outcome {
                FetchOutcome::Body(payload) => {
                    if Self::profile_answers(&payload) {
                        self.profile = Some(payload);
                        self.apply_nav_visibility();
                    }
                }
                FetchOutcome::Reject(message) => {
                    self.logs
                        .push(format!("product profile {message}"));
                }
                FetchOutcome::NotFound => {
                    self.logs.push(
                        "product profile /api/product answered HTTP 404".to_string(),
                    );
                }
            }
        }
    }

    pub(crate) fn apply_nav_visibility(&mut self) {
        let current = self.edition();
        let admin = self.is_admin();
        let preview = self.preview_stored();
        self.body_attrs
            .insert("data-gb-edition".to_string(), current.clone());
        for item in &mut self.nav {
            let visible = is_visible_for(&item.id, &current, admin, preview);
            item.hidden = !visible;
            item.attrs
                .insert("data-gb-visible".to_string(), visible.to_string());
        }
    }

    fn item(&self, id: &str) -> Option<&NavItem> {
        self.nav.iter().find(|item| item.id == id)
    }

    pub(crate) fn is_hidden(&self, id: &str) -> bool {
        self.item(id).map(|item| item.hidden).unwrap_or(false)
    }

    pub(crate) fn visible_flag(&self, id: &str) -> Option<String> {
        self.item(id)
            .and_then(|item| item.get("data-gb-visible"))
            .map(str::to_string)
    }
}
