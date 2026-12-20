use botsecurity_core::audit::{AuditActor, AuditEventType, AuditOutcome, SecurityDecision};

pub use super::types::PipelineFn;
use super::types::{PipelineResult, SessionIdentity};
use log::info;

mod attachment;
mod context;
mod finish;
mod frames;
mod prompt;

pub async fn process_message_internal(
    identity: &SessionIdentity<'_>,
    rx: &mut tokio::sync::mpsc::Receiver<botlib::models::BotResponse>,
    start_bas_ran: &mut bool,
    text: &str,
) -> PipelineResult<()> {
    let SessionIdentity {
        sink,
        state,
        bot_uuid,
        session_id,
        user_id,
        bot_name,
        ..
    } = *identity;
    let parsed: serde_json::Value = serde_json::from_str(text).map_or_else(
        |_| {
            log::warn!("defaulting after error at {}:{}", file!(), line!());
            Default::default()
        },
        |v| v,
    );

    // #1635 — citations belong to exactly one turn. Drop anything left from a
    // previous turn (or from a stream that was interrupted before its final
    // frame) so a later answer can never inherit stale sources.
    {
        let mut pending = state.pending_citations.lock().await;
        pending.remove(&session_id.to_string());
    }

    if frames::consume_control_frame(identity, &parsed).await {
        return Ok(());
    }

    let mut user_text = parsed
        .get("text")
        .and_then(|v| v.as_str())
        .or_else(|| parsed.get("content").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string();
    // #2624 — redact secrets before they reach the prompt, history or tools.
    // #3182 — e-mail addresses arrive as stable tokens; the guard below keeps
    // the token→address map for exactly this turn (dropped on every exit).
    let (redacted_text, email_tokens) = context::redact_inbound(&user_text, user_id).await;
    user_text = redacted_text;
    let _turn_emails = super::turn_emails::begin(session_id, email_tokens);
    // #2625 — typed prompt-injection signal with telemetry. The detector is a
    // signal, not a boundary; only threat metadata is logged, never the payload.
    let (injection, sanitized) = botsecurity_core::prompt_security::scan_inbound(&user_text);
    if injection.blocked {
        let session = session_id.to_string();
        // #2765 — record the block in the tamper-evident chain before the
        // chat frame is emitted. The actor comes from the verified session;
        // only a fingerprint of the rejected text is retained.
        let decision = SecurityDecision {
            event_type: AuditEventType::InjectionAttempt,
            actor: AuditActor::user(user_id),
            outcome: AuditOutcome::Failure,
            action: "prompt_injection.block",
            reason_code: "injection.blocked",
            payload: &user_text,
        };
        if let Err(error) = botsecurity_core::audit::record_security_decision(&decision).await {
            log::warn!("prompt-injection audit write failed: {error}");
        }
        context::emit_injection_blocked(sink, bot_uuid, user_id, &session, &injection.threat_level)
            .await;
        return Ok(());
    }
    user_text = sanitized;
    let mut msg_type = parsed
        .get("message_type")
        .and_then(|v| v.as_i64())
        .unwrap_or(1);
    // #1549: the composer's model tier is a behavioural preference. The
    // provider is built at boot, so the tier is applied as a response
    // directive instead of swapping the provider per message.
    let model_preference = parsed
        .get("model_preference")
        .and_then(|v| v.as_str())
        .unwrap_or("auto")
        .to_string();
    // Switchers + project context come from the composer mention picker.
    let (active_switchers, project_context) = context::parse_switchers_and_project(&parsed);
    // @-mentions selected in the composer (#939 phase D); resolved against
    // the connection control plane only when the integrations feature is
    // compiled in, exactly like the `integrations.invoke` command arm.
    #[cfg(feature = "integrations")]
    let mentions = super::mentions::parse_lenient_mentions(&parsed);

    super::turn_watch::bounded("session lookup", super::turn_watch::STEP_LIMIT, async {
        // Blocking Diesel work goes to the blocking pool (#3280); the session
        // manager needs no global lock, so this never queues another session.
        let created = botcoresession::run_session_task(&state.session_manager, move |sm| {
            sm.get_or_create_session_by_id(session_id, user_id, bot_uuid, "")
        })
        .await;
        if let Err(e) = created {
            log::debug!("session creation failed: {e}");
        }
    })
    .await;

    info!(
        "WS message: type={msg_type} content_chars={} session={session_id} bot={bot_name}",
        user_text.chars().count()
    );
    if msg_type == 7 || msg_type == 0 {
        info!("WS message type {msg_type} is consumed without a reply");
        return Ok(());
    }

    // What this turn reads or runs is recorded with its answer (`turn_record`).
    super::turn_record::begin(session_id);

    let mut is_switcher_replay = false;
    if msg_type == 8 {
        let last_user_msg =
            super::turn_watch::bounded("session history", super::turn_watch::STEP_LIMIT, async {
                let history =
                    match botcoresession::run_session_task(&state.session_manager, move |sm| {
                        sm.get_conversation_history(session_id, user_id, Some(1))
                    })
                    .await
                    {
                        Ok(v) => Some(v),
                        Err(e) => {
                            log::debug!("session history lookup failed: {e}");
                            None
                        }
                    };
                history.and_then(|h| {
                    h.into_iter()
                        .find(|(role, _)| role == "user")
                        .map(|(_, c)| c)
                })
            })
            .await
            .flatten();
        if let Some(last_content) = last_user_msg {
            user_text = last_content;
            is_switcher_replay = true;
            msg_type = 1;
        } else {
            return Ok(());
        }
    }

    // #2238/#2239 — unified chat controls. agent_enabled is session-scoped
    // state: when the payload carries it we persist it, otherwise we read the
    // stored session value so the toggle is the single source of truth.
    // Resolved BEFORE `start.bas` and TOOL_EXEC so no path (script, tool chip,
    // workspace route) can reach the VM while the switch is off.
    let mut agent_enabled = super::chat_controls::resolve_agent_enabled(
        state,
        session_id,
        user_id,
        parsed.get("agent_enabled").and_then(|v| v.as_bool()),
    )
    .await;
    // An explicit subscription choice (`sub:claude-code`, …) in the model
    // menu means the agent is ON for this turn regardless of the per-
    // conversation switch — do not persist it; just override the resolved
    // value so the workspace starts.
    #[cfg(feature = "agent-vm")]
    if !agent_enabled {
        agent_enabled = super::chat_controls::subscription_implies_agent(&model_preference);
    }
    // #2239 — make the resolved agent/VM switch visible to every pipeline/tool
    // path in this turn (native tools, provider resolution, workspace bridges).
    let _agent_turn_guard = super::agent_turn::TurnGuard::new(session_id, agent_enabled);
    super::turn_watch::stage("agent switch resolved");
    let ui_automation_enabled = parsed
        .get("ui_automation")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let media_type = parsed
        .get("media_type")
        .and_then(|v| v.as_str())
        .unwrap_or("auto")
        .to_string();
    // Turn-scoped identity: downstream tool dispatch and provisioning must see
    // the resolved per-turn Agent/VM toggle.
    let identity = &SessionIdentity {
        agent_vm_enabled: agent_enabled,
        ..*identity
    };

    let attachment::TurnAttachment {
        user_text,
        note: mut attachment_note,
        media: attachment_media,
    } = attachment::read(identity, &parsed, user_text, &model_preference).await;
    // #1642 — a "remember …" turn (or a lasting preference) is stored for the
    // person; #1790 — a forget turn answers with the real outcome instead of
    // letting the model claim it removed something. The newer user-memory API
    // reports the turn as `MemoryTurn` and derives the answer from it.
    super::turn_events::take(session_id);
    super::turn_events::note_request(session_id, &user_text);
    let memory_turn = if msg_type == 1 {
        crate::core::user_memory::capture_from_message(
            &state.conn,
            user_id,
            Some(bot_uuid),
            &user_text,
        )
    } else {
        crate::core::user_memory::MemoryTurn::Untouched
    };
    if let Some(frame) = super::turn_events::memory_frame(user_id, &memory_turn) {
        super::turn_events::emit(identity, super::turn_events::MEMORY_EVENT, frame).await;
    }
    if let Some(reply) = crate::core::user_memory::forget_reply(&state.conn, user_id, &memory_turn)
    {
        let resp = botlib::models::BotResponse::new(
            bot_uuid.to_string(),
            session_id.to_string(),
            user_id.to_string(),
            format!("<p>{reply}</p>"),
            "web",
        );
        if let Err(e) = sink.send_bot_response(&resp).await {
            log::warn!("exec: response frame not delivered: {e}");
        }
        return Ok(());
    }

    // #1644/#1645 — an explicit URL or command request becomes a consent card.
    super::turn_watch::stage("consent check");
    if super::turn_hooks::propose_computer_action(identity, msg_type, &user_text).await {
        return Ok(());
    }

    // #2155 DOC-05 — deterministic Drive/doc retrieval for "open last document about X".
    if msg_type == 1 && super::turn_hooks::maybe_open_document(identity, &user_text).await {
        return Ok(());
    }
    // #2155 CANVAS-03 — deterministic purchase-approval flowchart for live-drawing UAT.
    if msg_type == 1
        && super::turn_hooks::maybe_create_purchase_flowchart(identity, &user_text).await
    {
        return Ok(());
    }

    if frames::consume_tool_frame(identity, msg_type, &user_text).await {
        return Ok(());
    }

    // #1580 — hearing, start.bas and the opening frames.
    super::turn_watch::stage("start gate");
    if super::start_gate::gate_turn(identity, rx, start_bas_ran, &user_text).await? {
        return Ok(());
    }

    // #1946 — decide this request's execution mode and tell the model which one
    // applies. The decision is per turn: a question inside a long agentic
    // session must not inherit the previous turn's mode.
    let route = crate::core::bot::ws::stream::routing::decide(
        &user_text,
        parsed
            .get("files")
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len),
        parsed.get("client_capabilities"),
    );
    // #3011 — CodeQL rust/cleartext-logging: identifiers go through the botlog
    // redacting facade, never the raw log macros.
    botlog::safe_info!(
        "agentic routing: session={session_id} mode={} reason={}",
        route.route.as_str(),
        route.reason
    );

    let mut messages = Vec::new();
    let prompt_inputs = context::TurnPromptInputs {
        parsed: &parsed,
        user_text: &user_text,
        agent_enabled,
        route: &route,
        active_switchers: &active_switchers,
        ui_automation_enabled,
        media_type: &media_type,
        model_preference: &model_preference,
        project_context: project_context.as_ref(),
        attachment_media: &attachment_media,
    };
    if context::prepare_messages_and_maybe_finish(
        identity,
        &prompt_inputs,
        &mut attachment_note,
        &mut messages,
    )
    .await?
    {
        return Ok(());
    }

    finish::stream_and_finalize(
        identity,
        rx,
        &messages,
        &user_text,
        #[cfg(feature = "integrations")]
        &mentions,
        is_switcher_replay,
        &model_preference,
        agent_enabled,
    )
    .await
}
