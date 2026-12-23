//! Offline Rust contracts for QA issue #4375:
//! Chat — send a message, switch conversations while the reply is pending,
//! reopen the first conversation from history, and recover from a
//! pre-acceptance failure with an idempotent retry.
//!
//! These checks read the shipped JS/Rust source only; no Node, Python,
//! browser, server or Cargo subprocess is started.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read_repo(relative: &str) -> Result<String, Box<dyn std::error::Error>> {
    let path = repo_root().join(relative);
    let text = fs::read_to_string(&path).map_err(|error| {
        std::io::Error::new(error.kind(), format!("{}: {error}", path.display()))
    })?;
    Ok(text)
}

fn missing(message: String) -> Box<dyn std::error::Error> {
    Box::new(std::io::Error::other(message))
}

fn require(source: &str, needle: &str, label: &str) -> Result<(), Box<dyn std::error::Error>> {
    if !source.contains(needle) {
        return Err(missing(format!("{label}: missing `{needle}`")));
    }
    Ok(())
}

fn forbid(source: &str, needle: &str, label: &str) -> Result<(), Box<dyn std::error::Error>> {
    if source.contains(needle) {
        return Err(missing(format!("{label}: found forbidden `{needle}`")));
    }
    Ok(())
}

fn section<'a>(
    source: &'a str,
    start: &str,
    end: &str,
    label: &str,
) -> Result<&'a str, Box<dyn std::error::Error>> {
    let begin = match source.find(start) {
        Some(index) => index,
        None => return Err(missing(format!("{label}: missing section start `{start}`"))),
    };
    let rest = &source[begin..];
    let finish = match rest.find(end) {
        Some(index) if index > 0 => index,
        _ => return Err(missing(format!("{label}: missing section end `{end}`"))),
    };
    Ok(&rest[..finish])
}

fn count_matches(source: &str, needle: &str) -> usize {
    source.matches(needle).count()
}

#[test]
fn criterion_1_one_outbound_message_pending_state_and_unique_payload() -> Result<(), Box<dyn std::error::Error>> {
    let send_a = read_repo("botui/ui/suite/chat/chat-send_a.js")?;
    let send_b = read_repo("botui/ui/suite/chat/chat-send_b.js")?;
    let multichat_send = read_repo("botui/ui/suite/chat/modules/multichat/05_send.js")?;
    let turn = read_repo("botui/ui/suite/chat/chat-turn-state.js")?;
    let chat_html = read_repo("botui/ui/suite/partials/chat.html")?;

    assert_eq!(
        count_matches(&send_a, "addMessage(\"user\", display)"),
        1,
        "a stock send paints exactly one user bubble"
    );
    require(&send_a, "function sendMessage(messageContent, extra) {", "stock send entry")?;
    require(&send_a, "message_id: generateTurnMessageId(),", "stock payload carries a turn message id")?;
    require(&send_a, "armChatPending(content || \"\");", "stock send arms the pending state")?;
    require(&send_a, "if (activeTurn) activeTurn.payload = payload;", "stock turn keeps the original payload for retry")?;
    require(&send_a, "scheduleChatSendCheck(sentPayload);", "stock send tracks acceptance")?;
    require(&send_a, "window.GBChatDrafts.clear()", "sending clears the conversation draft")?;
    require(&send_b, "window.sendMessage = sendMessage;", "stock send is exported once")?;
    require(
        &turn,
        "paint(turn, label(\"status-sending\", \"Sending…\"));",
        "a new turn paints the sending pending state"
    )?;
    require(
        &multichat_send,
        "message_id: newMessageId(),",
        "parallel-tab payload carries a turn message id"
    )?;
    require(
        &multichat_send,
        "window.armChatPending(text || (file && file.name) || \"\", tabId);",
        "parallel-tab send arms pending state for its own tab"
    )?;
    let active = section(&chat_html, "function activeTabId()", "function sync()", "chat stop sync")?;
    require(active, "GBTurn.state({ tabId: tabId })", "composer state follows the active tab")?;
    require(active, "cs.isStreaming && tabId === \"tab-default\"", "stock streaming flag is scoped to stock tab")?;
    Ok(())
}

