//! Executes a command call and answers the user: composed text or a one-line
//! description of the result.

use super::super::types::{LlmTarget, SessionIdentity};
use super::args::{extract_deep_links, inject_tax_value_from_user, merge_missing_params};
use super::humanize::{grounded_numbers, humanize_result};
use super::parse::{extract_api_call_payload, strip_api_call_block};

/// Delivers one reply and records it in the transcript. Both sides are
/// best-effort: a transport or storage failure is logged, not surfaced to the
/// user, so a lost notification never hides the command result.
async fn deliver_and_save(
    identity: &SessionIdentity<'_>,
    resp: &botlib::models::BotResponse,
    context: &str,
) {
    // #3182 — the answer may echo a turn token (`⟦email:1⟧`); the person
    // typed that address, so show it to them. The transcript keeps the token:
    // history is replayed to the provider, and an address must never travel
    // there again.
    let mut delivered = resp.clone();
    delivered.content =
        crate::core::bot::pipeline::turn_emails::resolve_text(identity.session_id, &resp.content);
    if let Err(e) = identity.sink.send_bot_response(&delivered).await {
        log::warn!("api_call: {context} reply not delivered: {e}");
    }
    let mut sm = identity.state.session_manager.lock().await;
    if let Err(e) = sm.save_message(identity.session_id, identity.user_id, 2, &resp.content, 2) {
        log::warn!("api_call: {context} reply not saved: {e}");
    }
}

/// Turns `web.search` hits into citation chips for the answer.
fn search_citations(result: &serde_json::Value) -> Vec<serde_json::Value> {
    let results = match result.get("results").and_then(|v| v.as_array()) {
        Some(results) => results,
        None => return Vec::new(),
    };
    let mut citations = Vec::new();
    for r in results {
        let title = r
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let url = r
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if url.is_empty() {
            continue;
        }
        let host = url
            .split("://")
            .nth(1)
            .unwrap_or(&url)
            .split('/')
            .next()
            .unwrap_or(&url)
            .trim_start_matches("www.")
            .to_string();
        citations.push(serde_json::json!({ "title": title, "url": url, "host": host }));
    }
    citations
}

