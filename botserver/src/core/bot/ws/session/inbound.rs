use std::sync::Arc;

use axum::extract::ws::Message;
use botcore::shared::state::AppState;
use futures_util::SinkExt;
use serde_json::Value;
use uuid::Uuid;

use super::{resume, run_task, takeover, WsSender};
use crate::core::bot::runs::bus;

/// One inbound text frame plus everything the handlers need from the socket.
pub(super) struct Inbound<'a> {
    pub(super) ws_sender: &'a WsSender,
    pub(super) state: &'a Arc<AppState>,
    pub(super) bot_uuid: Uuid,
    pub(super) session_id: Uuid,
    pub(super) user_id: Uuid,
    pub(super) bot_name: &'a str,
    pub(super) thread_id: &'a str,
    pub(super) start_bas_ran: &'a mut bool,
    pub(super) text: String,
}

pub(super) async fn handle(frame: Inbound<'_>) {
    let Inbound {
        ws_sender,
        state,
        bot_uuid,
        session_id,
        user_id,
        bot_name,
        thread_id,
        start_bas_ran,
        text,
    } = frame;
    botlog::safe_info!(
        "WS frame received: session={session_id} bytes={}",
        text.len()
    );
    let parsed: Option<Value> = match serde_json::from_str(&text) {
        Ok(v) => Some(v),
        Err(e) => {
            log::debug!("WS inbound frame parse failed: {e}");
            None
        }
    };
    let frame_type = parsed
        .as_ref()
        .and_then(|value| value.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("");

    // #1666 — resume after a reconnect: replay only the frames the client has
    // not seen.
    if frame_type == "run_resume" {
        let after_seq = parsed
            .as_ref()
            .and_then(|value| value.get("last_seq"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        resume::replay(state, ws_sender, bot_uuid, session_id, thread_id, after_seq).await;
        return;
    }

    if frame_type == "run_cancel" {
        bus::bus().cancel(thread_id);
        let ack = serde_json::json!({
            "type": "run_cancelled",
            "session_id": session_id,
        });
        if let Err(e) = ws_sender
            .lock()
            .await
            .send(Message::Text(ack.to_string()))
            .await
        {
            botlog::safe_warn!("run cancel ack send failed: {e}");
        }
        return;
    }

    if frame_type == "run_takeover" {
        takeover::handle(
            ws_sender,
            state,
            bot_uuid,
            user_id,
            session_id,
            thread_id,
            parsed.as_ref(),
        )
        .await;
        return;
    }

    // Receipt: the client clears its retry timer on this frame only, so a turn
    // accepted here is never resent and one dropped by a dying socket is.
    let ack = serde_json::json!({
        "type": "message_received",
        "session_id": session_id,
        "message_id": parsed.as_ref()
            .and_then(|value| value.get("message_id"))
            .filter(|id| id.is_number() || id.as_str().is_some_and(|text| !text.is_empty() && text.len() <= 128)),
    });
    if let Err(e) = ws_sender
        .lock()
        .await
        .send(Message::Text(ack.to_string()))
        .await
    {
        botlog::safe_warn!("message receipt send failed: {e}");
    }

    // #3089 — a message that names roster agents is a group message: it is
    // refused with a typed frame when a name matches nobody, and otherwise
    // delivered to each named agent in the roster's deterministic order.
    #[cfg(feature = "agent-vm")]
    let agents = match crate::core::bot::ws::roster_route::decide(
        state, bot_uuid, session_id, user_id, &text,
    ) {
        crate::core::bot::ws::roster_route::Outcome::Pass => Vec::new(),
        crate::core::bot::ws::roster_route::Outcome::Refused(frame) => {
            if let Err(e) = ws_sender
                .lock()
                .await
                .send(Message::Text(frame.to_string()))
                .await
            {
                botlog::safe_warn!("roster refusal frame send failed: {e}");
            }
            return;
        }
        crate::core::bot::ws::roster_route::Outcome::Group(turns) => turns,
    };
    #[cfg(not(feature = "agent-vm"))]
    let agents = Vec::new();

    // #1677 — a message sent during a run is steering: queue it, acknowledge
    // and deliver at the next turn boundary instead of interleaving two agents.
    // A card waiting for a decision replaces the turn instead of queueing.
    let run_id = Uuid::new_v4().to_string();
    match bus::bus().admit(thread_id, &text, card_waiting(thread_id).await, &run_id) {
        bus::Admission::Start => {}
        bus::Admission::Steer | bus::Admission::Replace => {
            let queued = serde_json::json!({
                "type": "gb.steering_queued",
                "session_id": session_id,
                "message": "Queued. The agent will pick this up at the next step.",
            });
            if let Err(e) = ws_sender
                .lock()
                .await
                .send(Message::Text(queued.to_string()))
                .await
            {
                botlog::safe_warn!("steering queued notice send failed: {e}");
            }
            return;
        }
    }

    let task_start_bas_ran = *start_bas_ran;
    *start_bas_ran = true;
    run_task::spawn(run_task::RunSpec {
        state: state.clone(),
        bot_uuid,
        session_id,
        user_id,
        bot_name: bot_name.to_string(),
        thread_id: thread_id.to_string(),
        text,
        start_bas_ran: task_start_bas_ran,
        agents,
    });
}

/// Whether the conversation's current run waits on a blocking permission
/// request (a virtual machine card the person has not answered).
#[cfg(feature = "consent")]
async fn card_waiting(thread_id: &str) -> bool {
    let Some(service) = crate::core::bot::consent_gate::shared_service() else {
        return false;
    };
    let run = bus::bus().current_run_id(thread_id);
    botconsent::has_blocking_request(&service, thread_id, run.as_deref()).await
}
