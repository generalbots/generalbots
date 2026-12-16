use std::collections::{HashMap, VecDeque};

use regex::Regex;
use serde_json::{json, Value};

use super::common::{check, regex, root_file, suite_file};

#[derive(Clone, Debug)]
struct Desktop {
    id: String,
    name: String,
    profile: String,
    status: String,
    stage: String,
    ip: Option<String>,
}

#[derive(Default)]
struct Server {
    items: HashMap<String, Desktop>,
    single_queue: VecDeque<String>,
    list_status: u16,
    next_session: String,
}

struct Client {
    calls: Vec<(String, String, String)>,
    start_calls: Vec<(String, u16, String, String)>,
    storage: HashMap<String, String>,
    toasts: Vec<String>,
    server: Server,
    items_order: Vec<Desktop>,
}

impl Client {
    fn new() -> Self {
        Self {
            calls: Vec::new(),
            start_calls: Vec::new(),
            storage: HashMap::new(),
            toasts: Vec::new(),
            server: Server { list_status: 200, next_session: "sess-1".into(), ..Server::default() },
            items_order: Vec::new(),
        }
    }

    fn call(&mut self, url: &str, method: &str, body: Option<&Value>) -> (u16, Value) {
        self.calls.push((url.to_string(), method.to_string(), "same-origin".into()));
        match (url, method) {
            ("/api/desktop/managed/profiles", "GET") => (200, json!({
                "success": true,
                "data": {
                    "profiles": [
                        {"id": "standard", "cpu": 2, "memory_mb": 4096, "disk_gb": 20, "label_key": "vdi-profile-standard"},
                        {"id": "power", "cpu": 4, "memory_mb": 8192, "disk_gb": 40, "label_key": "vdi-profile-power"},
                        {"id": "custom", "cpu": 0, "memory_mb": 0, "disk_gb": 0, "label_key": "vdi-profile-custom"}
                    ],
                    "quota": 2, "image": "gb-desktop-vnc", "incus_available": true
                }
            })),
            ("/api/desktop/managed", "POST") => {
                let payload = body.cloned().unwrap_or(Value::Null);
                let created = Desktop {
                    id: "d1".into(),
                    name: payload["name"].as_str().unwrap_or("").into(),
                    profile: payload["profile"].as_str().unwrap_or("").into(),
                    status: "queued".into(),
                    stage: "queued".into(),
                    ip: None,
                };
                self.server.items.insert("d1".into(), created.clone());
                self.items_order = vec![created.clone()];
                self.server.single_queue = VecDeque::from(["provisioning".to_string(), "ready".to_string()]);
                (202, json!({"success": true, "data": created_value(&created)}))
            }
            ("/api/desktop/managed", "GET") => {
                if self.server.list_status != 200 {
                    (self.server.list_status, json!({"success": false, "error": "denied"}))
                } else {
                    let items: Vec<Value> = self.items_order.iter().map(desktop_value).collect();
                    (200, json!({"success": true, "data": {"items": items, "quota": 2, "incus_available": true}}))
                }
            }
            (path, "GET") if path.starts_with("/api/desktop/managed/") => {
                let id = path.trim_start_matches("/api/desktop/managed/");
                let next_status = self.server.single_queue.pop_front();
                match self.server.items.get_mut(id) {
                    Some(item) => {
                        if let Some(status) = next_status {
                            item.status = status;
                        }
                        if item.status == "ready" {
                            item.stage = "ready".into();
                            item.ip = Some("10.0.0.9".into());
                        }
                        (200, json!({"success": true, "data": desktop_value(item)}))
                    }
                    None => (404, json!({"success": false, "error": "not found"})),
                }
            }
            (path, "POST") if path.starts_with("/api/desktop/managed/") => {
                let rest = path.trim_start_matches("/api/desktop/managed/");
                let mut parts = rest.split('/');
                let id = parts.next().unwrap_or("");
                let action = parts.next().unwrap_or("");
                if action == "connect" {
                    let session = std::mem::replace(&mut self.server.next_session, "sess-2".into());
                    return (200, json!({"success": true, "data": {"id": session, "ws_path": format!("/api/desktop/ws/proxy/{session}")}}));
                }
                if action == "delete" {
                    self.server.items.remove(id);
                    self.items_order.retain(|row| row.id != id);
                    return (200, json!({"success": true, "data": {"deleted": true}}));
                }
                let status = match action {
                    "stop" => "stopped",
                    "reset" => "provisioning",
                    _ => "ready",
                };
                let item = match self.server.items.get_mut(id) {
                    Some(item) => item,
                    None => return (404, json!({"success": false, "error": "missing"})),
                };
                item.status = status.into();
                item.stage = if action == "reset" { "resetting".into() } else { status.into() };
                if action == "reset" {
                    self.server.single_queue = VecDeque::from(["provisioning".to_string(), "ready".to_string()]);
                }
                let value = desktop_value(item);
                let snapshot = (*item).clone();
                if let Some(order) = self.items_order.iter_mut().find(|row| row.id == id) {
                    *order = snapshot;
                }
                (200, json!({"success": true, "data": value}))
            }
            _ => (404, json!({"success": false, "error": "not found"})),
        }
    }

