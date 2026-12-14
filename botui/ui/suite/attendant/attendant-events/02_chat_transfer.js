"use strict";

/* Conversation pane: authoritative message history, reply, claim and the
   resolved-conversation list. */

async function loadMessages(sessionId) {
    const container = document.getElementById("chatMessages");
    if (!container) return;
    container.innerHTML = "";
    const loading = document.createElement("div");
    loading.className = "loading-spinner";
    loading.setAttribute("role", "status");
    container.appendChild(loading);
    try {
        const payload = await attendantApi(
            "/api/attendance/sessions/" + encodeURIComponent(sessionId) + "/messages",
        );
        container.innerHTML = "";
        const messages = payload && Array.isArray(payload.messages) ? payload.messages : [];
        if (!messages.length) {
            addSystemMessage(at("attendant-no-messages", "No messages yet."));
            return;
        }
        messages.forEach((message) => {
            const type = message.sender === "customer" ? "customer" : message.sender === "system" ? "system" : "attendant";
            if (type === "system") addSystemMessage(message.content, message.created_at);
            else addMessage(type, message.content, message.created_at);
        });
    } catch (error) {
        container.innerHTML = "";
        addSystemMessage(attendantApiError(error));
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

async function sendMessage() {
    const input = document.getElementById("chatInput");
    if (!input) return;
    const message = input.value.trim();
    if (!message) return;
    if (!currentSessionId) {
        showToast(at("attendant-select-first", "Select a conversation first."), "warning");
        return;
    }
    if (!attendantJoined || !currentAttendantId) {
        showToast(at("attendant-join-first", "Join as an attendant before replying."), "warning");
        return;
    }
    const sendButton = document.getElementById("sendBtn");
    if (sendButton) sendButton.disabled = true;
    try {
        await attendantApi("/api/attendance/respond", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                session_id: currentSessionId,
                message: message,
                attendant_id: currentAttendantId,
            }),
        });
        input.value = "";
        input.style.height = "auto";
        conversationHistory.push({
            role: "attendant",
            content: message,
            timestamp: new Date().toISOString(),
        });
        showToast(at("attendant-toast-message-sent", "Message sent"), "success");
        await loadMessages(currentSessionId);
        await loadQueue();
        if (llmAssistConfig.smart_replies_enabled) loadSmartReplies(currentSessionId);
    } catch (error) {
        showToast(attendantApiError(error), "error");
    } finally {
        if (sendButton) sendButton.disabled = false;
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
