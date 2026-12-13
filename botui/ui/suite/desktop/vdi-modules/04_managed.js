(function () {
'use strict';
var VDI = window.VDI;
var toast = VDI.toast;

var STATE = {
    items: [],
    profiles: [],
    quota: 0,
    incusAvailable: null,
    pollTimer: null,
    autoTried: false
};

function t(key, fallback, params) {
    return typeof window.gbT === "function"
        ? window.gbT(key, fallback, params || {})
        : fallback;
}

function esc(value) {
    var div = document.createElement("div");
    div.textContent = value == null ? "" : String(value);
    return div.innerHTML;
}

function preference(key, fallback) {
    try {
        var value = window.localStorage.getItem(key);
        return value == null ? fallback : value;
    } catch (e) {
        return fallback;
    }
}

function setPreference(key, value) {
    try { window.localStorage.setItem(key, value); } catch (e) { /* storage disabled */ }
}

// Static maps keep the catalogue keys literal: the i18n gate rejects keys
// assembled from a prefix and a variable.
var STAGE_KEYS = {
    queued: "vdi-stage-queued",
    launching: "vdi-stage-launching",
    starting: "vdi-stage-starting",
    network: "vdi-stage-network",
    vnc: "vdi-stage-vnc",
    ready: "vdi-stage-ready",
    resetting: "vdi-stage-resetting",
    stopped: "vdi-stage-stopped",
    failed: "vdi-stage-failed",
    deleting: "vdi-stage-deleting"
};

var PROFILE_KEYS = {
    standard: "vdi-profile-standard",
    power: "vdi-profile-power",
    custom: "vdi-profile-custom"
};

function stageLabel(item) {
    var stage = item.stage || item.status || "queued";
    var key = STAGE_KEYS[stage];
    return key ? t(key, stage) : stage;
}

function profileLabel(item) {
    var key = PROFILE_KEYS[item.profile];
    var label = key ? t(key, item.profile) : item.profile;
    return label + " · " + item.cpu + " vCPU · " + Math.round(item.memory_mb / 1024) + " GB · " + item.disk_gb + " GB";
}

function showAlert(message, kind) {
    var alert = document.getElementById("managed-alert");
    if (!alert) return;
    alert.textContent = message || "";
    alert.className = "vdi-alert" + (message ? "" : " hidden") + (kind === "error" ? " vdi-alert--error" : "");
}

async function loadProfiles() {
    try {
        var response = await fetch("/api/desktop/managed/profiles", { credentials: "same-origin" });
        if (!response.ok) throw new Error(t("vdi-managed-error", "Could not load desktop profiles ({status}).", { status: response.status }));
        var body = await response.json();
        var data = body && body.data ? body.data : {};
        STATE.profiles = data.profiles || [];
        STATE.quota = data.quota || 0;
        STATE.incusAvailable = data.incus_available;
        if (data.incus_available === false) {
            showAlert(data.reason || t("vdi-incus-unavailable", "Incus is not available on this host."), "error");
        }
    } catch (error) {
        STATE.incusAvailable = false;
        showAlert(t("vdi-managed-error", "Could not load desktop profiles ({status}).", { status: error.message }), "error");
    }
}

async function loadManaged() {
    var grid = document.getElementById("managed-grid");
    if (grid) grid.setAttribute("aria-busy", "true");
    try {
        var response = await fetch("/api/desktop/managed", { credentials: "same-origin" });
        if (response.status === 401 || response.status === 403) {
            renderManagedError(t("vdi-managed-denied", "You do not have access to these desktops."));
            return;
        }
        if (!response.ok) throw new Error("HTTP " + response.status);
        var body = await response.json();
        var data = body && body.data ? body.data : {};
        STATE.items = data.items || [];
        STATE.quota = data.quota || STATE.quota;
        STATE.incusAvailable = data.incus_available;
        renderManaged();
        maybeAutoConnect();
    } catch (error) {
        renderManagedError(t("vdi-managed-error", "Could not load desktop profiles ({status}).", { status: error.message }));
    } finally {
        if (grid) grid.setAttribute("aria-busy", "false");
    }
}

function renderManagedError(message) {
    var grid = document.getElementById("managed-grid");
    if (!grid) return;
    grid.innerHTML = '<div class="vdi-empty-state" role="alert">' +
        '<div class="empty-icon">&#9888;</div><h3>' + esc(message) + '</h3>' +
        '<button type="button" class="btn btn-primary btn-xs" id="managed-retry">' +
        esc(t("vdi-connections-retry", "Retry")) + '</button></div>';
    var retry = document.getElementById("managed-retry");
    if (retry) retry.addEventListener("click", function () { loadManaged(); });
}

function renderManaged() {
    var grid = document.getElementById("managed-grid");
    if (!grid) return;
    var quota = document.getElementById("managed-quota");
    if (quota) {
        quota.textContent = t("vdi-quota", "{used} of {total} used", {
            used: STATE.items.length,
            total: STATE.quota || "—"
        });
    }
    if (!STATE.items.length) {
        grid.innerHTML = '<div class="vdi-empty-state">' +
            '<div class="empty-icon">&#128421;</div>' +
            '<h3>' + esc(t("vdi-desktops-empty", "No desktops yet")) + '</h3>' +
            '<p>' + esc(t("vdi-desktops-empty-desc", "Create a desktop with a profile — no host, port or password needed.")) + '</p>' +
            '<button type="button" class="btn btn-primary btn-xs" id="managed-empty-create">' +
            esc(t("vdi-new-desktop", "New desktop")) + '</button></div>';
        var create = document.getElementById("managed-empty-create");
        if (create) create.addEventListener("click", openManagedWizard);
        return;
    }
    grid.innerHTML = STATE.items.map(function (item) {
        var ready = item.status === "ready";
        var busy = item.status === "queued" || item.status === "provisioning" || item.status === "starting" || item.status === "deleting";
        var lastUsed = item.last_used_at
            ? new Date(item.last_used_at).toLocaleString()
            : t("vdi-never", "Never");
        return '<div class="vdi-connection-card vdi-managed-card" data-id="' + esc(item.id) + '">' +
            '<div class="card-header">' +
            '<span class="card-icon">&#128187;</span>' +
            '<div class="card-info">' +
            '<div class="card-name">' + esc(item.name) + '</div>' +
            '<div class="card-host">' + esc(profileLabel(item)) + '</div>' +
            '</div>' +
            '<span class="status-badge status-' + esc(ready ? "connected" : "connecting") + '">' + esc(stageLabel(item)) + '</span>' +
            '</div>' +
            '<div class="card-host">' + esc(t("vdi-last-used", "Last used")) + ': ' + esc(lastUsed) + '</div>' +
            (item.error ? '<p class="vdi-card-error" role="alert">' + esc(item.error) + '</p>' : '') +
            '<div class="card-footer">' +
            '<span class="card-protocol">' + esc(item.profile) + '</span>' +
            '<div class="card-actions">' +
            (ready ? '<button class="btn btn-primary btn-xs" data-managed-connect="' + esc(item.id) + '">' + esc(t("vdi-connect", "Connect")) + '</button>' : '') +
            (ready ? '<button class="btn btn-ghost btn-xs" data-managed-stop="' + esc(item.id) + '">' + esc(t("vdi-stop", "Stop")) + '</button>' : '') +
            (!ready && item.status === "stopped" ? '<button class="btn btn-primary btn-xs" data-managed-start="' + esc(item.id) + '">' + esc(t("vdi-start", "Start")) + '</button>' : '') +
            (item.status === "failed" ? '<button class="btn btn-secondary btn-xs" data-managed-retry="' + esc(item.id) + '">' + esc(t("vdi-retry", "Retry")) + '</button>' : '') +
            (busy ? '<span class="vdi-card-busy">' + esc(t("vdi-provisioning", "Working…")) + '</span>' : '') +
            '<button class="btn btn-danger btn-xs" data-managed-delete="' + esc(item.id) + '">' + esc(t("vdi-delete-desktop", "Delete")) + '</button>' +
            '</div></div></div>';
    }).join("");
}

async function refreshOne(id) {
    try {
        var response = await fetch("/api/desktop/managed/" + encodeURIComponent(id), { credentials: "same-origin" });
        if (!response.ok) return null;
        var body = await response.json();
        return body && body.data ? body.data : null;
    } catch (error) {
        return null;
    }
}

function mergeItem(item) {
    if (!item) return;
    var index = STATE.items.findIndex(function (row) { return row.id === item.id; });
    if (index >= 0) STATE.items[index] = item;
    else STATE.items.unshift(item);
    renderManaged();
}

async function pollUntilSettled(id, attempt) {
    if (attempt > 45) return;
    var item = await refreshOne(id);
    if (item) mergeItem(item);
    if (!item || (item.status !== "queued" && item.status !== "provisioning" && item.status !== "starting")) {
        if (item && item.status === "ready") {
            toast(t("vdi-desktop-ready", "Desktop ready"), "success");
            maybeAutoConnect(true);
        } else if (item && item.status === "failed") {
            toast(t("vdi-provision-failed", "Desktop provisioning failed: {error}", { error: item.error || item.stage }), "error");
        }
        return;
    }
    STATE.pollTimer = window.setTimeout(function () { pollUntilSettled(id, attempt + 1); }, 2000);
}

async function lifecycle(id, action) {
    try {
        var response = await fetch("/api/desktop/managed/" + encodeURIComponent(id) + "/" + action, {
            method: "POST",
            credentials: "same-origin"
        });
        var body = await response.json().catch(function () { return {}; });
        if (!response.ok || body.success === false) {
            throw new Error((body && body.error) || ("HTTP " + response.status));
        }
        if (action === "delete") {
            STATE.items = STATE.items.filter(function (row) { return row.id !== id; });
            renderManaged();
            toast(t("vdi-desktop-deleted", "Desktop deleted"), "success");
            return;
        }
        mergeItem(body.data);
        if (action === "reset") pollUntilSettled(id, 0);
        toast(t("vdi-desktop-updated", "Desktop updated"), "success");
    } catch (error) {
        toast(t("vdi-lifecycle-failed", "{action} failed: {error}", { action: action, error: error.message }), "error");
    }
}

async function connect(id) {
    try {
        var response = await fetch("/api/desktop/managed/" + encodeURIComponent(id) + "/connect", {
            method: "POST",
            credentials: "same-origin"
        });
        var body = await response.json().catch(function () { return {}; });
        if (!response.ok || body.success === false) {
            throw new Error((body && body.error) || ("HTTP " + response.status));
        }
        var data = body.data || {};
        var item = STATE.items.find(function (row) { return row.id === id; });
        setPreference("vdi:last-desktop", id);
        VDI.startSessionWithId(item ? item.name : "Desktop", 5900, data.id, "vnc");
    } catch (error) {
        toast(t("vdi-connect-failed", "Could not connect: {error}", { error: error.message }), "error");
    }
}

function maybeAutoConnect(afterReady) {
    if (STATE.autoTried && !afterReady) return;
    var enabled = preference("vdi:auto-connect", "on") !== "off";
    if (!enabled) return;
    var ready = STATE.items.filter(function (row) { return row.status === "ready"; });
    if (!ready.length) return;
    var preferred = preference("vdi:last-desktop", "");
    var target = ready.find(function (row) { return row.id === preferred; }) || ready[0];
    if (!target) return;
    STATE.autoTried = true;
    connect(target.id);
}

function confirmAction(message, onYes) {
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
        window.GBModal.confirm(message, onYes, function () {});
        return;
    }
    window.gbLogError ? window.gbLogError(new Error("GBModal unavailable"), "vdi:confirm") : null;
}

function openManagedWizard() {
    if (window.VDI.ManagedWizard) window.VDI.ManagedWizard.open();
}

function bindManaged() {
    var newBtn = document.getElementById("btn-new-desktop");
    if (newBtn) newBtn.addEventListener("click", openManagedWizard);
    var auto = document.getElementById("managed-auto-connect");
    if (auto) {
        auto.checked = preference("vdi:auto-connect", "on") !== "off";
        auto.addEventListener("change", function () {
            setPreference("vdi:auto-connect", auto.checked ? "on" : "off");
        });
    }

    document.addEventListener("click", function (event) {
        var target = event.target;
        if (!target || !target.closest) return;
        var connectId = target.closest("[data-managed-connect]");
        if (connectId) { event.preventDefault(); connect(connectId.getAttribute("data-managed-connect")); return; }
        var stopId = target.closest("[data-managed-stop]");
        if (stopId) { event.preventDefault(); lifecycle(stopId.getAttribute("data-managed-stop"), "stop"); return; }
        var startId = target.closest("[data-managed-start]");
        if (startId) { event.preventDefault(); lifecycle(startId.getAttribute("data-managed-start"), "start"); return; }
        var retryId = target.closest("[data-managed-retry]");
        if (retryId) { event.preventDefault(); lifecycle(retryId.getAttribute("data-managed-retry"), "reset"); return; }
        var deleteId = target.closest("[data-managed-delete]");
        if (deleteId) {
            event.preventDefault();
            confirmAction(t("vdi-delete-confirm", "Delete this desktop and its disk?"), function () {
                lifecycle(deleteId.getAttribute("data-managed-delete"), "delete");
            });
        }
    });

    loadProfiles().then(loadManaged);
}

window.VDI.Managed = {
    state: STATE,
    load: loadManaged,
    profiles: loadProfiles,
    openWizard: openManagedWizard,
    create: function () {
        if (window.VDI.ManagedWizard) return window.VDI.ManagedWizard.submit();
        return undefined;
    },
    lifecycle: lifecycle,
    connect: connect,
    // Shared with 05_managed_wizard.js so both modules use one state.
    t: t,
    esc: esc,
    toast: toast,
    merge: mergeItem,
    poll: pollUntilSettled,
    stageKeys: STAGE_KEYS
};

if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bindManaged);
} else {
    bindManaged();
}
})();
