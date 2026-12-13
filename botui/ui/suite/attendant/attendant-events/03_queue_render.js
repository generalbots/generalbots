"use strict";

/* Queue rendering, filters and counters. */

function renderQueueState(kind, message, retry) {
    const list = document.getElementById("conversationList");
    if (!list) return;
    list.innerHTML = "";
    list.setAttribute("aria-busy", "false");
    const wrapper = document.createElement("div");
    wrapper.className = "empty-queue";
    wrapper.setAttribute("role", kind === "error" ? "alert" : "status");
    wrapper.setAttribute("aria-live", kind === "error" ? "assertive" : "polite");
    const title = document.createElement("p");
    title.textContent = message;
    wrapper.appendChild(title);
    if (kind === "empty" && !attendantJoined) {
        const hint = document.createElement("small");
        hint.textContent = at("attendant-join-desc", "Register this signed-in account to receive conversations transferred from the bot.");
        wrapper.appendChild(hint);
        const button = document.createElement("button");
        button.type = "button";
        button.className = "action-btn primary";
        button.textContent = at("attendant-join", "Join as attendant");
        button.addEventListener("click", () => joinAsAttendant());
        wrapper.appendChild(button);
    } else if (kind === "empty") {
        const hint = document.createElement("small");
        hint.textContent = at("attendant-new-conversations-appear", "Transferred conversations will appear here.");
        wrapper.appendChild(hint);
    } else if (typeof retry === "function") {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "action-btn";
        button.textContent = at("attendant-retry", "Retry");
        button.addEventListener("click", retry);
        wrapper.appendChild(button);
    }
    list.appendChild(wrapper);
}

function attendantIsJoined(agentId) {
    if (!agentId) return false;
    return attendants.some((agent) => agent.agent_id === agentId);
}

function conversationMatchesFilter(conv) {
    if (queueFilter === "waiting") return conv.status === "waiting" || conv.status === "queued";
    if (queueFilter === "mine") return !!currentAttendantId && conv.assigned_to === currentAttendantId;
    if (queueFilter === "high") return Number(conv.priority) >= 2;
    return true;
}

function renderConversations() {
    const list = document.getElementById("conversationList");
    if (!list) return;
    if (!conversations.length) {
        renderQueueState("empty", at("attendant-queue-empty", "No conversations waiting"));
        return;
    }
    const rows = conversations.filter(conversationMatchesFilter);
    if (!rows.length) {
        renderQueueState("empty", at("attendant-filter-empty", "No conversations match this filter."));
        return;
    }
    rows.sort((a, b) => {
        if (Number(b.priority) !== Number(a.priority)) return Number(b.priority) - Number(a.priority);
        return Number(b.waiting_time_seconds) - Number(a.waiting_time_seconds);
    });
    list.innerHTML = "";
    list.setAttribute("aria-busy", "false");
    rows.forEach((conv) => {
        const row = document.createElement("div");
        row.className = "conversation-item";
        row.setAttribute("role", "button");
        row.setAttribute("tabindex", "0");
        row.setAttribute("data-session-id", conv.session_id);
        if (conv.session_id === currentSessionId) row.classList.add("active");
        if (conv.status === "waiting" || conv.status === "queued") row.classList.add("unread");

        const header = document.createElement("div");
        header.className = "conversation-header";
        const name = document.createElement("span");
        name.className = "customer-name";
        name.textContent = conv.user_name || at("attendant-anonymous", "Anonymous");
        const when = document.createElement("span");
        when.className = "conversation-time";
        when.textContent = formatTime(conv.last_message_time);
        header.appendChild(name);
        header.appendChild(when);

        const preview = document.createElement("div");
        preview.className = "conversation-preview";
        preview.textContent = conv.last_message || "";

        const meta = document.createElement("div");
        meta.className = "conversation-meta";
        const channel = document.createElement("span");
        channel.className = "channel-tag channel-" + String(conv.channel || "web").toLowerCase();
        channel.textContent = conv.channel || "web";
        const status = document.createElement("span");
        status.className = "conversation-status status-" + String(conv.status || "waiting");
        status.textContent = at("attendant-status-" + (conv.status || "waiting"), conv.status || "waiting");
        const wait = document.createElement("span");
        wait.className = "waiting-time" + (Number(conv.waiting_time_seconds) > 300 ? " long" : "");
        wait.textContent = formatWaitTime(conv.waiting_time_seconds);
        meta.appendChild(channel);
        meta.appendChild(status);
        meta.appendChild(wait);

        if (
            !attendantIsJoined(conv.assigned_to) &&
            (conv.status === "waiting" || conv.status === "queued" || conv.status === "assigned")
        ) {
            const claim = document.createElement("button");
            claim.type = "button";
            claim.className = "action-btn primary conversation-claim";
            claim.textContent = at("attendant-claim", "Claim");
            claim.addEventListener("click", (event) => {
                event.stopPropagation();
                claimConversation(conv.session_id);
            });
            meta.appendChild(claim);
        }

        row.appendChild(header);
        row.appendChild(preview);
        row.appendChild(meta);
        const open = () => selectConversation(conv.session_id);
        row.addEventListener("click", open);
        row.addEventListener("keydown", (event) => {
            if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                open();
            }
        });
        list.appendChild(row);
    });
}

function updateStats() {
    const waiting = conversations.filter((c) => c.status === "waiting" || c.status === "queued").length;
    const active = conversations.filter((c) => c.status === "active" || c.status === "assigned").length;
    const resolved = conversations.filter((c) => c.status === "resolved").length;
    const mine = conversations.filter((c) => currentAttendantId && c.assigned_to === currentAttendantId).length;
    const set = (id, value) => {
        const node = document.getElementById(id);
        if (node) node.textContent = String(value);
    };
    set("waitingCount", waiting);
    set("activeCount", active);
    set("resolvedCount", resolved);
    set("allBadge", conversations.length);
    set("waitingBadge", waiting);
    set("mineBadge", mine);
}

function filterQueue(filter) {
    queueFilter = filter || "all";
    document.querySelectorAll(".queue-filters .filter-btn").forEach((button) => {
        const active = button.getAttribute("data-filter") === queueFilter;
        button.classList.toggle("active", active);
        button.setAttribute("aria-pressed", active ? "true" : "false");
    });
    renderConversations();
}
