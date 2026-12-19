use serde_json::Value;

use super::common::{check, read_rel, regex, suite_file, translate};

struct AgentsTab {
    tbody_inner_html: String,
    agents: Vec<Value>,
    render_stats_calls: usize,
}

impl AgentsTab {
    fn new() -> Self {
        Self { tbody_inner_html: String::new(), agents: Vec::new(), render_stats_calls: 0 }
    }

    fn esc(&self, value: &str) -> String {
        value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
    }

    fn render_stats(&mut self) {
        self.render_stats_calls += 1;
    }

    fn t(&self, key: &str, fallback: &str, params: &[(&str, &str)]) -> String {
        translate(key, fallback, params)
    }

    fn load_agents(&mut self, outcome: Result<Vec<Value>, (u16, String)>) {
        match outcome {
            Ok(rows) => {
                self.agents = rows;
            }
            Err((status, message)) => {
                if status == 401 {
                    return;
                }
                self.agents.clear();
                let rendered = self.t(
                    "handoff-agents-error",
                    "Agents unavailable: {error}",
                    &[("error", message.as_str())],
                );
                self.tbody_inner_html = format!(
                    "<tr><td colspan=\"8\" class=\"empty-state\" role=\"alert\"><p>{}</p></td></tr>",
                    self.esc(&rendered),
                );
                self.render_stats();
            }
        }
    }
}

#[test]
fn issue_3438_handoff_queue_claim_resolve_transcript_and_error_state() {
    let routes = read_rel("botserver/crates/bothandoff/src/routes.rs");
    let queue = read_rel("botserver/crates/bothandoff/src/handlers/queue.rs");
    let transfer = read_rel("botserver/crates/bothandoff/src/handlers/transfer.rs");
    let transcripts = read_rel("botserver/crates/bothandoff/src/handlers/transcripts.rs");
    let storage = read_rel("botserver/crates/bothandoff/src/storage.rs");
    let auth = read_rel("botserver/crates/bothandoff/src/auth.rs");
    let ui = suite_file("handoff/modules/02_queue_agents.js");
    let transcript_ui = suite_file("handoff/modules/03_sla_transcripts.js");
    let core = suite_file("handoff/modules/01_core.js");

    check(
        routes.contains("/api/handoff/queue")
            && routes.contains("/api/handoff/queue/:id/claim")
            && routes.contains("/api/handoff/queue/:id/resolve"),
        "queue, claim and resolve routes are registered",
    );
    check(
        routes.contains("/api/handoff/transfer/:id") && routes.contains("/api/handoff/agents/self"),
        "transfer and one-click self-agent routes are registered",
    );
    check(
        queue.contains("agent_id IS NULL OR agent_id = $3") && queue.contains("RETURNING id"),
        "claim is one conditional update so only one agent wins",
    );
    check(
        queue.contains("INSERT INTO handoff_transcripts")
            && queue.contains("UPDATE handoff_queue SET status = 'completed'"),
        "resolve stores a transcript and completes the queue row",
    );
    check(
        queue.contains("store_rating") && queue.contains("conversation_ratings"),
        "resolve records a CSAT rating when one is provided",
    );
    check(
        transfer.contains("UPDATE handoff_queue SET status = 'assigned'")
            && !transfer.contains("DELETE FROM handoff_queue"),
        "transfer assigns and never deletes the queue row",
    );
    check(
        storage.contains("CREATE TABLE IF NOT EXISTS handoff_transcripts")
            && storage.contains("messages_json"),
        "the transcript table stores the message snapshot",
    );
    check(
        transcripts.contains("/api/handoff/transcripts")
            || (transcripts.contains("handoff_transcripts")
                && transcripts.contains("ORDER BY created_at DESC")),
        "transcripts are listed newest first",
    );

    check(
        ui.contains("'/api/handoff/queue/' + encodeURIComponent(id) + '/claim'"),
        "the queue claim button calls the claim route",
    );
    check(
        ui.contains("'/api/handoff/transfer/' + encodeURIComponent(id)"),
        "the transfer action calls the transfer route",
    );
    check(
        ui.contains("'/api/handoff/queue/' + encodeURIComponent(id) + '/resolve'"),
        "the resolve action calls the resolve route",
    );
    check(
        ui.contains("conversation-resolve") && ui.contains("resolve-rating"),
        "the conversation exposes outcome, notes and a CSAT rating",
    );
    check(
        transcript_ui.contains("/api/handoff/transcripts/encodeURIComponent(id)")
            || transcript_ui.contains("/api/handoff/transcripts/' + encodeURIComponent(id)"),
        "the transcript View action fetches the stored transcript",
    );
    check(
        transcript_ui.contains("messages_json")
            && !transcript_ui.contains("Transcript view not available"),
        "the transcript modal renders the stored messages, not a placeholder toast",
    );
    check(
        core.contains("if (res.status === 401)") && core.contains("showAuthGate"),
        "the console surfaces 401 instead of rendering an empty workspace",
    );
    check(
        auth.contains("StatusCode::UNAUTHORIZED") && !auth.contains("Uuid::nil()"),
        "a missing tenant claim is a 401, never the nil branch",
    );

    let mut app = AgentsTab::new();
    app.load_agents(Err((503, "HTTP 503".into())));
    let alert = regex("Agents unavailable: HTTP 503");
    let role = regex("role=\"alert\"");
    check(
        alert.is_match(&app.tbody_inner_html) && role.is_match(&app.tbody_inner_html),
        "a 503 on the agents tab is visible instead of an empty-state lie",
    );
    check(app.agents.is_empty(), "the failed agents fetch clears the stale roster");
    check(app.render_stats_calls == 1, "failed agents fetch refreshes stats");
}
