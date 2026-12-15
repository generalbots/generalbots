"use strict";

/* Conversation pane: authoritative message history, reply, claim and the
   resolved-conversation list. */

let replyInFlight = false;

function draftSnapshot(sessionId, input) {
    const drafts = window.GBAttendantDrafts;
    if (drafts && typeof drafts.snapshot === "function") {
        // Persist exactly what is submitted (a quick reply sets the field
        // without an input event), so the snapshot's revision matches storage.
        if (typeof drafts.save === "function") drafts.save();
        return drafts.snapshot();
    }
    return { id: sessionId, revision: null, text: input.value };
}

function clearSentDraft(sent, input) {
    if (window.GBAttendantDrafts && typeof window.GBAttendantDrafts.clear === "function") {
        return window.GBAttendantDrafts.clear(sent);
    }
    if (sent.id !== currentSessionId || input.value !== sent.text) return false;
    input.value = "";
    return true;
}

/* #3977 — the shipped transcript only paints while its own read is the newest
   and its session is still the selected one. An older read (another customer,
   or the same customer reopened) never replaces the spinner, the messages or
   the error state of the current selection. */
async function loadMessages(sessionId) {
    const container = document.getElementById("chatMessages");
    if (!container) return false;
    if (sessionId !== currentSessionId) return false;
    const read = beginTranscriptRead(sessionId);
    const isCurrent = () => transcriptReadIsCurrent(read) && sessionId === currentSessionId;
    if (!isCurrent()) return false;
    container.innerHTML = "";
    const loading = document.createElement("div");
    loading.className = "loading-spinner";
    loading.setAttribute("role", "status");
    container.appendChild(loading);
    try {
        const payload = await attendantApi(
            "/api/attendance/sessions/" + encodeURIComponent(sessionId) + "/messages",
        );
        if (!isCurrent()) return false;
        container.innerHTML = "";
        const messages = payload && Array.isArray(payload.messages) ? payload.messages : [];
        if (!messages.length) {
            addSystemMessage(at("attendant-no-messages", "No messages yet."));
            return true;
        }
        messages.forEach((message) => {
            const type = message.sender === "customer" ? "customer" : message.sender === "system" ? "system" : "attendant";
            if (type === "system") addSystemMessage(message.content, message.created_at);
            else addMessage(type, message.content, message.created_at);
        });
        return true;
    } catch (error) {
        if (!isCurrent()) return false;
        renderTranscriptError(sessionId, error);
        return false;
    }
}

function addMessage(type, content, time) {
    const container = document.getElementById("chatMessages");
    if (!container) return;
    const timeStr = time
        ? formatTime(time)
        : gbFormatTime(new Date(), { hour: "2-digit", minute: "2-digit" });
    const row = document.createElement("div");
    row.className = "message " + type;
    const avatar = document.createElement("div");
    avatar.className = "message-avatar" + (type === "attendant" ? " bot" : "");
    avatar.textContent = type === "customer" ? "C" : type === "system" ? "·" : "A";
    const body = document.createElement("div");
    body.className = "message-content";
    const bubble = document.createElement("div");
    bubble.className = "message-bubble";
    bubble.textContent = content;
    const meta = document.createElement("div");
    meta.className = "message-meta";
    const stamp = document.createElement("span");
    stamp.textContent = timeStr;
    meta.appendChild(stamp);
    body.appendChild(bubble);
    body.appendChild(meta);
    row.appendChild(avatar);
    row.appendChild(body);
    container.appendChild(row);
    container.scrollTop = container.scrollHeight;
}

function addSystemMessage(content, time) {
    const container = document.getElementById("chatMessages");
    if (!container) return;
    const row = document.createElement("div");
    row.className = "message system";
    const body = document.createElement("div");
    body.className = "message-content";
    const bubble = document.createElement("div");
    bubble.className = "message-bubble";
    bubble.textContent = content;
    body.appendChild(bubble);
    if (time) {
        const meta = document.createElement("div");
        meta.className = "message-meta";
        const stamp = document.createElement("span");
        stamp.textContent = formatTime(time);
        meta.appendChild(stamp);
        body.appendChild(meta);
    }
    row.appendChild(body);
    container.appendChild(row);
    container.scrollTop = container.scrollHeight;
}

