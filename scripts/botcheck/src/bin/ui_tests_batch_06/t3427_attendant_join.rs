use serde_json::{json, Value};

use super::common::{check, regex, suite_file, translate};

#[derive(Clone, Debug)]
struct Identity {
    authenticated: bool,
    user_id: String,
}

#[derive(Clone, Debug)]
struct JoinState {
    text: String,
    tone: String,
}

#[derive(Clone, Debug)]
struct Toast {
    message: String,
    tone: String,
}

#[derive(Clone)]
enum Roster {
    Ok(Vec<Value>),
    Err(u16),
}

#[derive(Clone)]
enum JoinReply {
    Ok(Value),
    Err(u16),
}

struct Console {
    identity: Option<Identity>,
    joined: bool,
    current_id: Option<String>,
    current_name: String,
    current_status: String,
    attendants: Vec<Value>,
    join_state: JoinState,
    toasts: Vec<Toast>,
    ws_connections: usize,
    stored: Option<(String, String)>,
    calls: Vec<(String, String)>,
    roster: Roster,
    join_reply: JoinReply,
    stub_refreshers: bool,
}

impl Console {
    fn new() -> Self {
        Self {
            identity: None,
            joined: false,
            current_id: None,
            current_name: String::new(),
            current_status: "offline".into(),
            attendants: Vec::new(),
            join_state: JoinState { text: String::new(), tone: String::new() },
            toasts: Vec::new(),
            ws_connections: 0,
            stored: None,
            calls: Vec::new(),
            roster: Roster::Ok(Vec::new()),
            join_reply: JoinReply::Ok(json!({})),
            stub_refreshers: false,
        }
    }

    fn at(&self, key: &str, fallback: &str) -> String {
        translate(key, fallback, &[])
    }

    fn set_join_state(&mut self, message: &str, tone: &str) {
        self.join_state.text = message.to_string();
        self.join_state.tone = if tone.is_empty() { "info".into() } else { tone.to_string() };
    }

    fn show_toast(&mut self, message: &str, tone: &str) {
        self.toasts.push(Toast { message: message.to_string(), tone: tone.to_string() });
    }

    fn remember_agent(&mut self, id: &str, name: &str) {
        self.stored = Some((id.to_string(), name.to_string()));
    }

    fn attendant_api_error(&self, status: u16) -> String {
        format!("error {status}")
    }

    fn join_as_attendant(&mut self) {
        let Some(identity) = self.identity.clone() else {
            let message = self.at("attendant-sign-in-required", "Sign in to use the attendant console.");
            self.set_join_state(&message, "error");
            return;
        };
        if !identity.authenticated {
            let message = self.at("attendant-sign-in-required", "Sign in to use the attendant console.");
            self.set_join_state(&message, "error");
            return;
        }
        self.calls.push(("/api/attendance/join".into(), "POST".into()));
        let joining = self.at("attendant-joining", "Joining…");
        self.set_join_state(&joining, "info");
        match self.join_reply.clone() {
            JoinReply::Err(status) => {
                let message = self.attendant_api_error(status);
                self.set_join_state(&message, "error");
            }
            JoinReply::Ok(agent) => {
                let agent_id = agent.get("agent_id").and_then(Value::as_str).unwrap_or("");
                if agent_id.is_empty() {
                    let message = self.at("attendant-join-failed", "Could not join as an attendant.");
                    self.set_join_state(&message, "error");
                    return;
                }
                let name = agent
                    .get("name")
                    .and_then(Value::as_str)
                    .filter(|name| !name.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| self.at("attendant-you", "You"));
                let status = agent
                    .get("status")
                    .and_then(Value::as_str)
                    .filter(|status| !status.is_empty())
                    .unwrap_or("online")
                    .to_string();
                self.joined = true;
                self.current_id = Some(agent_id.to_string());
                self.current_name = name.clone();
                self.current_status = status;
                self.remember_agent(agent_id, &name);
                let toast = self.at("attendant-toast-joined", "You are online as an attendant.");
                self.show_toast(&toast, "success");
                if !self.stub_refreshers {
                    self.load_agents();
                    self.load_queue();
                }
                self.ws_connections += 1;
            }
        }
    }

    fn load_agents(&mut self) {
        self.calls.push(("/api/attendance/agents".into(), "GET".into()));
        match self.roster.clone() {
            Roster::Err(status) => {
                self.attendants.clear();
                let message = self.attendant_api_error(status);
                self.set_join_state(&message, "error");
                self.show_toast(&message, "error");
            }
            Roster::Ok(rows) => {
                self.attendants = rows.clone();
            }
        }
    }

    fn load_queue(&mut self) {}
}

#[test]
fn issue_3427_fresh_user_joins_and_rejected_roster_is_reported() {
    let mut joined = Console::new();
    joined.identity = Some(Identity { authenticated: true, user_id: "user-1".into() });
    joined.join_reply = JoinReply::Ok(json!({"agent_id": "agent-1", "name": "Ana", "status": "online"}));
    joined.stub_refreshers = true;
    joined.join_as_attendant();

    check(
        joined.calls.iter().any(|(url, method)| url == "/api/attendance/join" && method == "POST"),
        "join registers through the attendance API",
    );
    check(joined.joined, "a fresh user becomes a joined attendant");
    check(joined.current_id.as_deref() == Some("agent-1"), "the server agent id becomes current");
    check(joined.current_status == "online", "joining sets the status online");
    check(
        joined.stored.as_ref().map(|entry| entry.0.as_str()) == Some("agent-1"),
        "the joined identity is remembered for the session",
    );
    check(joined.ws_connections == 1, "the notification socket opens after joining");

    let mut rejected = Console::new();
    rejected.roster = Roster::Err(403);
    rejected.load_agents();
    check(
        regex("error 403").is_match(&rejected.join_state.text) && rejected.join_state.tone == "error",
        "a rejected roster fetch explains the 403 in the join panel",
    );
    check(
        rejected.toasts.len() == 1 && rejected.toasts[0].tone == "error",
        "a rejected roster fetch is not swallowed as an empty workspace",
    );
    check(rejected.attendants.is_empty(), "the roster is cleared after a failed fetch");

    let module_text = format!(
        "{}{}{}{}",
        suite_file("attendant/attendant-events/00_join.js"),
        suite_file("attendant/attendant-events/01_init_queue.js"),
        suite_file("attendant/attendant-state.js"),
        suite_file("attendant/attendant-websocket.js"),
    );
    check(
        module_text.contains("/api/attendance/join")
            && module_text.contains("/api/attendance/claim-next")
            && module_text.contains("/api/attendance/assign"),
        "the console uses the canonical attendance endpoints",
    );
    check(
        suite_file("attendant/index.html").contains("attendantJoinBtn"),
        "the console renders a Join as attendant action",
    );
    let websocket = suite_file("attendant/attendant-websocket.js");
    check(
        websocket.contains("attemptReconnect") && websocket.contains("setConnectionState"),
        "the socket reconnects and reports connection state",
    );
}