#[test]
fn criterion_2_reply_stays_with_first_conversation_and_ui_follows_tab() -> Result<(), Box<dyn std::error::Error>> {
    let ws = read_repo("botui/ui/suite/chat/chat-websocket_b.js")?;
    let tabs = read_repo("botui/ui/suite/chat/modules/multichat/03_tabs.js")?;
    let socket = read_repo("botui/ui/suite/chat/modules/multichat/04_socket.js")?;
    let events = read_repo("botui/ui/suite/chat/modules/multichat/06_events.js")?;
    let persist = read_repo("botui/ui/suite/chat/messages/20_persist.js")?;
    let drafts = read_repo("botui/ui/suite/chat/chat-ask-drafts.js")?;
    let header = read_repo("botui/ui/suite/chat/chat-conversation-header.js")?;
    let send = read_repo("botui/ui/suite/chat/chat-send_a.js")?;
    let send_b = read_repo("botui/ui/suite/chat/chat-send_b.js")?;

    let route = section(
        &ws,
        "var parallelActive = window.GBMultiChat",
        "if (data.message_type === MessageType.BOT_RESPONSE) {",
        "websocket parallel routing",
    )?;
    require(route, "GBMultiChat.onDefaultTabFrame(data);", "inactive stock reply routes to the first tab")?;

    require(&events, "MC.onDefaultTabFrame = function (data) {", "default-tab frame handler ships")?;
    require(&events, "MC.routeToDefaultTab = function (fn, sidOverride) {", "stock surface router ships")?;
    let default_route = section(
        &events,
        "MC.routeToDefaultTab = function (fn, sidOverride) {",
        "MC.onDefaultTabFrame = function (data) {",
        "stock surface routing",
    )?;
    require(default_route, "active.removeAttribute(\"id\")", "active pane id is detached while stock renders")?;
    require(default_route, "stock.id = \"messages\";", "stock surface receives the render target")?;
    require(default_route, "if (active && active !== stock) active.id = \"messages\";", "active pane id is restored")?;
    require(default_route, "stockSugg.id = \"suggestions\";", "hidden stock suggestions receive background suggestions")?;
    require(default_route, "activeSugg.id = \"suggestions\";", "active pane suggestions are restored")?;
    require(default_route, "ChatState.currentSessionId = sid", "stock render is persisted under the first session")?;
    require(default_route, "ChatState.currentSessionId = prevSession", "active session is restored after stock render")?;
    require(
        &events,
        "if (d.source === \"tab\" && d.tab_id && d.tab_id !== \"tab-default\") return;",
        "tab-scoped session events do not overwrite the stock tab session"
    )?;
    require(&events, "typeof MC.syncActiveSession === \"function\"", "new history tab syncs active session")?;

    require(&tabs, "function syncActiveSession(t) {", "active tab session sync helper")?;
    require(&tabs, "detail: { session_id: sid, tab_id: t.id, source: \"tab\" },", "tab switch announces active session")?;
    require(&tabs, "syncActiveSession(t);", "tab switching syncs the active conversation")?;
    require(&socket, "MC.syncActiveSession(t);", "fresh tab session assignment syncs the active conversation")?;

    require(
        &persist,
        "document.querySelector(\"[data-mc-stock][data-chat-messages]\")",
        "default stock status stays off the active parallel pane"
    )?;
    require(&send, "ChatState.pendingTabId = tabId ||", "pending state records its owning tab")?;
    require(&send, "if (tabId && ChatState.pendingTabId && tabId !== ChatState.pendingTabId) return;", "clearChatPending is tab-scoped")?;
    require(&socket, "clearChatPending(t.id);", "parallel-tab completion clears only its own pending state")?;
    require(
        &send_b,
        "var state = window.GBTurn && typeof GBTurn.state === \"function\" ? GBTurn.state({ tabId: tabId }) : \"idle\";",
        "busy guard follows active tab"
    )?;
    require(&send_b, "window.GBTurn.cancel(activeTabId());", "stop cancels the active tab")?;

    require(&drafts, "function clear() {", "draft module can clear a sent draft")?;
    require(&drafts, "store.removeItem(target);", "clearing a sent draft removes its key")?;
    require(&drafts, "window.addEventListener(\"gb-chat-session-changed\", onMaybeChanged);", "drafts follow active conversation")?;
    require(&drafts, "var id = cs.currentSessionId || \"\";", "draft key follows current session")?;
    require(&header, "var titleFetchSeq = 0;", "header title fetch is sequenced")?;
    require(
        &header,
        "if (seq !== titleFetchSeq || sid !== currentSessionId()) return;",
        "late title responses cannot overwrite another conversation header"
    )?;
    require(
        &header,
        "window.addEventListener(\"gb-chat-session-changed\", scheduleTitleRefresh);",
        "header refreshes when the active conversation changes"
    )?;
    Ok(())
}

