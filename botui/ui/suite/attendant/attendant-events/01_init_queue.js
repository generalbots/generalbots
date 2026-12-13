"use strict";

/* Console bootstrap: identity → join → queue → claim. The queue is read from
   `/api/attendance/queue` (only sessions the bot transferred to a human) and
   refreshed by the WebSocket plus a polling fallback. */

function initAttendantConsole() {
    setupEventListeners();
    renderJoinPanel();
    void bootstrapConsole();
}

async function bootstrapConsole() {
    attendantIdentity = await loadAttendantIdentity();
    if (!attendantIdentity || !attendantIdentity.authenticated) {
        renderQueueState("error", at("attendant-sign-in-required", "Sign in to use the attendant console."));
        renderJoinPanel();
        return;
    }
    await loadAgents();
    await loadQueue();
    startPolling();
}

function setupEventListeners() {
    const chatInput = document.getElementById("chatInput");
    if (chatInput) {
        chatInput.addEventListener("input", function () {
            this.style.height = "auto";
            this.style.height = Math.min(this.scrollHeight, 120) + "px";
        });
        chatInput.addEventListener("keydown", (event) => {
            if (event.key === "Enter" && !event.shiftKey) {
                event.preventDefault();
                sendMessage();
            }
        });
    }

    const statusBox = document.getElementById("attendantStatus");
    if (statusBox) {
        const toggle = () => {
            const dropdown = document.getElementById("statusDropdown");
            if (!dropdown) return;
            const open = !dropdown.classList.contains("show");
            dropdown.classList.toggle("show", open);
            statusBox.setAttribute("aria-expanded", open ? "true" : "false");
        };
        statusBox.addEventListener("click", toggle);
        statusBox.addEventListener("keydown", (event) => {
            if (event.target && event.target.closest && event.target.closest(".status-option")) return;
            if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                toggle();
            }
        });
    }

    document.querySelectorAll("#statusDropdown .status-option").forEach((option) => {
        option.addEventListener("click", (event) => {
            event.stopPropagation();
            setStatus(option.getAttribute("data-status"));
        });
    });

    document.addEventListener("click", (event) => {
        if (event.target.closest && event.target.closest("#attendantStatus")) return;
        const dropdown = document.getElementById("statusDropdown");
        if (dropdown) dropdown.classList.remove("show");
        const statusBox = document.getElementById("attendantStatus");
        if (statusBox) statusBox.setAttribute("aria-expanded", "false");
    });

    document.querySelectorAll(".queue-filters .filter-btn").forEach((button) => {
        button.addEventListener("click", () => filterQueue(button.getAttribute("data-filter")));
    });

    const joinButton = document.getElementById("attendantJoinBtn");
    if (joinButton) joinButton.addEventListener("click", () => joinAsAttendant());

    const transferClose = document.getElementById("transferClose");
    if (transferClose) transferClose.addEventListener("click", () => closeTransferModal());
    const transferCancel = document.getElementById("transferCancel");
    if (transferCancel) transferCancel.addEventListener("click", () => closeTransferModal());
    const transferConfirm = document.getElementById("transferConfirm");
    if (transferConfirm) transferConfirm.addEventListener("click", () => confirmTransfer());
    const transferModal = document.getElementById("transferModal");
    if (transferModal) {
        transferModal.addEventListener("click", (event) => {
            if (event.target === transferModal) closeTransferModal();
        });
        transferModal.addEventListener("keydown", (event) => {
            if (event.key === "Escape") closeTransferModal();
        });
    }
}

async function loadQueue() {
    if (queueInFlight) return;
    queueInFlight = true;
    const list = document.getElementById("conversationList");
    if (list && !conversations.length) list.setAttribute("aria-busy", "true");
    try {
        const rows = await attendantApi("/api/attendance/queue");
        conversations = Array.isArray(rows) ? rows : [];
        renderConversations();
        updateStats();
        if (ws && ws.readyState === WebSocket.OPEN) setConnectionState("live");
        else setConnectionState(navigator.onLine === false ? "offline" : "polling");
    } catch (error) {
        if (list) list.setAttribute("aria-busy", "false");
        if (error.status === 401) {
            renderQueueState("error", at("attendant-sign-in-required", "Sign in to use the attendant console."));
        } else if (error.status === 403) {
            renderQueueState("error", at("attendant-forbidden", "You do not have permission to use the attendant console."));
        } else {
            renderQueueState(
                "error",
                at("attendant-server-error", "The attendant service is unavailable. Try again."),
                () => loadQueue(),
            );
        }
        setConnectionState("offline");
    } finally {
        queueInFlight = false;
    }
}

