use std::sync::Arc;

use botcore::shared::state::AppState;
use tokio::sync::mpsc;
use uuid::Uuid;

use super::bus_sink::{AgentStamp, RunBusSink};
use crate::core::bot::pipeline::{self, SessionIdentity};
use crate::core::bot::runs::bus;
use crate::core::bot::ws::agent_turn::AgentTurn;

/// Everything a background turn needs; built by the inbound frame handler.
pub(super) struct RunSpec {
    pub(super) state: Arc<AppState>,
    pub(super) bot_uuid: Uuid,
    pub(super) session_id: Uuid,
    pub(super) user_id: Uuid,
    pub(super) bot_name: String,
    pub(super) thread_id: String,
    pub(super) text: String,
    pub(super) start_bas_ran: bool,
    /// Agents that answer this message, in delivery order (#3089). Empty for a
    /// normal single turn; the socket layer fills it from the roster plan.
    pub(super) agents: Vec<AgentTurn>,
}

pub(super) fn spawn(spec: RunSpec) {
    let RunSpec {
        state,
        bot_uuid,
        session_id,
        user_id,
        bot_name,
        thread_id,
        text,
        start_bas_ran,
        agents,
    } = spec;
    tokio::spawn(async move {
        let watch = pipeline::turn_watch::TurnWatch::new(session_id);
        // A group message is the same user turn answered by each addressed
        // agent, one after the other, so the transcript keeps the order.
        let original_text = text.clone();
        let mut pending_agents = agents;
        let mut current_agent = if pending_agents.is_empty() {
            None
        } else {
            Some(pending_agents.remove(0))
        };
        let mut next_text = Some(text);
        let mut first_turn = true;
        let mut task_start_bas_ran = start_bas_ran;
        while let Some(turn_text) = next_text {
            if !first_turn {
                let next_run = Uuid::new_v4().to_string();
                bus::bus().start(&thread_id, &next_run);
            }
            let bus_sink = match current_agent.as_ref() {
                Some(agent) => {
                    RunBusSink::new(session_id, state.clone()).with_agent(AgentStamp::of(agent))
                }
                None => RunBusSink::new(session_id, state.clone()),
            };
            let sink = watch.sink(&bus_sink);
            let identity = SessionIdentity {
                sink: &sink,
                state: &state,
                bot_uuid,
                session_id,
                user_id,
                bot_name: &bot_name,
                // Placeholder only: `process_message_internal` re-resolves the
                // chat Agent/VM switch per turn (payload or stored session value)
                // before any pipeline stage or tool can dispatch a workspace run.
                agent_vm_enabled: true,
            };
            let (closed_tx, mut task_rx) = mpsc::channel::<botlib::models::BotResponse>(1);
            drop(closed_tx);
            let turn = pipeline::process_message_internal(
                &identity,
                &mut task_rx,
                &mut task_start_bas_ran,
                &turn_text,
            );
            // A turn stuck before the model call already got its timeout frame.
            let Some(result) = watch.run(&identity, turn).await else {
                bus::bus().finish(&thread_id, botevents::RunState::Failed);
                break;
            };
            match result {
                Ok(()) => bus::bus().finish(&thread_id, botevents::RunState::Succeeded),
                Err(error) => {
                    log::error!("pipeline task failed: {error}");
                    // #2360 — propagate a structured terminal failure so the UI
                    // can offer retry without scraping prose.
                    let err_msg = "Sorry, something went wrong while processing your message. Please try again.";
                    {
                        let sm = state.session_manager.clone();
                        if let Err(e) =
                            sm.save_message(session_id, user_id, 2, err_msg, 2)
                        {
                            log::warn!("terminal error reply not persisted: {e}");
                        }
                    }
                    let err_frame = serde_json::json!({
                        "bot_id": bot_uuid.to_string(),
                        "user_id": user_id.to_string(),
                        "session_id": session_id.to_string(),
                        "channel": "web",
                        "content": err_msg,
                        "message_type": botlib::message_types::MessageType::BOT_RESPONSE,
                        "is_complete": true,
                        "is_error": true,
                        "error": true,
                        "retryable": true,
                        "status": "failed",
                        "turn_status": "failed",
                        "suggestions": [],
                        "switchers": [],
                        "context_length": 0,
                        "context_max_length": 0,
                    });
                    if let Err(e) =
                        crate::core::bot::pipeline::ChannelSink::send_raw_json(&sink, &err_frame)
                            .await
                    {
                        log::warn!("terminal error frame send failed: {e}");
                    }
                    bus::bus().finish(&thread_id, botevents::RunState::Failed);
                    break;
                }
            }
            // A group message hands the floor to the next agent before any
            // steering text: the plan is answered in order, as a whole.
            if current_agent.is_some() && !pending_agents.is_empty() {
                current_agent = Some(pending_agents.remove(0));
                next_text = Some(original_text.clone());
            } else {
                // Deliver steering at the turn boundary, also after a stop (a
                // message that replaced a turn waiting on a permission card).
                // The queued text is processed exactly once.
                current_agent = None;
                next_text = bus::bus().take_next_turn(&thread_id);
            }
            first_turn = false;
        }
    });
}
