"use strict";

/* Transfer, resolve, status and the optional LLM assist panel. */

let selectedTransferTarget = null;

function showTransferModal() {
    if (!currentSessionId) {
        showToast(at("attendant-select-first", "Select a conversation first."), "warning");
        return;
    }
    const list = document.getElementById("attendantList");
    if (!list) return;
    const targets = attendants.filter(
        (agent) => agent.agent_id !== currentAttendantId && agent.available,
    );
    list.innerHTML = "";
    if (!targets.length) {
        const empty = document.createElement("p");
        empty.className = "empty-message";
        empty.textContent = at("attendant-transfer-no-agents", "No other attendants are online.");
        list.appendChild(empty);
    } else {
        targets.forEach((agent) => {
            const option = document.createElement("div");
            option.className = "attendant-option";
            option.setAttribute("role", "listitem");
            option.setAttribute("tabindex", "0");
            const dot = document.createElement("span");
            dot.className = "status-indicator " + (agent.status || "online");
            dot.setAttribute("aria-hidden", "true");
            const body = document.createElement("div");
            const name = document.createElement("div");
            name.style.fontWeight = "500";
            name.textContent = agent.name;
            const meta = document.createElement("div");
            meta.style.fontSize = "var(--id-text-xs)";
            meta.style.color = "var(--text-secondary)";
            meta.textContent = at("attendant-status-" + (agent.status || "online"), agent.status || "online");
            body.appendChild(name);
            body.appendChild(meta);
            option.appendChild(dot);
            option.appendChild(body);
            option.addEventListener("click", () => selectTransferTarget(option, agent.agent_id));
            option.addEventListener("keydown", (event) => {
                if (event.key === "Enter" || event.key === " ") {
                    event.preventDefault();
                    selectTransferTarget(option, agent.agent_id);
                }
            });
            list.appendChild(option);
        });
    }
    selectedTransferTarget = null;
    const modal = document.getElementById("transferModal");
    if (modal) modal.classList.add("show");
    const first = list.querySelector(".attendant-option");
    if (first) first.focus();
}

function closeTransferModal() {
    const modal = document.getElementById("transferModal");
    if (modal) modal.classList.remove("show");
    const reason = document.getElementById("transferReason");
    if (reason) reason.value = "";
    selectedTransferTarget = null;
}

function selectTransferTarget(element, agentId) {
    document.querySelectorAll(".attendant-option").forEach((option) => {
        option.classList.remove("selected");
    });
    element.classList.add("selected");
    selectedTransferTarget = agentId;
}

async function confirmTransfer() {
    if (!selectedTransferTarget || !currentSessionId) {
        showToast(at("attendant-select-attendant", "Select an attendant first."), "warning");
        return;
    }
    const reasonInput = document.getElementById("transferReason");
    const reason = reasonInput ? reasonInput.value : "";
    const conv = conversations.find((item) => item.session_id === currentSessionId);
    const sessionId = currentSessionId;
    try {
        const transferOptions = {
            method: "PUT",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                to_agent_id: selectedTransferTarget,
                from_agent_id: currentAttendantId,
                reason: reason,
                expected_transfer_count: conv ? conv.transfer_count : undefined,
            }),
        };
        try {
            await attendantApi(
                "/api/attendant/sessions/" + encodeURIComponent(sessionId) + "/transfer",
                transferOptions,
            );
        } catch (error) {
            if (error.status !== 404 && error.status !== 405) throw error;
            await attendantApi("/api/attendance/transfer", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({
                    session_id: sessionId,
                    from_attendant_id: currentAttendantId,
                    to_attendant_id: selectedTransferTarget,
                    reason: reason,
                }),
            });
        }
        showToast(at("attendant-toast-transferred", "Conversation transferred successfully"), "success");
        closeTransferModal();
        closeConversation();
        await loadQueue();
    } catch (error) {
        showToast(attendantApiError(error), "error");
    }
}

function closeConversation() {
    invalidateTranscript();
    currentSessionId = null;
    const noConversation = document.getElementById("noConversation");
    const activeChat = document.getElementById("activeChat");
    if (noConversation) noConversation.style.display = "flex";
    if (activeChat) activeChat.style.display = "none";
    const details = document.getElementById("customerDetails");
    if (details) details.hidden = true;
    document.querySelectorAll(".conversation-item").forEach((item) => item.classList.remove("active"));
}

