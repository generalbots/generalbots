"use strict";

function autoStatusClass(status) {
    return "st-" + String(status || "queued").toLowerCase().replace(/[^a-z]/g, "");
}

function autoFmtElapsed(startedAt, finishedAt) {
    if (!startedAt) return "";
    const end = finishedAt ? new Date(finishedAt) : new Date();
    const start = new Date(startedAt);
    if (isNaN(start.getTime()) || isNaN(end.getTime())) return "";
    const secs = Math.max(0, Math.round((end - start) / 1000));
    if (secs < 60) return secs + "s";
    const m = Math.floor(secs / 60);
    const s = secs % 60;
    if (m < 60) return m + "m " + s + "s";
    return Math.floor(m / 60) + "h " + (m % 60) + "m";
}

function autoFmtWhen(value) {
    if (!value) return "";
    const d = new Date(value);
    if (isNaN(d.getTime())) return "";
    try {
        if (typeof window.gbFormatDateTime === "function") return window.gbFormatDateTime(d);
        return d.toLocaleString();
    } catch (error) {
        return d.toISOString();
    }
}

async function loadSchedulesAndRender() {
    try {
        const data = await autoApi("/api/automations/schedules");
        AutoState.schedules = data.items || data.schedules || [];
        await loadRuns();
    } catch (err) {
        autoSetState(autoT("ann-load-schedules-failed", "Failed to load schedules: {error}", { error: err.message }), true);
        renderBoard();
    }
    await loadConversationJobs();
    renderConversationJobs();
}

async function loadRuns() {
    try {
        const data = await autoApi("/api/automations/runs");
        const runs = data.runs || data.items || [];
        AutoState.runs = {};
        for (const run of runs) {
            const key = run.schedule_id || "_unassigned";
            if (!AutoState.runs[key]) AutoState.runs[key] = [];
            AutoState.runs[key].push(run);
        }
        autoSetState("");
        renderBoard();
    } catch (err) {
        autoSetState(autoT("ann-load-runs-failed", "Failed to load runs: {error}", { error: err.message }), true);
        renderBoard();
    }
}

async function loadConversationJobs() {
    try {
        const data = await autoApi("/api/conversation-autotasks");
        AutoState.conversationJobs = data.autotasks || data.items || [];
        AutoState.conversationJobsError = null;
    } catch (err) {
        AutoState.conversationJobs = [];
        AutoState.conversationJobsError = err && err.message
            ? err.message
            : autoT("ann-chat-jobs-load-failed", "Failed to load conversation jobs.");
    }
}

function autoConversationJobHtml(job) {
    const status = job.status || "pending";
    const isActive = status === "running" || status === "scheduled" || status === "pending";
    let html = '<div class="auto-run-card ' + autoStatusClass(status) + '" data-job-id="' + autoEsc(job.id) + '">';
    html += '<div class="auto-run-top">';
    html += '<span class="auto-run-status">' + autoEsc(status) + "</span>";
    html += '<span class="auto-run-trigger">' + autoEsc(job.kind || "") + " · " + autoEsc(job.title || "") + "</span>";
    html += "</div>";
    if (job.schedule) html += '<div class="auto-run-summary">' + autoEsc(job.schedule) + (job.schedule_human ? " — " + autoEsc(job.schedule_human) : "") + "</div>";
    if (job.last_error) html += '<div class="auto-run-error">' + autoEsc(job.last_error) + "</div>";
    html += '<div class="auto-run-actions">';
    if (isActive) {
        html += '<button type="button" class="auto-link-btn danger" data-auto-cancel-job="' + autoEsc(job.id) + '">Cancel</button>';
    }
    html += '<button type="button" class="auto-link-btn" data-auto-open-conversation="' + autoEsc(job.conversation_id) + '">Open conversation</button>';
    html += '<button type="button" class="auto-link-btn danger" data-auto-delete-job="' + autoEsc(job.id) + '">Delete</button>';
    html += "</div></div>";
    return html;
}

