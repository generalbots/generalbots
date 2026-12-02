use std::sync::Arc;

use botcore::shared::state::AppState;
use tokio::sync::mpsc;
use uuid::Uuid;

use super::bus_sink::RunBusSink;
use crate::core::bot::pipeline::{self, SessionIdentity};
use crate::core::bot::runs::bus;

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
    } = spec;
    tokio::spawn(async move {
        let bus_sink = RunBusSink::new(session_id, state.clone());
        let watch = pipeline::turn_watch::TurnWatch::new(session_id);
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
        let mut next_text = Some(text);
        let mut first_turn = true;
        let mut task_start_bas_ran = start_bas_ran;
        while let Some(turn_text) = next_text {
            if !first_turn {
                let next_run = Uuid::new_v4().to_string();
                bus::bus().start(&thread_id, &next_run);
            }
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
                        "error_code": "turn_failed",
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
            // Deliver steering at the turn boundary, also after a stop (a
            // message that replaced a turn waiting on a permission card). The
            // queued text is processed exactly once.
            next_text = bus::bus().take_next_turn(&thread_id);
            first_turn = false;
        }
    });
}
