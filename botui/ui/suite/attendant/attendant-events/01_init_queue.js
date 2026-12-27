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
    if (typeof loadReferenceData === "function") await loadReferenceData();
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

    const claimNextButton = document.getElementById("claimNextBtn");
    if (claimNextButton) claimNextButton.addEventListener("click", () => claimNextConversation());

    document.addEventListener("keydown", (event) => {
        if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return;
        if (event.key !== "n" && event.key !== "N") return;
        if (isTypingTarget(event.target)) return;
        if (!attendantJoined) return;
        const button = document.getElementById("claimNextBtn");
        if (!button || button.disabled) return;
        event.preventDefault();
        void claimNextConversation();
    });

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
        const rows = await attendantApiFallback(
            "/api/attendant/sessions?status=all&limit=100",
            {},
            "/api/attendance/queue",
            {},
        );
        conversations = (Array.isArray(rows) ? rows : [])
            .map(attendantNormalizeSession)
            .filter((conv) => conv && conv.session_id);
        renderConversations();
        updateStats();
        updateClaimNextButton();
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
        let updated = null;
        try {
            updated = await attendantApi(
                "/api/attendant/sessions/" + encodeURIComponent(sessionId) + "/assign",
                {
                    method: "PUT",
                    headers: { "Content-Type": "application/json" },
                    body: JSON.stringify({ agent_id: currentAttendantId }),
                },
            );
        } catch (error) {
            if (error.status !== 404 && error.status !== 405) throw error;
            updated = await attendantApi("/api/attendance/assign", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ session_id: sessionId, attendant_id: currentAttendantId }),
            });
        }
        const normalized = attendantNormalizeSession(updated);
        if (normalized) {
            const existing = conversations.find((item) => item.session_id === sessionId);
            if (existing) Object.assign(existing, normalized);
        }
        showToast(at("attendant-toast-assigned", "Conversation assigned to you"), "success");
        await loadQueue();
    } catch (error) {
        showToast(attendantApiError(error), "error");
        await loadQueue();
    }
}

function isTypingTarget(target) {
    if (!target) return false;
    if (target.isContentEditable) return true;
    return /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName || "");
}

function setClaimNextState(message, tone) {
    const state = document.getElementById("claimNextState");
    if (!state) return;
    state.textContent = message || "";
    if (message) state.removeAttribute("hidden");
    else state.setAttribute("hidden", "");
    if (tone) state.setAttribute("data-tone", tone);
}

function updateClaimNextButton() {
    const box = document.getElementById("queueClaimNext");
    const button = document.getElementById("claimNextBtn");
    if (!box || !button) return;
    box.hidden = !attendantJoined;
    button.disabled = !attendantJoined || claimNextInFlight;
    button.setAttribute("aria-busy", claimNextInFlight ? "true" : "false");
}

/* Take the head of the queue in one atomic server call. The server keeps the
   customer's position and wait time; the console only renders the outcome. */
async function claimNextConversation() {
    if (claimNextInFlight) return;
    if (!attendantJoined || !currentAttendantId) {
        const denied = at("attendant-claim-next-denied", "Join as an attendant before claiming the next conversation.");
        setClaimNextState(denied, "denied");
        showToast(denied, "warning");
        return;
    }
    claimNextInFlight = true;
    setClaimNextState(at("attendant-claim-next-in-progress", "Claiming the next conversation…"), "busy");
    updateClaimNextButton();
    try {
        const result = await attendantApiFallback(
            "/api/attendant/claim-next",
            {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ agent_id: currentAttendantId }),
            },
            "/api/attendance/claim-next",
            {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ attendant_id: currentAttendantId }),
            },
        );
        if (!result || result.status === "empty") {
            setClaimNextState(at("attendant-claim-next-empty", "No conversations are waiting. The queue is empty."), "empty");
            showToast(at("attendant-claim-next-empty", "No conversations are waiting. The queue is empty."), "info");
            await loadQueue();
            return;
        }
        if (result.status !== "claimed" || !result.session_id) {
            throw new Error(at("attendant-claim-next-unavailable", "The queue is unavailable right now. Try again."));
        }
        await loadQueue();
        const claimed = conversations.find((item) => item.session_id === result.session_id);
        const name = (claimed && claimed.user_name) || at("attendant-anonymous", "Anonymous");
        setClaimNextState("", "idle");
        showToast(
            at("attendant-claim-next-success", "Claimed {name} · queue position {position}", {
                name: name,
                position: result.queue_position || 1,
            }),
            "success",
        );
        await selectConversation(result.session_id);
    } catch (error) {
        if (error.status === 409) {
            const taken = at("attendant-claim-next-taken", "Another attendant claimed that conversation. The queue was refreshed.");
            setClaimNextState(taken, "denied");
            showToast(taken, "warning");
            await loadQueue();
        } else if (error.status === 403) {
            const denied = at("attendant-claim-next-denied", "Join as an attendant before claiming the next conversation.");
            setClaimNextState(denied, "denied");
            showToast(denied, "error");
        } else {
            const unavailable = at("attendant-claim-next-unavailable", "The queue is unavailable right now. Try again.");
            setClaimNextState(unavailable, "unavailable");
            showToast(unavailable, "error");
        }
    } finally {
        claimNextInFlight = false;
        updateClaimNextButton();
    }
}

/* #3977 — a transcript read belongs to the selection that started it. Every
   selection bumps the epoch and every read bumps the counter, so a late
   response (or a late failure) can never paint another customer's thread
   under the current header. */
let transcriptRead = 0;
let selectionEpoch = 0;

function beginTranscriptRead(sessionId) {
    transcriptRead += 1;
    return { session: sessionId, read: transcriptRead };
}

function transcriptReadIsCurrent(read) {
    return !!read && read.read === transcriptRead && read.session === currentSessionId;
}

function selectionIsCurrent(selection) {
    return !!selection && selection.epoch === selectionEpoch && selection.session === currentSessionId;
}

function invalidateTranscript() {
    selectionEpoch += 1;
    transcriptRead += 1;
}

async function selectConversation(sessionId) {
    // #3478 — park the previous thread's unsent text, restore this one's.
    if (window.GBAttendantDrafts) window.GBAttendantDrafts.swapThread(sessionId);
    currentSessionId = sessionId;
    conversationHistory = [];
    selectionEpoch += 1;
    const selection = { session: sessionId, epoch: selectionEpoch };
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
    if (phone) phone.textContent = conv.user_phone || "—";
    if (typeof renderSessionTags === "function") renderSessionTags(conv);

    await loadMessages(sessionId);
    if (!selectionIsCurrent(selection)) return;
    await loadInsights(sessionId, selection);
    if (!selectionIsCurrent(selection)) return;
    loadHistoricalConversation();
    if (!selectionIsCurrent(selection)) return;
    if (window.AttendantQueueToggle) window.AttendantQueueToggle(false);
    if (!selectionIsCurrent(selection)) return;

    const needsClaim =
        conv.status !== "resolved" &&
        conv.status !== "ended" &&
        (conv.status === "waiting" || conv.status === "queued" || !conv.assigned_to) &&
        conv.assigned_to !== currentAttendantId;
    if (needsClaim) {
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
        invalidateTranscript();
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