function renderConversationJobs() {
    const container = document.getElementById("auto-conversation-jobs");
    if (!container) return;
    if (AutoState.conversationJobsError) {
        container.innerHTML =
            '<div class="auto-empty auto-empty-error" role="status" aria-live="polite">' +
            autoEsc(autoT("ann-chat-jobs-load-failed", "Failed to load conversation jobs.")) +
            ": " + autoEsc(AutoState.conversationJobsError) +
            ' <button type="button" class="auto-link-btn" data-auto-retry-jobs="1">' +
            autoEsc(autoT("action-retry", "Retry")) + "</button></div>";
        return;
    }
    const jobs = AutoState.conversationJobs || [];
    if (!jobs.length) {
        container.innerHTML = '<div class="auto-empty">' + autoT("ann-no-chat-jobs", "No conversation jobs.") + "</div>";
        return;
    }
    container.innerHTML = jobs.map(autoConversationJobHtml).join("");
}

function renderBoard() {
    const board = document.getElementById("auto-board");
    if (!board) return;
    document.getElementById("auto-count").textContent =
        autoT("ann-count", "{count} schedules", { count: AutoState.schedules.length });
    if (!AutoState.schedules.length) {
        board.innerHTML = '<div class="auto-empty">' + autoT("ann-empty-schedules", "No schedules yet. Create one with the New Schedule button.") + "</div>";
        if (window.GBAutoRuns && typeof window.GBAutoRuns.refresh === "function") window.GBAutoRuns.refresh();
        return;
    }
    board.innerHTML = AutoState.schedules.map(autoLaneHtml).join("");
    if (window.GBAutoRuns && typeof window.GBAutoRuns.refresh === "function") window.GBAutoRuns.refresh();
}

function autoRunCardHtml(run) {
    const status = run.status || "queued";
    const isRunning = status === "running";
    const elapsed = autoFmtElapsed(run.started_at, run.finished_at);
    let html = '<div class="auto-run-card ' + autoStatusClass(status) + '" data-run-id="' + autoEsc(run.id) + '">';
    html += '<div class="auto-run-top">';
    html += '<span class="auto-run-status">' + autoEsc(status) + "</span>";
    html += '<span class="auto-run-trigger">' + autoEsc(run.trigger_kind || "") + " · " + autoEsc(autoFmtWhen(run.created_at)) + "</span>";
    if (elapsed) html += '<span class="auto-run-time" data-elapsed-start="' + autoEsc(run.started_at || "") + '">' + autoEsc(elapsed) + "</span>";
    html += "</div>";
    if (run.result_summary) html += '<div class="auto-run-summary">' + autoEsc(run.result_summary) + "</div>";
    if (run.error) html += '<div class="auto-run-error">' + autoEsc(run.error) + "</div>";
    html += '<div class="auto-run-actions">';
    if (isRunning || status === "queued") {
        html += '<button type="button" class="auto-link-btn danger" data-auto-cancel="' + autoEsc(run.id) + '">' + autoT("action-cancel", "Cancel") + "</button>";
    } else {
        html += '<button type="button" class="auto-link-btn" data-auto-expand="' + autoEsc(run.id) + '">' + autoT("ann-steps", "Steps") + "</button>";
    }
    html += '<button type="button" class="auto-link-btn" data-auto-inspect="' + autoEsc(run.id) + '">' + autoT("automations-inspect-run", "Inspect") + "</button>";
    html += "</div>";
    html += '<div class="auto-steps hidden" data-steps-for="' + autoEsc(run.id) + '"></div>';
    html += "</div>";
    return html;
}