async function setStatus(status) {
    const allowed = ["online", "busy", "away", "offline"];
    if (allowed.indexOf(status) === -1) return;
    if (!attendantJoined || !currentAttendantId) {
        showToast(at("attendant-join-first", "Join as an attendant before changing your status."), "warning");
        return;
    }
    currentAttendantStatus = status;
    updateAttendantHeader();
    const dropdown = document.getElementById("statusDropdown");
    if (dropdown) dropdown.classList.remove("show");
    try {
        const agent = await attendantApiFallback(
            "/api/attendant/agents/" + encodeURIComponent(currentAttendantId) + "/status",
            {
                method: "PUT",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ status: status }),
            },
            "/api/attendance/agents/" + encodeURIComponent(currentAttendantId) + "/status",
            {
                method: "PUT",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ status: status }),
            },
        );
        if (agent && agent.status) currentAttendantStatus = agent.status;
        updateAttendantHeader();
        const text = document.getElementById("statusText");
        if (text) text.textContent = at(attendantStatusKey(currentAttendantStatus), currentAttendantStatus);
    } catch (error) {
        showToast(attendantApiError(error), "error");
        await loadAgents();
    }
}

async function loadInsights(sessionId, selection) {
    const stillSelected = () =>
        typeof selectionIsCurrent === "function"
            ? selectionIsCurrent(selection)
            : sessionId === currentSessionId;
    if (!stillSelected()) return;
    const sentiment = document.getElementById("sentimentValue");
    const intent = document.getElementById("intentValue");
    const summary = document.getElementById("summaryValue");
    if (sentiment) sentiment.textContent = at("attendant-insights-analyzing", "Analyzing…");
    if (intent) intent.textContent = at("attendant-insights-analyzing", "Analyzing…");
    if (summary) summary.textContent = at("attendant-insights-analyzing", "Analyzing…");

    const conv = conversations.find((item) => item.session_id === sessionId);
    try {
        if (conv && conv.bot_id) {
            const config = await attendantApi("/api/attendance/llm/config/" + encodeURIComponent(conv.bot_id));
            if (!stillSelected()) return;
            if (config && typeof config === "object") llmAssistConfig = config;
        }
    } catch (e) {
        gbLog.debug("LLM assist config not available");
    }
    if (!stillSelected()) return;

    try {
        if (llmAssistConfig.auto_summary_enabled) {
            const data = await attendantApi("/api/attendance/llm/summary/" + encodeURIComponent(sessionId));
            if (!stillSelected()) return;
            if (data && data.success && data.summary) {
                if (summary) summary.textContent = data.summary.brief || at("attendant-summary-empty", "No summary available");
                if (intent) intent.textContent = (data.summary.customer_needs || []).join(", ") || at("attendant-intent-general", "General inquiry");
            }
        } else if (summary && conv) {
            summary.textContent = (conv.user_name || at("attendant-anonymous", "Anonymous")) + " · " + (conv.channel || "web");
            if (intent) intent.textContent = at("attendant-intent-general", "General inquiry");
        }

        if (llmAssistConfig.sentiment_enabled && conv && conv.last_message) {
            const data = await attendantApi("/api/attendance/llm/sentiment", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({
                    session_id: sessionId,
                    message: conv.last_message,
                    history: conversationHistory,
                }),
            });
            if (!stillSelected()) return;
            if (data && data.success && data.sentiment && sentiment) {
                const overall = data.sentiment.overall || "neutral";
                const css = overall === "positive" ? "sentiment-positive" : overall === "negative" ? "sentiment-negative" : "sentiment-neutral";
                sentiment.innerHTML = "";
                const badge = document.createElement("span");
                badge.className = "sentiment-indicator " + css;
                badge.textContent = at("attendant-sentiment-" + overall, overall);
                sentiment.appendChild(badge);
            }
        } else if (sentiment) {
            sentiment.textContent = at("attendant-sentiment-neutral", "Neutral");
        }

        if (llmAssistConfig.smart_replies_enabled) await loadSmartReplies(sessionId, selection);
        else loadDefaultReplies();
    } catch (error) {
        if (!stillSelected()) return;
        if (sentiment) sentiment.textContent = at("attendant-sentiment-neutral", "Neutral");
        loadDefaultReplies();
    }
}

