//! Named-agent routing hook of the chat socket (#3089).
//!
//! A chat message that names roster agents (`@ana @bob review this`) is routed
//! through the roster before the turn starts:
//!
//! - a handle that names nobody, or a disabled agent, is answered with one
//!   typed refusal frame (`code` from `botagent::roster::RosterError`) and no
//!   model turn is spent;
//! - a message that names several agents is delivered to each of them, in the
//!   roster's deterministic turn order, and every frame of each turn carries
//!   `agent_id` / `agent_name` / `agent_role` / `agent_order` so the answer is
//!   attributed to the agent that produced it;
//! - anything else falls through to the normal pipeline untouched, including a
//!   person without a roster and an `@` that is part of an e-mail address.

use std::sync::Arc;

use botcore::shared::state::AppState;
use serde_json::Value;
use uuid::Uuid;

use botagent::roster::routing::{plan, GroupRoute};
use botagent::roster::{PgRosterRepo, RosterError, RosterService};

use super::agent_turn::AgentTurn;

/// What the socket does with one inbound chat message.
pub(super) enum Outcome {
    /// Not addressed to roster agents: run the normal turn.
    Pass,
    /// A relation was addressed that cannot answer: send this typed frame and
    /// skip the model turn.
    Refused(Value),
    /// One or more agents answer, in the plan's order.
    Group(Vec<AgentTurn>),
}

/// The user text of a chat frame, `None` for anything that is not a plain
/// user message (control frames, tool executions, empty text).
fn user_text(frame_text: &str) -> Option<String> {
    let parsed: Value = serde_json::from_str(frame_text).ok()?;
    if parsed.get("type").is_some() {
        return None;
    }
    let message_type = parsed
        .get("message_type")
        .and_then(Value::as_i64)
        .unwrap_or(1);
    if message_type != 1 {
        return None;
    }
    parsed
        .get("text")
        .and_then(Value::as_str)
        .or_else(|| parsed.get("content").and_then(Value::as_str))
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty() && text.contains('@'))
}

/// One typed refusal frame the chat renders like any bot message.
fn refusal_frame(bot_uuid: Uuid, user_id: Uuid, session_id: Uuid, error: &RosterError) -> Value {
    serde_json::json!({
        "type": "gb.agent_refused",
        "bot_id": bot_uuid.to_string(),
        "user_id": user_id.to_string(),
        "session_id": session_id.to_string(),
        "channel": "web",
        "content": error.to_string(),
        "message_type": 2,
        "is_complete": true,
        "error_code": error.code(),
        "refusal": error,
        "suggestions": [],
        "switchers": [],
        "context_length": 0,
        "context_max_length": 0,
    })
}

fn turns(route: &GroupRoute) -> Vec<AgentTurn> {
    route
        .turns
        .iter()
        .map(|turn| AgentTurn {
            agent_id: turn.agent_id,
            agent_name: turn.agent_name.clone(),
            role: turn.role.clone(),
            order: turn.order,
        })
        .collect()
}

/// Decides whether one chat message is a group message of the sender's roster.
pub(super) fn decide(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    session_id: Uuid,
    user_id: Uuid,
    frame_text: &str,
) -> Outcome {
    let Some(text) = user_text(frame_text) else {
        return Outcome::Pass;
    };
    let service = RosterService::new(PgRosterRepo::new(state.conn.clone()));
    let roster = match service.roster(user_id) {
        Ok(roster) => roster,
        Err(error) => {
            // A roster that cannot be read must never block ordinary chat.
            botlog::safe_warn!("roster routing skipped: {error}");
            return Outcome::Pass;
        }
    };
    if roster.list().is_empty() {
        return Outcome::Pass;
    }
    match plan(&roster, &text) {
        Ok(route) if route.is_addressed() => Outcome::Group(turns(&route)),
        Ok(_) => Outcome::Pass,
        Err(error) => {
            botlog::safe_info!(
                "roster routing refused session={session_id} code={}",
                error.code()
            );
            Outcome::Refused(refusal_frame(bot_uuid, user_id, session_id, &error))
        }
    }
}