function autoLaneHtml(schedule) {
    const delivery = schedule.delivery || {};
    const channels = [];
    const channelKeys = new Set();
    function addChannel(key, label) {
        const normalized = String(key || "").trim().toLowerCase();
        if (!normalized || channelKeys.has(normalized)) return;
        channelKeys.add(normalized);
        channels.push(label || String(key).trim());
    }
    if (delivery.email !== false && delivery.email) addChannel("email", autoT("ann-channel-email", "email"));
    if (delivery.sms) addChannel("sms", autoT("ann-channel-sms", "SMS"));
    if (Array.isArray(delivery.channels)) {
        delivery.channels.forEach(function (channel) {
            const value = String(channel || "").trim();
            const normalized = value.toLowerCase();
            const label = normalized === "email" ? autoT("ann-channel-email", "email")
                : normalized === "sms" ? autoT("ann-channel-sms", "SMS") : value;
            addChannel(value, label);
        });
    }
    const runs = (AutoState.runs[schedule.id] || []).slice(0, 8);
    let html = '<section class="auto-lane" aria-label="' + autoT("ann-schedule-label", "Schedule {title}", { title: autoEsc(schedule.title) }) + '">';
    html += '<div class="auto-lane-head">';
    html += '<div class="auto-lane-title-row">';
    html += '<h4 class="auto-lane-name">' + autoEsc(schedule.title) + "</h4>";
    html += '<span class="auto-enabled-badge' + (schedule.enabled ? "" : " off") + '">' + (schedule.enabled ? autoT("ann-active", "Active") : autoT("ann-paused", "Paused")) + "</span>";
    html += "</div>";
    html += '<div class="auto-lane-meta">';
    html += "<span>" + autoEsc(autoDescribeCron(schedule.cron_expr) || schedule.cron_expr) + "</span>";
    html += "<span>" + autoEsc(schedule.timezone || "UTC") + "</span>";
    if (schedule.next_run_at) html += "<span>" + autoT("ann-next", "next: {time}", { time: autoEsc(autoFmtWhen(schedule.next_run_at)) }) + "</span>";
    if (channels.length) html += "<span>" + autoT("ann-via", "via {channels}", { channels: autoEsc(channels.join(", ")) }) + "</span>";
    html += "</div>";
    html += '<details class="auto-lane-advanced"><summary>' + autoT("ann-advanced", "Advanced") + '</summary><span class="auto-lane-cron">' + autoEsc(schedule.cron_expr) + "</span></details>";
    html += '<div class="auto-lane-actions">';
    html += '<button type="button" class="auto-btn small" data-auto-run-now="' + autoEsc(schedule.id) + '">' + autoT("ann-run-now", "Run now") + "</button>";
    html += '<button type="button" class="auto-btn small ghost" data-auto-toggle-enable="' + autoEsc(schedule.id) + '">' + (schedule.enabled ? autoT("ann-pause", "Pause") : autoT("ann-resume", "Resume")) + "</button>";
    html += '<button type="button" class="auto-btn small ghost" data-auto-edit="' + autoEsc(schedule.id) + '">' + autoT("action-edit", "Edit") + "</button>";
    html += "</div></div>";
    html += '<div class="auto-lane-body">';
    html += runs.length
        ? runs.map(autoRunCardHtml).join("")
        : '<div class="auto-lane-empty">' + autoT("ann-no-recent-runs", "No recent runs.") + "</div>";
    html += "</div></section>";
    return html;
}

function renderStepsFor(runId, steps) {
    const container = document.querySelector('[data-steps-for="' + runId + '"]');
    if (!container) return null;
    container.innerHTML = steps.map(function (step) {
        const cls = step.status === "ok" ? "done" : (step.status === "error" ? "failed" : "running");
        const tokens = step.tokens_out != null ? '<span class="auto-step-tokens">' + autoEsc(step.tokens_in + "/" + step.tokens_out) + "</span>" : "";
        return '<div class="auto-step ' + cls + '"><span class="auto-step-mark"></span>' +
            '<span class="auto-step-name">' + autoEsc(step.name || step.kind || "step") + "</span>" + tokens + "</div>";
    }).join("");
    container.classList.remove("hidden");
    return container;
}

function autoToken() {
    try {
        if (window.GBSession && typeof window.GBSession.token === "function") {
            return window.GBSession.token() || "";
        }
    } catch (e) {   }
    try {
        if (window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
            return window.GBSecurity.getToken() || "";
        }
    } catch (e) {   }
    return "";
}

function closeAllEventSources() {
    for (const id of Object.keys(AutoState.eventSources)) {
        AutoState.eventSources[id].close();
        delete AutoState.eventSources[id];
    }
}