async function loadSmartReplies(sessionId, selection) {
    const stillSelected = () =>
        selection && typeof selectionIsCurrent === "function"
            ? selectionIsCurrent(selection)
            : sessionId === currentSessionId;
    try {
        const data = await attendantApi("/api/attendance/llm/smart-replies", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ session_id: sessionId, history: conversationHistory }),
        });
        if (!stillSelected()) return;
        if (data && data.success && Array.isArray(data.replies) && data.replies.length) {
            const host = document.getElementById("suggestedReplies");
            if (!host) return;
            host.innerHTML = "";
            data.replies.forEach((reply) => {
                const card = document.createElement("div");
                card.className = "suggested-reply";
                card.setAttribute("role", "button");
                card.setAttribute("tabindex", "0");
                const text = document.createElement("div");
                text.className = "suggested-reply-text";
                text.textContent = reply.text;
                const meta = document.createElement("div");
                meta.className = "suggestion-meta";
                const confidence = document.createElement("span");
                confidence.className = "suggestion-confidence";
                confidence.textContent = Math.round((reply.confidence || 0) * 100) + "%";
                meta.appendChild(confidence);
                card.appendChild(text);
                card.appendChild(meta);
                card.addEventListener("click", () => useSuggestion(card));
                card.addEventListener("keydown", (event) => {
                    if (event.key === "Enter" || event.key === " ") {
                        event.preventDefault();
                        useSuggestion(card);
                    }
                });
                host.appendChild(card);
            });
            return;
        }
    } catch (e) {
        gbLog.debug("Smart replies unavailable");
    }
    if (!stillSelected()) return;
    loadDefaultReplies();
}

function loadDefaultReplies() {
    const host = document.getElementById("suggestedReplies");
    if (!host) return;
    const replies = [
        at("attendant-reply-greeting", "Hello! How can I help you today?"),
        at("attendant-reply-help", "I'd be happy to help with that. Let me look into it."),
        at("attendant-reply-anything", "Is there anything else I can help you with?"),
    ];
    host.innerHTML = "";
    replies.forEach((text) => {
        const card = document.createElement("div");
        card.className = "suggested-reply";
        card.setAttribute("role", "button");
        card.setAttribute("tabindex", "0");
        const body = document.createElement("div");
        body.className = "suggested-reply-text";
        body.textContent = text;
        card.appendChild(body);
        card.addEventListener("click", () => useSuggestion(card));
        card.addEventListener("keydown", (event) => {
            if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                useSuggestion(card);
            }
        });
        host.appendChild(card);
    });
}

async function generateTips(sessionId, customerMessage) {
    if (!llmAssistConfig.tips_enabled) return;
    try {
        const data = await attendantApi("/api/attendance/llm/tips", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                session_id: sessionId,
                customer_message: customerMessage,
                history: conversationHistory,
            }),
        });
        if (data && data.success && Array.isArray(data.tips) && data.tips.length) {
            displayTips(data.tips);
        }
    } catch (e) {
        gbLog.debug("Tips unavailable");
    }
}

function displayTips(tips) {
    let box = document.getElementById("tipsContainer");
    if (!box) {
        const section = document.querySelector(".insights-sidebar .sidebar-section");
        if (!section) return;
        box = document.createElement("div");
        box.id = "tipsContainer";
        box.className = "ai-insight";
        const header = document.createElement("div");
        header.className = "insight-header";
        const label = document.createElement("span");
        label.className = "insight-label";
        label.textContent = at("attendant-ai-tips", "Tips");
        header.appendChild(label);
        const value = document.createElement("div");
        value.className = "insight-value";
        value.id = "tipsValue";
        box.appendChild(header);
        box.appendChild(value);
        section.insertBefore(box, section.firstChild);
    }
    const value = document.getElementById("tipsValue");
    if (!value) return;
    value.innerHTML = "";
    tips.forEach((tip) => {
        const line = document.createElement("div");
        line.style.marginBottom = "8px";
        line.textContent = tip.content;
        value.appendChild(line);
    });
    const urgent = tips.find((tip) => tip.priority === 1);
    if (urgent) showToast(urgent.content, "info");
}

async function polishMessage() {
    if (!llmAssistConfig.polish_enabled) {
        showToast(at("attendant-polish-disabled", "Message polish is disabled."), "info");
        return;
    }
    const input = document.getElementById("chatInput");
    if (!input || !currentSessionId) return;
    const message = input.value.trim();
    if (!message) {
        showToast(at("attendant-polish-empty", "Enter a message first."), "info");
        return;
    }
    try {
        const data = await attendantApi("/api/attendance/llm/polish", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ session_id: currentSessionId, message: message, tone: "professional" }),
        });
        if (data && data.success && data.polished) {
            input.value = data.polished;
            input.style.height = "auto";
            input.style.height = Math.min(input.scrollHeight, 120) + "px";
            showToast(at("attendant-polish-done", "Message polished."), "success");
        }
    } catch (error) {
        showToast(attendantApiError(error), "error");
    }
}