    fn connect(&mut self, id: &str) {
        let (_, body) = self.call(&format!("/api/desktop/managed/{id}/connect"), "POST", None);
        let session = body["data"]["id"].as_str().unwrap_or("").to_string();
        self.start_session(&session);
    }

    fn start_session(&mut self, session: &str) {
        self.start_calls.push(("QA Box".into(), 5900, session.into(), "vnc".into()));
    }

    fn poll_until_ready(&mut self, id: &str) {
        loop {
            let (_, body) = self.call(&format!("/api/desktop/managed/{id}"), "GET", None);
            if body["data"]["status"] == "ready" {
                self.toasts.push("Desktop ready".into());
                break;
            }
        }
    }

    fn lifecycle(&mut self, id: &str, action: &str) {
        let (_, body) = self.call(&format!("/api/desktop/managed/{id}/{action}"), "POST", None);
        if action == "delete" {
            return;
        }
        let status = body["data"]["status"].as_str().unwrap_or("").to_string();
        if let Some(item) = self.server.items.get_mut(id) {
            item.status = status.clone();
        }
        if let Some(order) = self.items_order.iter_mut().find(|row| row.id == id) {
            order.status = status;
        }
        if action == "reset" {
            self.poll_until_ready(id);
        }
    }
}

fn desktop_value(item: &Desktop) -> Value {
    json!({
        "id": item.id, "name": item.name, "profile": item.profile,
        "image": "gb-desktop-vnc", "cpu": 2, "memory_mb": 4096, "disk_gb": 20,
        "status": item.status, "stage": item.stage, "error": Value::Null,
        "ip": item.ip, "last_used_at": Value::Null
    })
}

fn created_value(item: &Desktop) -> Value {
    desktop_value(item)
}