function openRunEvents(runId) {
    if (AutoState.expandedRun === runId) {
        closeAllEventSources();
        AutoState.expandedRun = null;
        const container = document.querySelector('[data-steps-for="' + runId + '"]');
        if (container) container.classList.add("hidden");
        return;
    }
    closeAllEventSources();
    AutoState.expandedRun = runId;
    renderStepsFor(runId, [{ name: autoT("ann-waiting-events", "Waiting for events…"), status: "running" }]);
    const token = autoToken();
    const url = "/api/automations/runs/" + encodeURIComponent(runId) + "/events" + (token ? "?token=" + encodeURIComponent(token) : "");
    const source = new EventSource(url);
    AutoState.eventSources[runId] = source;
    source.onmessage = function (event) {
        let payload;
        try { payload = JSON.parse(event.data); } catch (e) { return; }
        if (payload.run && payload.run.status) updateRunCardStatus(payload.run);
        const span = payload.span || (payload.type === "span" ? payload : null);
        if (!span) return;
        const container = document.querySelector('[data-steps-for="' + runId + '"]');
        if (!container) return;
        if (container.dataset.loaded !== "1") {
            container.dataset.loaded = "1";
            container.innerHTML = "";
        }
        const existing = container.querySelectorAll(".auto-step").length;
        const temp = document.createElement("div");
        temp.innerHTML = '<div class="auto-step"><span class="auto-step-mark"></span><span class="auto-step-name"></span></div>';
        const row = temp.firstElementChild;
        row.className = "auto-step " + (span.status === "ok" ? "done" : (span.status === "error" ? "failed" : "running"));
        row.querySelector(".auto-step-name").textContent = span.name || span.kind || ("step " + (existing + 1));
        if (span.tokens_out != null) {
            const t = document.createElement("span");
            t.className = "auto-step-tokens";
            t.textContent = span.tokens_in + "/" + span.tokens_out;
            row.appendChild(t);
        }
        container.appendChild(row);
    };
    source.onerror = function () {
        source.close();
        delete AutoState.eventSources[runId];
    };
}

function updateRunCardStatus(run) {
    const card = document.querySelector('.auto-run-card[data-run-id="' + run.id + '"]');
    if (!card) return;
    card.className = "auto-run-card " + autoStatusClass(run.status);
    const badge = card.querySelector(".auto-run-status");
    if (badge) badge.textContent = run.status;
    if (run.error) {
        let errEl = card.querySelector(".auto-run-error");
        if (!errEl) {
            errEl = document.createElement("div");
            errEl.className = "auto-run-error";
            card.appendChild(errEl);
        }
        errEl.textContent = run.error;
    }
}

async function cancelRun(runId) {
    try {
        await autoApi("/api/automations/runs/" + encodeURIComponent(runId) + "/cancel", { method: "POST", body: "{}" });
        await loadRuns();
    } catch (err) {
        autoSetState(autoT("ann-cancel-failed", "Cancel failed: {error}", { error: err.message }), true);
    }
}

async function cancelConversationJob(jobId) {
    try {
        await autoApi("/api/conversation-autotasks/" + encodeURIComponent(jobId) + "/cancel", { method: "POST", body: "{}" });
        await loadConversationJobs();
        renderConversationJobs();
    } catch (err) {
        autoSetState(autoT("ann-cancel-failed", "Cancel failed: {error}", { error: err.message }), true);
    }
}

async function deleteConversationJob(jobId) {
    if (!await (window.GBModal || { confirm: confirm }).confirm(autoT("ann-delete-job-confirm", "Delete this conversation job?"))) return;
    try {
        await autoApi("/api/conversation-autotasks/" + encodeURIComponent(jobId), { method: "DELETE" });
        await loadConversationJobs();
        renderConversationJobs();
    } catch (err) {
        autoSetState(autoT("ann-delete-failed", "Delete failed: {error}", { error: err.message }), true);
    }
}

function openConversationJob(conversationId) {
    if (!conversationId) return;
    if (window.GBSidebarConvos && typeof window.GBSidebarConvos.openConversation === "function") {
        window.GBSidebarConvos.openConversation(conversationId);
        return;
    }
    if (window.GBSidebar && typeof window.GBSidebar.openConversation === "function") {
        window.GBSidebar.openConversation(conversationId);
        return;
    }
    if (typeof window.openDeepLink === "function") {
        window.openDeepLink("chat", { session: conversationId });
    }
}

async function runScheduleNow(scheduleId) {
    try {
        await autoApi("/api/automations/schedules/" + encodeURIComponent(scheduleId) + "/run", { method: "POST", body: "{}" });
        await loadRuns();
    } catch (err) {
        autoSetState(autoT("ann-manual-run-failed", "Manual run failed: {error}", { error: err.message }), true);
    }
}

