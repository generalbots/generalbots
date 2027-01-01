use std::sync::Arc;

use botcore::shared::state::AppState;
use uuid::Uuid;

use super::sink::ChannelSink;
use super::types::PipelineResult;

pub async fn run_start_bas(
    sink: &dyn ChannelSink,
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    session_id: Uuid,
    user_id: Uuid,
    bot_name: &str,
    rx: &mut tokio::sync::mpsc::Receiver<botlib::models::BotResponse>,
) -> PipelineResult<bool> {
    {
        // Atomic check-and-reserve (see the connect path): inserting later let
        // two concurrent runs execute the script twice.
        let mut guards = state.start_bas_guards.lock().await;
        if guards.contains_key(&session_id) {
            log::info!(
                "start.bas execution skipped: session already initialized (in-memory guard)"
            );
            drop(guards);
            send_start_suggestions(sink, state, bot_uuid, session_id, user_id).await;
            return Ok(false);
        }
        guards.insert(session_id, true);
        log::info!("start.bas execution proceeding: session not found in guard");
    }

    // Reopened conversations keep their transcript: a fresh greeting would be
    // appended to the restored messages (duplicate/foreign bubble).
    {
        let has_history = {
            let sm = state.session_manager.clone();
            sm.get_conversation_history(session_id, user_id, Some(1))
                .map(|h| !h.is_empty())
                .unwrap_or(false)
        };
        if has_history {
            botlog::safe_info!("start.bas skipped: session {session_id} already has messages");
            send_start_suggestions(sink, state, bot_uuid, session_id, user_id).await;
            return Ok(false);
        }
    }

    let session_init_key = botlib::key_utils::build_key(
        "",
        &[
            "start_bas_executed",
            &bot_uuid.to_string(),
            &session_id.to_string(),
        ],
    );
    if let Some(ref cache) = state.cache {
        if let Ok(mut conn) = cache.get_multiplexed_async_connection().await {
            let _: Result<(), _> = redis::cmd("SET")
                .arg(session_init_key.as_str())
                .arg("1")
                .arg("EX")
                .arg("259200")
                .query_async(&mut conn)
                .await;
        }
    }

    let work_path = botcore::shared::utils::get_work_path();
    let ast_content = {
        let mut found = String::new();
        let rel = format!("{bot_name}.gbdialog/start.ast");
        if let Some(c) =
            botcore::shared::utils::read_bot_file_across_layouts(&work_path, bot_name, &rel).await
        {
            log::info!(
                "start.bas: found start.ast for {bot_name} ({} bytes)",
                c.len()
            );
            found = c;
        } else {
            let bas_rel = format!("{bot_name}.gbdialog/start.bas");
            if let Some(c) =
                botcore::shared::utils::read_bot_file_across_layouts(&work_path, bot_name, &bas_rel)
                    .await
            {
                log::info!("start.bas: found start.bas (uncompiled) for {bot_name}");
                found = c;
            }
        }
        found
    };

    if ast_content.is_empty() {
        return Ok(false);
    }

    {
        let mut guards = state.start_bas_guards.lock().await;
        guards.insert(session_id, true);
    }

    let state_for_bas = state.clone();
    let bot_id_for_bas = bot_uuid;
    let channel_name = sink.channel_type().to_string();
    // #2095 — keyed suggestion labels resolve for the user's own language.
    let locale_for_bas = botcore::i18n::locale_for_user_pool(&state.conn, user_id);
    let session_for_bas = botlib::models::UserSession {
        id: session_id,
        user_id,
        branch_id: Uuid::nil(),
        bot_id: bot_id_for_bas,
        org_id: botcoresession::org_id_for_bot(&state_for_bas.conn, bot_id_for_bas),
        title: String::new(),
        context_data: serde_json::json!({"channel": channel_name, "locale": locale_for_bas.to_string()}),
        current_tool: None,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        locked: false,
        lock_pin_hash: None,
    };
    let exec_result = crate::basic::ScriptService::execute_script(
        state_for_bas.clone(),
        session_for_bas.clone(),
        &ast_content,
    )
    .await;
    match exec_result {
        Ok(result) => log::info!(
            "start.bas: execution result (len={}): {}",
            result.to_string().len(),
            result
        ),
        Err(e) => log::warn!("start.bas: execution error: {e}"),
    }

    let mut drained = 0usize;
    loop {
        match rx.try_recv() {
            Ok(response) => {
                drained += 1;
                if let Err(e) = sink.send_bot_response(&response).await {
                    log::warn!("start.bas: drained response not delivered: {e}");
                }
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
            Err(_) => break,
        }
    }
    log::info!("start.bas: drained {drained} responses immediately");

    send_start_suggestions(sink, state, bot_uuid, session_id, user_id).await;
    Ok(true)
}

async fn send_start_suggestions(
    sink: &dyn ChannelSink,
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    session_id: Uuid,
    user_id: Uuid,
) {
    let mut suggestions = {
        #[cfg(feature = "chat")]
        {
            crate::basic::keywords::add_suggestion::get_suggestions(
                state.cache.as_ref(),
                botcoresession::org_id_for_bot(&state.conn, bot_uuid),
                &bot_uuid.to_string(),
                &session_id.to_string(),
            )
        }
        #[cfg(not(feature = "chat"))]
        Vec::new()
    };
    if suggestions.is_empty()
        && crate::llm::sample_chat_fixture::active_for(state, bot_uuid)
    {
        let locale = botcore::i18n::locale_for_user_pool(&state.conn, user_id);
        suggestions = crate::llm::sample_chat_fixture::suggestions(&locale);
    }
    let switchers = {
        #[cfg(feature = "chat")]
        {
            crate::basic::keywords::switcher::get_switchers(
                state.cache.as_ref(),
                &bot_uuid.to_string(),
                &session_id.to_string(),
            )
        }
        #[cfg(not(feature = "chat"))]
        Vec::new()
    };
    if !suggestions.is_empty() || !switchers.is_empty() {
        let resp = botlib::models::BotResponse {
            bot_id: bot_uuid.to_string(),
            user_id: user_id.to_string(),
            session_id: session_id.to_string(),
            channel: "web".to_string(),
            content: String::new(),
            message_type: botlib::message_types::MessageType::BOT_RESPONSE,
            stream_token: None,
            is_complete: true,
            suggestions,
            switchers,
            context_name: None,
            context_length: 0,
            context_max_length: 0,
            reasoning: String::new(),
        };
        if let Err(e) = sink.send_bot_response(&resp).await {
            log::warn!("start.bas: suggestions frame not delivered: {e}");
        }
    }
}