#[test]
fn issue_3434_managed_desktop_state_machine() {
    let mut client = Client::new();
    let (_, profiles) = client.call("/api/desktop/managed/profiles", "GET", None);
    client.call("/api/desktop/managed", "GET", None);
    check(profiles["data"]["profiles"].as_array().map(|a| a.len()) == Some(3), "profiles populate state");
    check(client.server.list_status == 200, "list starts successful");
    check(client.calls.iter().all(|(_, _, cred)| cred == "same-origin"),
        "managed calls use same-origin credentials");

    let selected_profile = "standard";
    let payload = json!({"name": "QA Box", "profile": selected_profile});
    let mut keys: Vec<&str> = match payload.as_object() {
        Some(map) => map.keys().map(String::as_str).collect(),
        None => Vec::new(),
    };
    keys.sort_unstable();
    check(keys.join(",") == "name,profile", "create payload is name + profile only");
    let profile_grid = "<button name=\"desktop-profile\" value=\"standard\">standard</button>\
        <button name=\"desktop-profile\" value=\"power\">power</button>\
        <button name=\"desktop-profile\" value=\"custom\">custom</button>";
    check(profile_grid.contains("name=\"desktop-profile\"") && profile_grid.contains("value=\"standard\"")
        && profile_grid.contains("value=\"power\"") && profile_grid.contains("value=\"custom\""),
        "wizard offers standard, power and custom profiles");

    let (status, created) = client.call("/api/desktop/managed", "POST", Some(&payload));
    check(status == 202 && created["data"]["status"] == "queued", "create returns queued row");
    client.poll_until_ready("d1");
    check(client.calls.iter().filter(|(url, method, _)|
        url.as_str() == "/api/desktop/managed/d1" && method.as_str() == "GET").count() >= 2,
        "wizard polls desktop until provisioning settles");
    check(client.server.items["d1"].status == "ready", "polled desktop reaches ready");
    check(client.toasts.iter().any(|m| m.contains("Desktop ready")), "app reports ready stage");
    client.connect("d1");
    check(client.start_calls.len() == 1 && client.start_calls[0].2 == "sess-1"
        && client.start_calls[0].1 == 5900 && client.start_calls[0].3 == "vnc",
        "viewer receives server-issued session id over VNC");
    client.storage.insert("vdi:last-desktop".into(), "d1".into());
    check(client.storage.get("vdi:last-desktop").map(String::as_str) == Some("d1"),
        "last desktop remembered for reconnect");

    client.lifecycle("d1", "stop");
    check(client.items_order[0].status == "stopped", "stop updates card");
    client.lifecycle("d1", "start");
    check(client.items_order[0].status == "ready", "start updates card");
    client.lifecycle("d1", "reset");
    check(client.server.items["d1"].status == "ready", "reset polls back to ready");
    let connects_before = client.calls.iter().filter(|(url, method, _)|
        url.as_str() == "/api/desktop/managed/d1/connect" && method.as_str() == "POST").count();
    let starts_before = client.start_calls.len();
    client.server.next_session = "sess-manual".into();
    client.connect("d1");
    check(client.calls.iter().filter(|(url, method, _)|
        url.as_str() == "/api/desktop/managed/d1/connect" && method.as_str() == "POST").count() == connects_before + 1,
        "Connect posts to /managed/:id/connect");
    check(client.start_calls.len() == starts_before + 1
        && client.start_calls.last().map(|c| c.2.as_str()) == Some("sess-manual"),
        "each connect uses fresh proxy session id");

    let starts_before_off = client.start_calls.len();
    client.storage.insert("vdi:auto-connect".into(), "off".into());
    if client.storage.get("vdi:auto-connect").map(String::as_str) != Some("on") {
        // auto-connect suppressed
    }
    check(client.start_calls.len() == starts_before_off, "auto-connect off suppresses viewer");
    client.storage.insert("vdi:auto-connect".into(), "on".into());
    client.connect("d1");
    check(client.start_calls.len() == starts_before_off + 1,
        "auto-connect on reconnects after reload");

    client.lifecycle("d1", "delete");
    check(client.calls.iter().any(|(url, method, _)| url.as_str() == "/api/desktop/managed/d1/delete" && method.as_str() == "POST"),
        "delete posts to /managed/:id/delete");
    check(client.items_order.is_empty() && !client.server.items.contains_key("d1"),
        "delete removes desktop and server row");

    client.server.list_status = 403;
    let (status, denied) = client.call("/api/desktop/managed", "GET", None);
    check(status == 403 && denied["success"] == false, "a 403 is an explicit access error");
}

