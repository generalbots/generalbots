"use strict";

/* Conversation pane: authoritative message history, reply, claim and the
   resolved-conversation list. */

let replyInFlight = false;
let lastReplyAttempt = null;
const REPLY_ATTEMPT_PREFIX = "gb-attendant-reply-attempt:";

function newReplyId() {
    if (window.crypto && typeof window.crypto.randomUUID === "function") {
        return window.crypto.randomUUID();
    }
    return "reply-" + Date.now().toString(36) + "-" + Math.random().toString(36).slice(2);
}

/* #4314 — one logical reply keeps its id across retries, so an uncertain
   first attempt cannot be saved or handed off a second time. */
function replyIdFor(sent) {
    if (
        lastReplyAttempt &&
        lastReplyAttempt.id === sent.id &&
        lastReplyAttempt.revision === sent.revision &&
        lastReplyAttempt.text === sent.text
    ) {
        return lastReplyAttempt.clientMessageId;
    }
    let stored = null;
    try {
        const raw = window.sessionStorage && window.sessionStorage.getItem(REPLY_ATTEMPT_PREFIX + sent.id);
        if (raw) stored = JSON.parse(raw);
    } catch (error) {
        stored = null;
    }
    const previous = stored && stored.revision === sent.revision && stored.text === sent.text
        ? stored
        : null;
    const clientMessageId = previous && previous.clientMessageId ? previous.clientMessageId : newReplyId();
    lastReplyAttempt = {
        id: sent.id,
        revision: sent.revision,
        text: sent.text,
        clientMessageId: clientMessageId,
    };
    try {
        if (window.sessionStorage) {
            window.sessionStorage.setItem(
                REPLY_ATTEMPT_PREFIX + sent.id,
                JSON.stringify(lastReplyAttempt),
            );
        }
    } catch (error) {
        /* private mode keeps the attempt for this page only */
    }
    return clientMessageId;
}

function clearReplyAttempt(sessionId, clientMessageId) {
    if (
        lastReplyAttempt &&
        lastReplyAttempt.id === sessionId &&
        lastReplyAttempt.clientMessageId === clientMessageId
    ) {
        lastReplyAttempt = null;
        try {
            if (window.sessionStorage) {
                window.sessionStorage.removeItem(REPLY_ATTEMPT_PREFIX + sessionId);
            }
        } catch (error) {
            /* private mode has no stored attempt to clear */
        }
    }
}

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
        const payload = await attendantApiFallback(
            "/api/attendant/sessions/" + encodeURIComponent(sessionId),
            {},
            "/api/attendance/sessions/" + encodeURIComponent(sessionId) + "/messages",
            {},
        );
        if (!isCurrent()) return false;
        container.innerHTML = "";
        if (payload && payload.session) {
            const normalized = attendantNormalizeSession(payload.session);
            const existing = conversations.find((item) => item.session_id === sessionId);
            if (existing && normalized) {
                Object.assign(existing, normalized);
                if (typeof renderSessionTags === "function") renderSessionTags(existing);
            }
        }
        const rawMessages = payload && Array.isArray(payload.messages) ? payload.messages : [];
        const messages = rawMessages.map(attendantNormalizeMessage);
        if (!messages.length) {
            addSystemMessage(at("attendant-no-messages", "No messages yet."));
            return true;
        }
        messages.forEach((message) => {
            if (message.sender === "system") addSystemMessage(message.content, message.created_at);
            else addMessage(message.sender, message.content, message.created_at, message.attachments, message.is_internal);
        });
        return true;
    } catch (error) {
        if (!isCurrent()) return false;
        renderTranscriptError(sessionId, error);
        return false;
    }
}

function addMessage(type, content, time, attachments, isInternal) {
    const container = document.getElementById("chatMessages");
    if (!container) return;
    const timeStr = time
        ? formatTime(time)
        : gbFormatTime(new Date(), { hour: "2-digit", minute: "2-digit" });
    const row = document.createElement("div");
    row.className = "message " + type + (isInternal ? " internal" : "");
    const avatar = document.createElement("div");
    avatar.className = "message-avatar" + (type === "attendant" ? " bot" : "");
    avatar.textContent = type === "customer" ? "C" : type === "system" ? "·" : "A";
    const body = document.createElement("div");
    body.className = "message-content";
    const bubble = document.createElement("div");
    bubble.className = "message-bubble";
    bubble.textContent = content;
    body.appendChild(bubble);
    if (Array.isArray(attachments) && attachments.length) {
        const list = document.createElement("div");
        list.className = "message-attachments";
        attachments.forEach((attachment) => {
            const link = document.createElement("a");
            link.className = "message-attachment";
            link.href = attachment && attachment.url ? attachment.url : "#";
            link.target = "_blank";
            link.rel = "noopener";
            link.textContent = (attachment && (attachment.name || attachment.content_type)) || "";
            list.appendChild(link);
        });
        body.appendChild(list);
    }
    const meta = document.createElement("div");
    meta.className = "message-meta";
    const stamp = document.createElement("span");
    stamp.textContent = timeStr;
    meta.appendChild(stamp);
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
    // #3978/#4314 — remember the exact draft version being submitted. The reply
    // can take a while, and the agent may keep typing (or switch conversation).
    const sent = draftSnapshot(sessionId, input);
    const clientMessageId = replyIdFor(sent);
    const cannedId =
        pendingCannedResponse && pendingCannedResponse.content === message ? pendingCannedResponse.id : null;
    replyInFlight = true;
    const sendButton = document.getElementById("sendBtn");
    if (sendButton) {
        sendButton.disabled = true;
        sendButton.setAttribute("aria-busy", "true");
    }
    try {
        const replyOptions = {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                session_id: sessionId,
                message: message,
                content: message,
                content_type: "text",
                sender_name: currentAttendantName,
                canned_response_id: cannedId,
                attendant_id: currentAttendantId,
                client_message_id: clientMessageId,
            }),
        };
        const result = await attendantApiFallback(
            "/api/attendant/sessions/" + encodeURIComponent(sessionId) + "/messages",
            replyOptions,
            "/api/attendance/respond",
            replyOptions,
        );
        if (!result || result.success !== true) {
            const detail = result && typeof result === "object" ? result.message || result.error || "" : "";
            throw new Error(detail || at("attendant-toast-error", "An error occurred"));
        }
        // Clear only the version that was sent; text typed meanwhile stays.
        if (clearSentDraft(sent, input) && currentSessionId === sent.id) {
            input.style.height = "auto";
        }
        clearReplyAttempt(sent.id, clientMessageId);
        if (cannedId) {
            pendingCannedResponse = null;
            if (typeof loadCannedResponses === "function") void loadCannedResponses();
        }
        const delivery = typeof result.delivery === "string" ? result.delivery : "";
        if (delivery === "handed_off" || delivery === "handoff_pending" || delivery === "persisted") {
            showToast(at("attendant-toast-message-accepted", "Message accepted for delivery"), "success");
        } else {
            showToast(at("attendant-toast-message-sent", "Message sent"), "success");
        }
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
        // Keep the submitted text and its retry id: the draft stays recoverable
        // and a retry cannot duplicate an already accepted reply.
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
    pendingCannedResponse = null;
    input.value = text;
    input.focus();
}

function useSuggestion(element) {
    const text = element ? element.querySelector(".suggested-reply-text") : null;
    const input = document.getElementById("chatInput");
    if (!input || !text) return;
    pendingCannedResponse = null;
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
