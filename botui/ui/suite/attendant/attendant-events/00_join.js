"use strict";

/* Join flow and the attendant header. */

function renderJoinPanel() {
    const panel = document.getElementById("attendantJoin");
    if (!panel) return;
    const stored = attendantStoredAgent();
    const shouldShow = !!attendantIdentity && attendantIdentity.authenticated && !attendantJoined;
    panel.hidden = !shouldShow;
    const state = document.getElementById("attendantJoinState");
    if (state && shouldShow && stored) {
        state.textContent = at("attendant-join-rejoin", "Your previous session ended. Join again to receive conversations.");
    }
}

function setJoinState(message, tone) {
    const state = document.getElementById("attendantJoinState");
    if (!state) return;
    state.textContent = message || "";
    state.setAttribute("data-tone", tone || "info");
}

async function joinAsAttendant() {
    if (!attendantIdentity || !attendantIdentity.authenticated) {
        setJoinState(at("attendant-sign-in-required", "Sign in to use the attendant console."), "error");
        return;
    }
    const button = document.getElementById("attendantJoinBtn");
    if (button) button.disabled = true;
    setJoinState(at("attendant-joining", "Joining…"));
    try {
        const stored = attendantStoredAgent();
        const joinOptions = {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                agent_id: attendantIdentity.userId,
                name: stored ? stored.name : null,
            }),
        };
        const agent = await attendantApiFallback(
            "/api/attendant/join",
            joinOptions,
            "/api/attendance/join",
            joinOptions,
        );
        if (!agent || !agent.agent_id) throw new Error(at("attendant-join-failed", "Could not join as an attendant."));
        attendantJoined = true;
        currentAttendantId = agent.agent_id;
        currentAttendantName = agent.name || at("attendant-you", "You");
        currentAttendantStatus = agent.status || "online";
        attendantRememberAgent(agent.agent_id, currentAttendantName);
        renderJoinPanel();
        updateAttendantHeader();
        showToast(at("attendant-toast-joined", "You are online as an attendant."), "success");
        if (typeof loadReferenceData === "function") await loadReferenceData();
        await loadAgents();
        await loadQueue();
        connectWebSocket();
        startPolling();
    } catch (error) {
        setJoinState(attendantApiError(error), "error");
    } finally {
        if (button) button.disabled = false;
    }
}

async function loadAgents() {
    try {
        const rows = await attendantApiFallback(
            "/api/attendant/agents",
            {},
            "/api/attendance/agents",
            {},
        );
        attendants = (Array.isArray(rows) ? rows : [])
            .map(attendantNormalizeAgent)
            .filter((agent) => !!agent.agent_id);
    } catch (error) {
        // #3427 — a failed roster fetch used to be swallowed, so a 401/403 or
        // an unavailable service looked like a workspace with no attendants.
        // Surface the real reason in the join panel (and as a toast when the
        // console is already joined) instead of a silent blank console.
        attendants = [];
        const message = attendantApiError(error);
        setJoinState(message, "error");
        showToast(message, "error");
        renderJoinPanel();
        return;
    }
    if (!attendantJoined) {
        const stored = attendantStoredAgent();
        if (stored) {
            const mine = attendants.find((agent) => agent.agent_id === stored.id);
            if (mine) {
                attendantJoined = true;
                currentAttendantId = mine.agent_id;
                currentAttendantName = mine.name || stored.name || at("attendant-you", "You");
                currentAttendantStatus = mine.status || "online";
            }
        }
    } else if (currentAttendantId) {
        const mine = attendants.find((agent) => agent.agent_id === currentAttendantId);
        if (mine) {
            currentAttendantName = mine.name || currentAttendantName;
            currentAttendantStatus = mine.status || currentAttendantStatus;
        }
    }
    renderJoinPanel();
    updateAttendantHeader();
    if (attendantJoined && !ws) connectWebSocket();
}

function updateAttendantHeader() {
    const name = document.getElementById("attendantName");
    const text = document.getElementById("statusText");
    const indicator = document.getElementById("statusIndicator");
    if (!attendantJoined) {
        if (name) name.textContent = at("attendant-not-joined", "Not joined");
        if (text) text.textContent = at("attendant-status-not-joined", "Join to receive conversations");
        if (indicator) indicator.className = "status-indicator offline";
        return;
    }
    if (name) name.textContent = currentAttendantName || at("attendant-you", "You");
    if (text) text.textContent = at(attendantStatusKey(currentAttendantStatus), currentAttendantStatus);
    if (indicator) indicator.className = "status-indicator " + (currentAttendantStatus || "offline");
}