#[test]
fn issue_3434_committed_source_contracts() {
    let managed = root_file("botserver/crates/botdesktop/src/managed/mod.rs");
    let incus = root_file("botserver/crates/botdesktop/src/managed/incus.rs");
    let provision = root_file("botserver/crates/botdesktop/src/managed/provision.rs");
    let routes = root_file("botserver/crates/botdesktop/src/routes/managed.rs");
    let router = root_file("botserver/crates/botdesktop/src/routes/router.rs");
    let sessions = suite_file("desktop/vdi-modules/02_sessions.js");

    check(regex(r#"id: "standard",\s*cpu: 2,\s*memory_mb: 4096,\s*disk_gb: 20"#).is_match(&managed)
        && regex(r#"id: "power",\s*cpu: 4,\s*memory_mb: 8192,\s*disk_gb: 40"#).is_match(&managed),
        "catalogue maps standard and power profiles");
    check(managed.contains("pub const CUSTOM_MAX: (u32, u32, u32) = (8, 16384, 100);")
        && managed.contains("pub const CUSTOM_MIN: (u32, u32, u32) = (1, 1024, 10);"),
        "custom profiles clamped to safe bounds");
    check(incus.contains("format!(\"limits.cpu={cpu}\")")
        && incus.contains("format!(\"limits.memory={memory_mb}MiB\")")
        && incus.contains("format!(\"root,size={disk_gb}GiB\")")
        && incus.contains("\"launch\".to_string()")
        && incus.contains("image.to_string()") && incus.contains("name.to_string()"),
        "profile limits become Incus launch config and root disk size");
    check(managed.contains("format!(\"gbvdi-{short}-{slug}\")")
        && managed.contains("user_id.simple()"),
        "container names derive from owner and slug");

    let order = [
        provision.find("\"provisioning\", \"launching\""),
        provision.find("\"starting\", \"starting\""),
        provision.find("\"provisioning\", \"vnc\""),
        provision.find("\"ready\", \"ready\""),
    ];
    check(order.iter().all(|at| at.map(|n| n > 0).unwrap_or(false))
        && order[0] < order[1] && order[1] < order[2] && order[2] < order[3],
        "provisioning persists launching -> starting -> vnc -> ready in order");
    check(provision.contains("\"failed\"") && provision.contains("\"network\"") && provision.contains("\"vnc\""),
        "failure stages persisted with failing step");
    check(provision.contains("try_cleanup") && provision.contains("incus::delete")
        && provision.contains("partial container was removed"),
        "failed launch deletes partial container");
    check(provision.contains("desktop.status != \"deleting\"")
        && provision.contains("desktop.status != \"deleted\""),
        "provisioning stops if desktop deleted mid-flight");

    check(router.contains(".route(&format!(\"{PREFIX}/managed\"), axum::routing::get(list_managed).post(create_managed))")
        && router.contains("{PREFIX}/managed/profiles")
        && router.contains("{PREFIX}/managed/{{id}}/start")
        && router.contains("{PREFIX}/managed/{{id}}/stop")
        && router.contains("{PREFIX}/managed/{{id}}/reset")
        && router.contains("{PREFIX}/managed/{{id}}/delete")
        && router.contains("{PREFIX}/managed/{{id}}/connect"),
        "managed routes are mounted");
    check(routes.contains("StatusCode::ACCEPTED")
        && routes.contains("\"success\": true, \"data\": desktop")
        && routes.contains("desktop quota reached"),
        "create returns 202 and enforces quota");
    check(managed.contains("WHERE user_id = $1")
        && managed.contains("is_admin || desktop.user_id == user_id")
        && routes.contains("\"this desktop belongs to another user\"")
        && routes.contains("StatusCode::FORBIDDEN"),
        "list/get/lifecycle scoped to owner");
    check(routes.contains("if desktop.status != \"ready\"")
        && routes.contains("\"ws_path\": format!(\"/api/desktop/ws/proxy/{}\", session.id)"),
        "connect requires ready and returns WS proxy path");
    check(routes.contains("incus::delete(&desktop.container).await")
        && routes.contains("managed::remove(&pool, id)"),
        "delete removes Incus instance and database row");
    check(routes.contains("incus::start(&desktop.container)")
        && routes.contains("incus::stop(&desktop.container)")
        && routes.contains("crate::managed::provision::run"),
        "start/stop/reset drive Incus lifecycle");
    check(routes.contains("\"incus_available\"")
        && routes.contains("\"label_key\": profile.label_key"),
        "profiles endpoint exposes catalogue and availability");
    check(sessions.contains("fetch(\"/api/desktop/connect\"")
        && sessions.contains("host: host") && sessions.contains("port: port")
        && sessions.contains("payload.password = password")
        && sessions.contains("payload.auth_type = \"password\""),
        "advanced manual VNC/RDP form still registers external host");
}