#[test]
fn criterion_3_history_reopen_is_single_ordered_and_composer_ready() -> Result<(), Box<dyn std::error::Error>> {
    let session = read_repo("botui/ui/suite/chat/chat-session.js")?;
    let drafts = read_repo("botui/ui/suite/chat/chat-ask-drafts.js")?;
    let send_a = read_repo("botui/ui/suite/chat/chat-send_a.js")?;
    let boot = read_repo("botui/ui/suite/chat/modules/multichat/07_boot.js")?;
    let convos = read_repo("botui/ui/suite/js/sidebar-convos.js")?;
    let tab_events = read_repo("botui/ui/suite/chat/modules/21_tabs_events.js")?;
    let history_mod = read_repo("botserver/crates/botcoresession/src/session_manager/get_conversation_history/mod.rs")?;
    let messages = read_repo("botserver/src/main_module/routes/chat_history/messages.rs")?;

    let render = section(
        &session,
        "function renderHistoryMessages(messages, pane) {",
        "function removeShowMoreControl()",
        "history render",
    )?;
    require(render, "if (role === \"bot\" && previousRole === \"bot\" && previousContent === m.content) {", "adjacent duplicate reply guard ships")?;
    require(render, "addMessage(role, m.content, m.id || m.message_id || null, null, m.ts || m.timestamp || m.created_at || m.time);", "history renders in server order")?;
    require(&session, "function loadSessionHistory(sessionId, replace) {", "history load API ships")?;
    require(&session, "return fetchSessionHistory(sessionId, 0)", "reopen asks for the first page")?;
    require(&session, "if (pane) pane.innerHTML = \"\";", "reopen replaces the transcript instead of appending a duplicate")?;
    require(&session, "ChatState.suppressPersist = true;", "replayed history does not persist duplicates locally")?;
    require(&session, "ChatState.suppressPersist = false;", "local persistence resumes after replay")?;
    require(&session, "renderHistoryMessages(data.messages, pane);", "reopen renders fetched messages once")?;
    require(&session, "if (replace && window.GBChatVirtual && typeof window.GBChatVirtual.clear === \"function\") {", "replace clears the virtualization index")?;

    require(&history_mod, "message_history::message_index.desc(),", "server history orders by message index")?;
    require(&history_mod, "message_history::created_at.desc(),", "server history tie-breaks by creation time")?;
    require(&history_mod, "rows.reverse();", "server history replays oldest first")?;
    require(&messages, "*role == \"user\" || *role == \"assistant\"", "history endpoint exposes the user/assistant turn")?;

    require(&convos, "window.dispatchEvent(new CustomEvent(\"gb-open-history-tab\",", "sidebar open dispatches history tab")?;
    require(&convos, "highlightActive(sessionId);", "sidebar highlights reopened conversation")?;
    require(&tab_events, "if (existing) {", "reopen reuses an existing conversation tab")?;
    require(&tab_events, "GBTabs.focusTab(existing.id);", "existing conversation tab is focused instead of duplicated")?;

    require(&drafts, "function clear() {", "sent draft can be cleared for the next message")?;
    require(&drafts, "STATE.shown = true;", "cleared composer stays ready and empty")?;
    require(&send_a, "window.GBChatDrafts.clear()", "stock send clears the sent draft")?;
    require(&boot, "window.GBChatDrafts.clear()", "parallel-tab send clears the sent draft")?;
    Ok(())
}