async function toggleScheduleEnabled(scheduleId) {
    const schedule = AutoState.schedules.find(s => s.id === scheduleId);
    if (!schedule) return;
    if (AutoState.toggleInFlight[scheduleId]) return;
    AutoState.toggleInFlight[scheduleId] = true;
    const toggleButton = document.querySelector('[data-auto-toggle-enable="' + scheduleId + '"]');
    if (toggleButton) toggleButton.disabled = true;
    try {
        await autoApi("/api/automations/schedules/" + encodeURIComponent(scheduleId), {
            method: "PUT",
            body: JSON.stringify({ enabled: !schedule.enabled })
        });
        await loadSchedulesAndRender();
    } catch (err) {
        autoSetState(autoT("ann-update-failed", "Update failed: {error}", { error: err.message }), true);
    } finally {
        delete AutoState.toggleInFlight[scheduleId];
        if (toggleButton && toggleButton.isConnected !== false) toggleButton.disabled = false;
    }
}

function tickElapsedTimers() {
    document.querySelectorAll("[data-elapsed-start]").forEach(function (el) {
        const start = el.getAttribute("data-elapsed-start");
        if (!start) return;
        const card = el.closest(".auto-run-card");
        if (card && /st-(running|queued)/.test(card.className)) {
            el.textContent = autoFmtElapsed(start, null);
        }
    });
}

function autoAppActive() {
    const root = document.getElementById("automations-app");
    return !!(root && root.isConnected && !document.hidden);
}

function startPolling() {
    stopPolling();
    const poll = function () { if (autoAppActive()) loadSchedulesAndRender(); };
    if (window.GBAppLifecycle) {
        AutoState.pollTimer = window.GBAppLifecycle.interval("automations", poll, 15000);
        window.GBAppLifecycle.interval("automations", tickElapsedTimers, 1000);
    } else {
        AutoState.pollTimer = setInterval(poll, 15000);
        setInterval(tickElapsedTimers, 1000);
    }
    const dot = document.getElementById("auto-poll-dot");
    if (dot) dot.classList.remove("paused");
}

function stopPolling() {
    if (window.GBAppLifecycle) window.GBAppLifecycle.end("automations");
    if (AutoState.pollTimer) clearInterval(AutoState.pollTimer);
    AutoState.pollTimer = null;
}

document.addEventListener("click", function (event) {
    const target = event.target.closest("[data-auto-close],[data-auto-edit],[data-auto-expand],[data-auto-cancel],[data-auto-run-now],[data-auto-toggle-enable],[data-auto-cancel-job],[data-auto-open-conversation],[data-auto-delete-job],[data-auto-retry-jobs]");
    if (!target) return;
    if (target.hasAttribute("data-auto-close")) { closeScheduleModal(); return; }
    if (target.hasAttribute("data-auto-edit")) { openScheduleModal(target.getAttribute("data-auto-edit")); return; }
    if (target.hasAttribute("data-auto-expand")) { openRunEvents(target.getAttribute("data-auto-expand")); return; }
    if (target.hasAttribute("data-auto-cancel")) { cancelRun(target.getAttribute("data-auto-cancel")); return; }
    if (target.hasAttribute("data-auto-run-now")) { runScheduleNow(target.getAttribute("data-auto-run-now")); return; }
    if (target.hasAttribute("data-auto-toggle-enable")) { toggleScheduleEnabled(target.getAttribute("data-auto-toggle-enable")); return; }
    if (target.hasAttribute("data-auto-cancel-job")) { cancelConversationJob(target.getAttribute("data-auto-cancel-job")); return; }
    if (target.hasAttribute("data-auto-open-conversation")) { openConversationJob(target.getAttribute("data-auto-open-conversation")); return; }
    if (target.hasAttribute("data-auto-delete-job")) { deleteConversationJob(target.getAttribute("data-auto-delete-job")); return; }
    if (target.hasAttribute("data-auto-retry-jobs")) { loadConversationJobs().then(renderConversationJobs); return; }
});

(function initAutomationsApp() {
    const root = document.getElementById("automations-app");
    if (!root) return;
    if (window.GBAppLifecycle) window.GBAppLifecycle.begin("automations");
    document.getElementById("auto-new").addEventListener("click", function () { openScheduleModal(null); });
    document.getElementById("auto-refresh").addEventListener("click", loadSchedulesAndRender);
    document.getElementById("auto-form").addEventListener("submit", saveSchedule);
    document.getElementById("auto-delete").addEventListener("click", deleteSelectedSchedule);
    const cronInput = document.getElementById("auto-f-cron");
    cronInput.addEventListener("input", updateCronPreview);
    cronInput.addEventListener("change", updateCronPreview);
    startPolling();
    loadSchedulesAndRender();
})();