/// Executes an `{"__api_call__": {"name", "params", "compose"}}` block found
/// in the LLM reply. Returns true when the call was handled (even on error),
/// so the caller skips the regular rendering path.
pub(crate) async fn handle_api_call(
    identity: &SessionIdentity<'_>,
    target: &LlmTarget<'_>,
    full_response: &str,
    user_text: &str,
    rx: &mut tokio::sync::mpsc::Receiver<botlib::models::BotResponse>,
) -> bool {
    let SessionIdentity {
        sink,
        state,
        bot_uuid,
        session_id,
        user_id,
        bot_name,
        ..
    } = *identity;
    let LlmTarget {
        provider: llm,
        model,
        key,
    } = *target;
    use crate::core::bot::api_catalog;
    let payload = match extract_api_call_payload(full_response) {
        Some(p) => p,
        None => return false,
    };
    let name = payload
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if name.is_empty() {
        return false;
    }

    let mut params = payload
        .get("params")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    // #3182 — the provider never saw the address: the model passes the token
    // (`⟦email:1⟧`). Resolve it here, before consent and execution, so every
    // command taking `to`/`cc`/`bcc` receives the real value. The approval
    // stores the resolved params, so an approved retry keeps the address even
    // after the turn's token map is gone.
    crate::core::bot::pipeline::turn_emails::resolve_json(session_id, &mut params);
    // #2264/#2239 — honor the per-turn Agent/VM switch. When Agent is off,
    // commands whose work happens inside the workspace VM (terminal runs,
    // Vibe agent runs, autotasks, workspace endpoints reached through
    // `api.exec`) must not run, even if the model emits them through the
    // api-catalog. The toggle is per-turn and can flip mid-conversation, so
    // resolve from the already-resolved identity.
    if super::super::agent_turn::command_runs_in_workspace(&name, &params)
        && !super::super::agent_turn::workspace_route_allowed(identity.agent_vm_enabled)
    {
        let msg = super::super::agent_turn::DISABLED_FOR_PERSON;
        botlog::safe_info!("api_call '{name}' refused for session {session_id}: Agent/VM is off");
        let channel_name = sink.channel_type().to_string();
        let resp = botlib::models::BotResponse::new(
            bot_uuid.to_string(),
            session_id.to_string(),
            user_id.to_string(),
            msg,
            &channel_name,
        );
        deliver_and_save(identity, &resp, "Agent/VM-off notice").await;
        return true;
    }
    let compose = payload
        .get("compose")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let channel = sink.channel_type().to_string();

    // Session tools (USE TOOL / AutoTask, e.g. classify_media) are NOT part
    // of the declarative api-catalog; models sometimes emit them wrapped in
    // an __api_call__ block, which used to fail with "unknown command".
    // When the requested name belongs to the session's tool set, reroute to
    // the regular MCP tool-call executor with equivalent arguments.
    if crate::core::bot::tool_context::is_tool_associated_with_session(
        &state.conn,
        &session_id,
        &name,
    ) {
        log::info!("api_call '{name}' is a session tool; rerouting to tool executor");
        // run_llm_tool_call parses a FLAT payload: name + arguments-as-string
        // on the same level as the __tool_call__ marker.
        let args_str = serde_json::to_string(&params).unwrap_or_else(|_| "{}".to_string());
        let args_escaped =
            serde_json::to_string(&args_str).unwrap_or_else(|_| "\"{}\"".to_string());
        let synthetic = format!(
            "{{\"__tool_call__\": true, \"name\": \"{name}\", \"arguments\": {args_escaped}}}"
        );
        crate::core::bot::pipeline::tool_exec::run_llm_tool_call(
            identity, rx, &synthetic, user_text,
        )
        .await;
        return true;
    }

    // #2583 — the model's note around the envelope is a *plan*, not a result:
    // it is written before the command runs (and before consent is granted),
    // so it can claim a write that never happened. Never show it. Only the
    // result returned by `execute_command` may become a user-facing answer.

    // Tax commands: models frequently omit the `value` param even when the
    // user stated an amount. Recover it from the user's message (issue #722).
    let params = if matches!(name.as_str(), "service.tax" | "tax.calculate") {
        inject_tax_value_from_user(&params, user_text)
    } else {
        params
    };

    // #2562 — API command activity context.
    let cmd_run =
        crate::core::bot::pipeline::event_sink::RunContext::new(&session_id.to_string(), "chat")
            .with_state(state.clone())
            .with_scope(bot_uuid, user_id, None);

    #[cfg(feature = "consent")]
    let approved_detail = {
        let app_id = crate::apps::commands::command_by_name(&name)
            .map(|c| c.app.to_string())
            .unwrap_or_else(|| name.clone());
        // #2561 — read-only commands get "read" class (auto-grantable).
        let action_class = super::consent_class::consent_action_class(&name);
        // #2448 criterion 3 — destructive requests are an explicit confirm
        // gate, not a permission grant; label the activity accordingly.
        let pending_label =
            if crate::core::bot::consent_gate::destructive_confirm_required(action_class) {
                "confirm_pending"
            } else {
                "pending"
            };
        let gate = crate::core::bot::consent_gate::check_with_context(
            user_id,
            &app_id,
            action_class,
            serde_json::json!({ "command": name, "params": params }),
            Some(session_id.to_string()),
            crate::core::bot::runs::bus::bus().current_run_id(&session_id.to_string()),
        )
        .await;
        if !gate.allowed {
            // #2562 — permission activity: needs_input or denied.
            let perm_act = crate::core::bot::pipeline::activity::Activity::started(
                crate::core::bot::pipeline::activity::ActivityKind::Permission,
                crate::core::bot::pipeline::activity::permission_summary(
                    &name,
                    pending_label,
                    gate.pending_request.as_ref().map(|r| r.request_id.as_str()),
                ),
            )
            .with_run_id(&cmd_run.run_id);
            if gate.pending_request.is_some() {
                let waiting =
                    perm_act.needs_input(crate::core::bot::pipeline::activity::permission_summary(
                        &name,
                        pending_label,
                        gate.pending_request.as_ref().map(|r| r.request_id.as_str()),
                    ));
                crate::core::bot::pipeline::activity::emit_activity(sink, &cmd_run, &waiting).await;
            } else {
                let denied = perm_act.completed(
                    crate::core::bot::pipeline::activity::permission_summary(&name, "denied", None),
                );
                crate::core::bot::pipeline::activity::emit_activity(sink, &cmd_run, &denied).await;
            }

            let message = match gate.pending_request {
                Some(ref request) => crate::core::bot::consent_gate::marker_content(request),
                None => crate::core::bot::consent_gate::deny_message(&app_id),
            };
            let resp = botlib::models::BotResponse::new(
                bot_uuid.to_string(),
                session_id.to_string(),
                user_id.to_string(),
                &message,
                &channel,
            );
            deliver_and_save(identity, &resp, "consent-denied notice").await;
            return true;
        }
        gate.approved_detail
    };
    #[cfg(not(feature = "consent"))]
    let approved_detail: Option<serde_json::Value> = None;

    // The approval that just got consumed is for a specific payload. The
    // assistant's retry is usually a bare "continue", so any parameter the
    // model left out is gone (the tax amount lives in the message the user
    // approved, not in "continue"). Restore what the user saw and approved.
    let params = match approved_detail.as_ref().and_then(|d| d.get("params")) {
        Some(approved) => merge_missing_params(&params, approved),
        None => params,
    };

    // #2562 — emit the api_command / drive_list / drive_search activity.
    let cmd_kind = match name.as_str() {
        "drive.list" => crate::core::bot::pipeline::activity::ActivityKind::DriveList,
        "drive.search" => crate::core::bot::pipeline::activity::ActivityKind::DriveSearch,
        "drive.file" => crate::core::bot::pipeline::activity::ActivityKind::DriveRead,
        _ => crate::core::bot::pipeline::activity::ActivityKind::ApiCommand,
    };
    let cmd_act = crate::core::bot::pipeline::activity::Activity::started(
        cmd_kind,
        crate::core::bot::pipeline::activity::api_command_summary(&name, "running"),
    )
    .with_run_id(&cmd_run.run_id);
    crate::core::bot::pipeline::activity::emit_activity(sink, &cmd_run, &cmd_act).await;

    match api_catalog::execute_command(state, bot_uuid, user_id, &name, &params).await {
        Ok(result) => {
            // #2562 — completed activity with the result summary.
            let done_summary = if cmd_kind
                == crate::core::bot::pipeline::activity::ActivityKind::DriveList
                || cmd_kind == crate::core::bot::pipeline::activity::ActivityKind::DriveSearch
            {
                let path = params
                    .get("path")
                    .and_then(|v| v.as_str())
                    .or_else(|| params.get("query").and_then(|v| v.as_str()))
                    .unwrap_or("");
                let entries: Vec<crate::core::bot::pipeline::activity::DriveEntry> = result
                    .get("files")
                    .or_else(|| result.get("results"))
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .take(crate::core::bot::pipeline::activity::MAX_LIST_ENTRIES)
                            .map(|e| crate::core::bot::pipeline::activity::DriveEntry {
                                name: e
                                    .get("name")
                                    .and_then(|n| n.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                size: e.get("size").and_then(|s| s.as_u64()).unwrap_or(0),
                                kind: e
                                    .get("kind")
                                    .and_then(|k| k.as_str())
                                    .unwrap_or("file")
                                    .to_string(),
                            })
                            .collect()
                    })
                    .unwrap_or(Default::default());
                crate::core::bot::pipeline::activity::drive_list_summary(path, &entries)
            } else {
                crate::core::bot::pipeline::activity::api_command_summary(&name, "ok")
            };
            let done = cmd_act.completed(done_summary);
            crate::core::bot::pipeline::activity::emit_activity(sink, &cmd_run, &done).await;
            // #1835 — when the model itself runs web.search, surface its hits
            // as citation chips too, so informational answers show references.
            if name == "web.search" {
                let citations = search_citations(&result);
                if !citations.is_empty() {
                    let mut pending = state.pending_citations.lock().await;
                    pending.insert(session_id.to_string(), citations);
                }
            }
            if compose {
                let deep_links = extract_deep_links(&result);
                // Grounding: the model once answered "I created the automation"
                // after a discovery-only command returned nothing but a match
                // list, and nothing was ever created. Spell out what the data
                // does and does not support.
                let created_something = result
                    .get("created_resources")
                    .and_then(|c| c.as_array())
                    .is_some_and(|a| !a.is_empty());
                let performed_action = result
                    .get("success")
                    .and_then(|s| s.as_bool())
                    .unwrap_or(false)
                    || created_something;
                let grounding = if performed_action {
                    "The data confirms the action was carried out: report it as done.\n"
                } else {
                    "The data does NOT show that any action was carried out — it is a lookup, a search \
                     or an empty result. Never tell the user that something was created, saved, sent or \
                     scheduled. If they asked for an action, say you could not perform it yet and what \
                     you would need.\n"
                };
                let prompt = format!(
                    "You are the assistant of bot '{bot_name}'. The user asked: \"{user_text}\".\n\
                     You ran the command '{name}' and received this data:\n{json}\n\n\
                     {grounding}\
                     Write a concise, friendly answer for the user in the language of the user's message, \
                     using ONLY values present in the data. Never guess, change or repeat back a \
                     number, price, date or status that is not in the data. Never mention JSON, \
                     commands or internal details.\n\
                     {deep_link_instruction}",
                    json = serde_json::to_string_pretty(&result).map_or_else(|_| { log::warn!("defaulting after error at {}:{}", file!(), line!()); Default::default() }, |v| v),
                    grounding = grounding,
                    deep_link_instruction = if name == "web.search" {
                        // #1547 — answers built from search results must show
                        // where each claim came from, and must never invent a
                        // source when the results do not cover the question.
                        "The results are live web search hits. Cite the source of every factual or \
                         time-sensitive claim as a markdown link using the exact title and url from \
                         the results, e.g. [title](url). Never invent a url or a source. If the \
                         results do not answer the question, say what is missing instead of guessing. \
                         Build news digests as one line per item — `- **[title](url)** — outlet, \
                         published YYYY-MM-DD` — using the `outlet` and `published_date` fields; \
                         never repeat a headline or a url, never cite a section, tag or \"tudo sobre\" \
                         index page, and when a hit has no date say the date is not shown instead of \
                         guessing one. List 3 to 5 items, newest first."
                            .to_string()
                    } else if deep_links.is_empty() {
                        String::new()
                    } else {
                        format!(
                            "The result references specific records. End your answer with a clickable \
                             link to the most relevant record, in the exact form provided (it starts \
                             with app://), e.g. '{first}'.",
                            first = deep_links[0],
                        )
                    },
                );
                // A rerouted tool call may arrive before a provider is resolved
                // for this bot; the command result is then reported raw.
                let composed = match llm {
                    Some(llm) => llm
                        .generate(&prompt, &serde_json::json!({}), model, key)
                        .await
                        .ok(),
                    None => None,
                };
                // #2583 — a composed answer is only allowed to quote figures
                // the command actually returned (or the user supplied). A price
                // that differs from the DB is a hard fail: use the result's own
                // values instead of the model's guess.
                let composed = match composed {
                    Some(text) if grounded_numbers(&text, &result, user_text) => {
                        Some(strip_api_call_block(&text))
                    }
                    Some(_) => {
                        log::warn!(
                            "api_call '{name}' composed answer contained ungrounded figures; \
                             using the command result instead"
                        );
                        None
                    }
                    None => None,
                };
                match composed {
                    Some(text) => {
                        let resp = botlib::models::BotResponse::new(
                            bot_uuid.to_string(),
                            session_id.to_string(),
                            user_id.to_string(),
                            &text,
                            &channel,
                        );
                        deliver_and_save(identity, &resp, "composed answer").await;
                    }
                    None => {
                        // Never lose the result to a composition failure: the
                        // command's own message (or a compact, deterministic
                        // rendering of its data) told the user nothing false.
                        let command_message = result
                            .get("message")
                            .and_then(|m| m.as_str())
                            .map(str::trim)
                            .filter(|m| !m.is_empty())
                            .map(str::to_string);
                        let fallback = match command_message {
                            Some(message) => message,
                            None => humanize_result(&name, &result),
                        };
                        let resp = botlib::models::BotResponse::new(
                            bot_uuid.to_string(),
                            session_id.to_string(),
                            user_id.to_string(),
                            &fallback,
                            &channel,
                        );
                        deliver_and_save(identity, &resp, "fallback answer").await;
                    }
                }
            } else {
                // Never paste the command envelope into the chat: a discovery
                // call (api.find) used to render its whole JSON catalog on the
                // page. Speak about the result instead.
                let text = humanize_result(&name, &result);
                let resp = botlib::models::BotResponse::new(
                    bot_uuid.to_string(),
                    session_id.to_string(),
                    user_id.to_string(),
                    &text,
                    &channel,
                );
                deliver_and_save(identity, &resp, "result summary").await;
            }
            true
        }
        Err(e) => {
            // #2562 — failed activity.
            let fail = cmd_act.failed(&super::humanize::failure_text(&state.conn, user_id));
            crate::core::bot::pipeline::activity::emit_activity(sink, &cmd_run, &fail).await;

            let keys = params
                .as_object()
                .map(|map| map.keys().cloned().collect::<Vec<_>>().join(","))
                .map_or_else(Default::default, |v| v);
            log::warn!("api_call '{name}' failed: {e} (params: [{keys}])");
            let resp = botlib::models::BotResponse::new(
                bot_uuid.to_string(),
                session_id.to_string(),
                user_id.to_string(),
                super::humanize::failure_text(&state.conn, user_id),
                &channel,
            );
            if let Err(e) = sink.send_bot_response(&resp).await {
                log::warn!("api_call '{name}': failure notice not delivered: {e}");
            }
            true
        }
    }
}