#[test]
fn criterion_4_pre_acceptance_failure_is_visible_and_retry_is_idempotent() -> Result<(), Box<dyn std::error::Error>> {
    let send_a = read_repo("botui/ui/suite/chat/chat-send_a.js")?;
    let send_b = read_repo("botui/ui/suite/chat/chat-send_b.js")?;
    let ws = read_repo("botui/ui/suite/chat/chat-websocket_b.js")?;
    let turn = read_repo("botui/ui/suite/chat/chat-turn-state.js")?;
    let socket = read_repo("botui/ui/suite/chat/modules/multichat/04_socket.js")?;
    let multichat_send = read_repo("botui/ui/suite/chat/modules/multichat/05_send.js")?;
    let server_session = read_repo("botserver/src/core/bot/ws/session.rs")?;
    let inbound = read_repo("botserver/src/core/bot/ws/session/inbound.rs")?;

    let final_send = section(&send_a, "var finalSend = function () {", "function readAttachments(list)", "stock final send")?;
    require(final_send, "try {", "socket send is guarded")?;
    require(final_send, "ChatState.ws.send(JSON.stringify(sentPayload));", "send writes the original payload once")?;
    require(final_send, "catch (sendError) {", "synchronous send failure is caught")?;
    require(final_send, "ChatState.offlineQueue.push(sentPayload);", "failed payload is queued for retry")?;
    require(final_send, "gbT(\"chat-reconnecting-queued\"", "failure is localized")?;
    require(final_send, "scheduleChatSendCheck(sentPayload);", "acceptance check is armed")?;
    require(final_send, "if (sentOk) {", "message-sent event only fires for accepted submission")?;

    let check = section(&send_a, "function scheduleChatSendCheck(sentPayload) {", "window.scheduleChatSendCheck = scheduleChatSendCheck;", "send check")?;
    require(check, "if (pending.attempts >= 3) {", "retry budget is bounded")?;
    require(check, "ChatState.offlineQueue = ChatState.offlineQueue.filter(", "failed payload is removed from the queue")?;
    require(check, "notify(message, \"error\", { reconnect: true });", "failure shows the reconnect error")?;
    require(check, "GBTurn.fail(message, { tabId: ownerTab });", "failure turn offers the existing retry control")?;
    require(check, "if (ChatState.offlineQueue.indexOf(sentPayload) === -1) {", "retry queues the same payload once")?;
    require(check, "connectWebSocket();", "retry reconnects")?;
    require(check, "scheduleChatSendCheck(sentPayload);", "retry keeps checking acceptance")?;
    require(&send_a, "function trackQueuedSend(queuedPayload, label) {", "offline sends are tracked for acceptance")?;
    require(&send_a, "trackQueuedSend(payload, content || \"\");", "stock offline send arms retry")?;

    require(&send_b, "payload.session_id = payload.session_id || ChatState.currentSessionId;", "resend keeps the original conversation")?;
    require(&send_b, "if (typeof scheduleChatSendCheck === \"function\") scheduleChatSendCheck(sentPayload);", "resend path tracks acceptance")?;
    require(&send_b, "armChatPending(text || (hasFiles ? \"attachment\" : \"\"), \"tab-default\");", "stock resend arms its own pending state")?;
    require(&send_b, "catch (sendError) {", "resend catches socket failure")?;
    require(&send_b, "return sentOk;", "resend reports whether it reached the socket")?;
    require(&ws, "if (!payload.session_id) payload.session_id = ChatState.currentSessionId;", "queued retry keeps its original session")?;
    require(&ws, "payload.session_id || ChatState.currentSessionId", "queued event reports original session")?;
    forbid(&ws, "\n        payload.session_id = ChatState.currentSessionId;", "queued retry never rewrites another conversation")?;

    require(&turn, "var payload = turn.payload || (turn.tabId === DEFAULT_TAB && cs ? cs.lastUserTurnPayload : null);", "failed turn retry reuses original payload")?;
    require(&turn, "window.gbResendChatPayload(payload);", "stock retry reuses the same message id")?;
    require(&turn, "window.GBMultiChat.resendInTab(turn.tabId, payload);", "parallel-tab retry reuses the same message id")?;

    require(&multichat_send, "function armTabAck(t, payload) {", "parallel-tab ack tracking ships")?;
    require(&multichat_send, "if (ack.attempts >= 3) {", "parallel-tab retry budget is bounded")?;
    require(&multichat_send, "notify(message, \"error\", { reconnect: true });", "parallel-tab failure is visible")?;
    require(&multichat_send, "GBTurn.fail(message, { tabId: t.id });", "parallel-tab failure exposes retry")?;
    require(&multichat_send, "if (t.pending.indexOf(payload) === -1) t.pending.push(payload);", "parallel-tab retry queues once")?;
    require(&multichat_send, "if (!payload.message_id) payload.message_id = newMessageId();", "parallel-tab retry keeps a message id")?;
    require(&multichat_send, "MC.resendInTab = function (tabId, payload) {", "parallel-tab resend API ships")?;
    require(&socket, "data.session_id === t.sessionId", "receipt belongs to the open tab")?;
    require(&socket, "data.message_id === sent.message_id)) MC.clearTabAck(t);", "only matching receipt clears retry")?;
    require(&inbound, "\"message_id\": parsed.as_ref()", "receipt echoes the accepted message id")?;

    require(&inbound, "\"type\": \"message_received\"", "server acknowledges accepted frames")?;
    require(&server_session, "let dedup_key = format!(\"ws:dedup:{session_id}:{user_id}:{mid}\");", "server deduplicates by session/user/message id")?;
    require(&server_session, ".arg(\"NX\")", "dedup uses SET NX")?;
    require(&server_session, "if duplicate {", "duplicate frame branch ships")?;
    require(&server_session, "\"type\": \"message_received\"", "duplicate receives a receipt")?;
    let duplicate = section(&server_session, "if duplicate {", "let msg_text = parsed_msg", "server duplicate branch")?;
    forbid(duplicate, "bus::bus().publish", "duplicate frame is never published as a second turn")?;
    forbid(duplicate, "inbound::handle", "duplicate frame never starts another turn")?;
    require(duplicate, "continue;", "duplicate stops before processing")?;

    for locale in LOCALES {
        let catalog = read_repo(&format!("botlib/locales/{locale}/ui-chat.ftl"))?;
        for key in [
            "chat-message-not-delivered =",
            "chat-reconnecting-queued =",
            "chat-retry =",
            "chat-retrying-attachment =",
        ] {
            assert!(
                catalog.lines().any(|line| line.starts_with(key)),
                "{locale}: missing catalog key {key}"
            );
        }
    }
    Ok(())
}

#[test]
fn touched_chat_sources_stay_under_the_line_budget() -> Result<(), Box<dyn std::error::Error>> {
    for relative in [
        "botui/ui/suite/chat/chat-send_a.js",
        "botui/ui/suite/chat/chat-send_b.js",
        "botui/ui/suite/chat/chat-ask-drafts.js",
        "botui/ui/suite/chat/chat-websocket_b.js",
        "botui/ui/suite/chat/chat-conversation-header.js",
        "botui/ui/suite/chat/chat-turn-state.js",
        "botui/ui/suite/chat/chat-engineer-status.js",
        "botui/ui/suite/chat/messages/20_persist.js",
        "botui/ui/suite/chat/modules/multichat/03_tabs.js",
        "botui/ui/suite/chat/modules/multichat/04_socket.js",
        "botui/ui/suite/chat/modules/multichat/05_send.js",
        "botui/ui/suite/chat/modules/multichat/06_events.js",
        "botui/ui/suite/chat/modules/multichat/07_boot.js",
        "botui/ui/suite/partials/chat.html",
    ] {
        let lines = read_repo(relative)?.lines().count();
        assert!(lines <= 450, "{relative} has {lines} lines (max 450)");
    }
    Ok(())
}