async function claimConversation(sessionId) {
    if (!attendantJoined || !currentAttendantId) {
        showToast(at("attendant-join-first", "Join as an attendant before claiming a conversation."), "warning");
        return;
    }
    try {
        await attendantApi("/api/attendance/assign", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ session_id: sessionId, attendant_id: currentAttendantId }),
        });
        showToast(at("attendant-toast-assigned", "Conversation assigned to you"), "success");
        await loadQueue();
    } catch (error) {
        showToast(attendantApiError(error), "error");
        await loadQueue();
    }
}

async function selectConversation(sessionId) {
    currentSessionId = sessionId;
    conversationHistory = [];
    const conv = conversations.find((item) => item.session_id === sessionId);
    if (!conv) return;

    document.querySelectorAll(".conversation-item").forEach((item) => {
        const active = item.getAttribute("data-session-id") === sessionId;
        item.classList.toggle("active", active);
        if (active) item.classList.remove("unread");
    });

    const noConversation = document.getElementById("noConversation");
    const activeChat = document.getElementById("activeChat");
    if (noConversation) noConversation.style.display = "none";
    if (activeChat) activeChat.style.display = "flex";

    const avatar = document.getElementById("customerAvatar");
    const name = document.getElementById("customerName");
    const channel = document.getElementById("customerChannel");
    const status = document.getElementById("customerStatusText");
    if (avatar) avatar.textContent = (conv.user_name || "A").charAt(0).toUpperCase();
    if (name) name.textContent = conv.user_name || at("attendant-anonymous", "Anonymous");
    if (channel) {
        channel.textContent = conv.channel || "web";
        channel.className = "channel-tag channel-" + String(conv.channel || "web").toLowerCase();
    }
    if (status) {
        status.textContent = at("attendant-status-" + (conv.status || "waiting"), conv.status || "waiting");
    }

    const details = document.getElementById("customerDetails");
    if (details) details.hidden = false;
    const email = document.getElementById("detailEmail");
    if (email) email.textContent = conv.user_email || "—";
    const phone = document.getElementById("detailPhone");
    if (phone) phone.textContent = "—";
    const tags = document.getElementById("detailTags");
    if (tags) tags.innerHTML = "";

    await loadMessages(sessionId);
    await loadInsights(sessionId);
    loadHistoricalConversation();
    if (window.AttendantQueueToggle) window.AttendantQueueToggle(false);

    if (!attendantIsJoined(conv.assigned_to)) {
        await claimConversation(sessionId);
    }
}

function startPolling() {
    if (pollTimer) return;
    pollTimer = setInterval(() => {
        if (document.hidden) return;
        if (!attendantJoined) return;
        void loadQueue();
    }, ATTENDANT_POLL_MS);
}

function stopPolling() {
    if (!pollTimer) return;
    clearInterval(pollTimer);
    pollTimer = null;
}

document.addEventListener("visibilitychange", () => {
    if (!document.hidden && attendantJoined) void loadQueue();
});

window.addEventListener("online", () => {
    if (attendantJoined) void loadQueue();
});

(function () {
    const start = async () => {
        initAttendantConsole();
    };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start);
    else start();
})();

/* The shell can close the console window without unloading the page. */
if (window.GBAppLifecycle && typeof window.GBAppLifecycle.onCleanup === "function") {
    window.GBAppLifecycle.onCleanup("attendant", function () {
        stopPolling();
        if (reconnectTimer) {
            clearTimeout(reconnectTimer);
            reconnectTimer = null;
        }
        if (ws) {
            ws.onclose = null;
            ws.close();
            ws = null;
        }
    });
}