function renderTranscriptError(sessionId, error) {
    const container = document.getElementById("chatMessages");
    if (!container) return;
    container.innerHTML = "";
    const state = document.createElement("div");
    state.className = "empty-queue transcript-state";
    state.setAttribute("role", "alert");
    const text = document.createElement("p");
    text.textContent = attendantApiError(error);
    state.appendChild(text);
    const retry = document.createElement("button");
    retry.type = "button";
    retry.className = "action-btn";
    retry.textContent = at("attendant-retry", "Retry");
    retry.addEventListener("click", () => {
        void loadMessages(sessionId);
    });
    state.appendChild(retry);
    container.appendChild(state);
}

async function sendMessage() {
    if (replyInFlight) return;
    const input = document.getElementById("chatInput");
    if (!input) return;
    const message = input.value.trim();
    if (!message) return;
    const sessionId = currentSessionId;
    if (!sessionId) {
        showToast(at("attendant-select-first", "Select a conversation first."), "warning");
        return;
    }
    if (!attendantJoined || !currentAttendantId) {
        showToast(at("attendant-join-first", "Join as an attendant before replying."), "warning");
        return;
    }
    // #3978 — remember the exact draft version being submitted. The reply can
    // take a while, and the agent may keep typing (or switch conversation).
    const sent = draftSnapshot(sessionId, input);
    replyInFlight = true;
    const sendButton = document.getElementById("sendBtn");
    if (sendButton) {
        sendButton.disabled = true;
        sendButton.setAttribute("aria-busy", "true");
    }
    try {
        await attendantApi("/api/attendance/respond", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                session_id: sessionId,
                message: message,
                attendant_id: currentAttendantId,
            }),
        });
        // Clear only the version that was sent; text typed meanwhile stays.
        if (clearSentDraft(sent, input) && currentSessionId === sent.id) {
            input.style.height = "auto";
        }
        showToast(at("attendant-toast-message-sent", "Message sent"), "success");
        if (currentSessionId === sent.id) {
            conversationHistory.push({
                role: "attendant",
                content: message,
                timestamp: new Date().toISOString(),
            });
            await loadMessages(sent.id);
        }
        await loadQueue();
        if (currentSessionId === sent.id && llmAssistConfig.smart_replies_enabled) {
            loadSmartReplies(sent.id);
        }
    } catch (error) {
        // The submitted text is still in the composer (or its draft store), so
        // a failure never replaces newer input.
        showToast(attendantApiError(error), "error");
    } finally {
        replyInFlight = false;
        if (sendButton) {
            sendButton.disabled = false;
            sendButton.removeAttribute("aria-busy");
        }
    }
}

function useQuickResponse(text) {
    const input = document.getElementById("chatInput");
    if (!input) return;
    input.value = text;
    input.focus();
}

function useSuggestion(element) {
    const text = element ? element.querySelector(".suggested-reply-text") : null;
    const input = document.getElementById("chatInput");
    if (!input || !text) return;
    input.value = text.textContent.trim();
    input.focus();
}

function loadHistoricalConversation() {
    const box = document.getElementById("conversationHistory");
    if (!box) return;
    const resolved = conversations.filter((conv) => conv.status === "resolved").slice(0, 12);
    if (!resolved.length) {
        box.textContent = at("attendant-history-empty", "No previous conversations.");
        return;
    }
    box.innerHTML = "";
    resolved.forEach((conv) => {
        const item = document.createElement("div");
        item.className = "history-item";
        item.setAttribute("role", "button");
        item.setAttribute("tabindex", "0");
        const header = document.createElement("div");
        header.className = "history-header";
        const when = document.createElement("span");
        when.className = "history-date";
        when.textContent = formatTime(conv.last_message_time);
        header.appendChild(when);
        const summary = document.createElement("div");
        summary.className = "history-summary";
        summary.textContent = (conv.user_name || at("attendant-anonymous", "Anonymous")) + " · " + (conv.last_message || "");
        item.appendChild(header);
        item.appendChild(summary);
        const open = () => selectConversation(conv.session_id);
        item.addEventListener("click", open);
        item.addEventListener("keydown", (event) => {
            if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                open();
            }
        });
        box.appendChild(item);
    });
}
