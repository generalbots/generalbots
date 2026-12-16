(function () {
'use strict';
var VDI = window.VDI;
if (!VDI || !VDI.sessions) return;

var sessions = VDI.sessions;
var STATE_KEYS = VDI.sessionStateLabels || {};
var LABELS_KEY = "vdi:display-labels";
var SELECTED_KEY = "vdi:selected-row";

var selected = restoreSelection();
var detailOpen = false;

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

function attr(value) {
    return String(value == null ? "" : value)
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;")
        .replace(/'/g, "&#39;");
}

function labelFor(state) {
    var key = STATE_KEYS[state];
    return key ? t(key, state) : state;
}

function store(kind) {
    try {
        return kind === "session" ? window.sessionStorage : window.localStorage;
    } catch (e) {
        return null;
    }
}

function readStored(kind, key) {
    var area = store(kind);
    if (!area) return "";
    try {
        return area.getItem(key) || "";
    } catch (e) {
        return "";
    }
}

function writeStored(kind, key, value) {
    var area = store(kind);
    if (!area) return;
    try {
        if (value) area.setItem(key, value);
        else area.removeItem(key);
    } catch (e) {
        return;
    }
}

function readLabels() {
    var raw = readStored("label", LABELS_KEY);
    if (!raw) return {};
    try {
        var parsed = JSON.parse(raw);
        return parsed && typeof parsed === "object" ? parsed : {};
    } catch (e) {
        return {};
    }
}

function displayLabel(kind, id) {
    var labels = readLabels();
    return labels[kind + ":" + id] || "";
}

function setDisplayLabel(kind, id, value) {
    var labels = readLabels();
    var key = kind + ":" + id;
    var label = (value || "").trim();
    if (label) labels[key] = label;
    else delete labels[key];
    writeStored("label", LABELS_KEY, JSON.stringify(labels));
    return label;
}

function machineName(session) {
    if (session.name) return session.name;
    if (session.host) return session.host + ":" + (session.port || 5900);
    return t("vdi-desktop", "Desktop");
}

function sessionTitle(session) {
    return displayLabel("session", session.id) || machineName(session);
}

function running(session) {
    return session.connected === true || session.state === "ready";
}

function query() {
    return typeof VDI.dashboardQuery === "function" ? VDI.dashboardQuery() : "";
}

function runningOnly() {
    return typeof VDI.dashboardRunningOnly === "function" && VDI.dashboardRunningOnly();
}

function findActive() {
    return !!(query() || runningOnly());
}

function matches(values, needle) {
    if (!needle) return true;
    return values.join(" ").toLocaleLowerCase().indexOf(needle) !== -1;
}

function sessionMatches(session) {
    if (runningOnly() && !running(session)) return false;
    return matches([
        displayLabel("session", session.id),
        session.name,
        session.host,
        session.protocol,
        session.state,
        labelFor(session.state || "")
    ], query());
}

function lastUsedAt(record) {
    var raw = record.last_used_at || record.lastUsedAt || record.lastUsed;
    if (!raw) return null;
    var date = new Date(raw);
    return Number.isFinite(date.getTime()) ? date : null;
}

function lastUsedText(record) {
    var date = lastUsedAt(record);
    return date
        ? t("vdi-last-used", "Last used") + ": " + date.toLocaleString()
        : "";
}

function restoreSelection() {
    var raw = readStored("session", SELECTED_KEY);
    if (!raw) return null;
    var pivot = raw.indexOf(":");
    if (pivot < 0) return null;
    return { kind: raw.slice(0, pivot), id: raw.slice(pivot + 1) };
}

function persistSelection() {
    writeStored("session", SELECTED_KEY,
        selected ? selected.kind + ":" + selected.id : "");
}

function row(kind, id) {
    return selected && selected.kind === kind && selected.id === id;
}

function detailTarget() {
    return document.getElementById(findActive() ? "vdi-find-detail" : "vdi-session-detail");
}

function selectButton(kind, id, expanded, name) {
    var label = t(kind === "session" ? "vdi-select-session" : "vdi-select-connection",
        kind === "session" ? "Select this session" : "Select this saved connection");
    return '<button type="button" class="vdi-session-select" data-select-' + kind + '="' + attr(id) + '"' +
        ' aria-pressed="' + (row(kind, id) ? "true" : "false") + '"' +
        ' aria-expanded="' + (row(kind, id) && expanded ? "true" : "false") + '"' +
        ' aria-controls="' + (findActive() ? "vdi-find-detail" : "vdi-session-detail") + '"' +
        ' aria-label="' + attr(label + ": " + (name || "")) + '">';
}

function sessionRowHtml(session) {
    var state = session.state || "connecting";
    var personal = displayLabel("session", session.id);
    var host = session.host ? session.host + ":" + (session.port || 5900) : "";
    var meta = [host, String(session.protocol || "vnc").toUpperCase(), labelFor(state)]
        .filter(function (part) { return !!part; }).join(" · ");
    return '<div class="vdi-session-row' + (row("session", session.id) ? " is-selected" : "") +
        '" role="listitem" data-session-id="' + attr(session.id) + '">' +
        '<span class="vdi-session-icon" aria-hidden="true">&#128421;</span>' +
        selectButton("session", session.id, detailOpen, sessionTitle(session)) +
        '<span class="vdi-session-body">' +
        '<span class="vdi-session-name">' + esc(sessionTitle(session)) + '</span>' +
        (personal ? '<span class="vdi-session-machine">' + esc(machineName(session)) + '</span>' : "") +
        '<span class="vdi-session-meta">' + esc(meta) + '</span>' +
        '</span>' +
        '</button>' +
        '<span class="vdi-session-state" data-state="' + esc(state) + '">' + esc(labelFor(state)) + '</span>' +
        '</div>';
}

function detailHtml(record, kind) {
    var title = kind === "session" ? sessionTitle(record) : (displayLabel(kind, record.id) ||
        record.name || t("vdi-desktop", "Desktop"));
    var machine = kind === "session"
        ? machineName(record)
        : (record.name || t("vdi-desktop", "Desktop"));
    var host = record.host || record.target_host || "";
    var port = record.port || record.target_port || 5900;
    var meta = [host ? host + ":" + port : "", String(record.protocol || "vnc").toUpperCase()]
        .filter(function (part) { return !!part; }).join(" · ");
    if (kind === "session") {
        meta = [meta, labelFor(record.state || "connecting")].filter(Boolean).join(" · ");
    }
    var used = lastUsedText(record);
    var label = displayLabel(kind, record.id);
    var actions = kind === "session"
        ? ((record.state !== "ready"
            ? '<button type="button" class="btn btn-primary btn-xs" data-session-resume="' + attr(record.id) + '">' +
              esc(t("vdi-resume", "Resume")) + '</button>'
            : '<button type="button" class="btn btn-secondary btn-xs" data-session-focus="' + attr(record.id) + '">' +
              esc(t("vdi-show", "Show")) + '</button>') +
          '<button type="button" class="btn btn-ghost btn-xs" data-session-help="' + attr(record.id) + '">' +
          esc(t("vdi-help", "Help")) + '</button>' +
          '<button type="button" class="btn btn-danger btn-xs" data-session-end="' + attr(record.id) + '">' +
          esc(t("vdi-end-session", "End")) + '</button>')
        : '<button type="button" class="btn btn-primary btn-xs" data-connect-connection="' + attr(record.id) + '">' +
          esc(t("vdi-connect", "Connect")) + '</button>';
    return '<div class="vdi-session-detail-head">' +
        '<h3 id="vdi-detail-title">' + esc(t("vdi-detail-title", "Selected desktop")) + '</h3>' +
        '<button type="button" class="btn btn-ghost btn-xs" data-detail-close="true" ' +
        'aria-label="' + attr(t("vdi-detail-close", "Close details")) + '">&#10005;</button>' +
        '</div>' +
        '<p class="vdi-detail-name">' + esc(title) + '</p>' +
        '<p class="vdi-detail-meta">' +
        '<span class="vdi-detail-field">' + esc(t("vdi-machine-name", "Machine name")) + '</span> ' +
        esc(machine) + '</p>' +
        (meta ? '<p class="vdi-detail-meta">' + esc(meta) + '</p>' : "") +
        (used ? '<p class="vdi-detail-meta">' + esc(used) + '</p>' : "") +
        '<div class="vdi-detail-label">' +
        '<label for="vdi-display-label">' + esc(t("vdi-display-label", "Your label")) + '</label>' +
        '<input id="vdi-display-label" class="input" type="text" maxlength="60" value="' + attr(label) + '">' +
        '<button type="button" class="btn btn-secondary btn-xs" data-label-save="' + kind + ':' + attr(record.id) + '">' +
        esc(t("vdi-save-label", "Save label")) + '</button>' +
        '</div>' +
        '<p class="vdi-detail-hint">' + esc(t("vdi-display-label-hint",
            "Shown only to you. The machine name and host stay unchanged.")) + '</p>' +
        '<div class="vdi-session-actions">' + actions + '</div>';
}

function renderDetail() {
    var rail = document.getElementById("vdi-session-detail");
    var find = document.getElementById("vdi-find-detail");
    [rail, find].forEach(function (container) {
        if (!container) return;
        container.innerHTML = "";
        container.classList.add("hidden");
    });
    if (!selected || !detailOpen) return;
    var target = detailTarget();
    if (!target) return;
    var record = selected.kind === "session" ? sessions.get(selected.id) : findConnection(selected.id);
    if (!record) return;
    target.innerHTML = detailHtml(record, selected.kind);
    target.classList.remove("hidden");
}

function findConnection(id) {
    var list = typeof VDI.getConnections === "function" ? VDI.getConnections() : [];
    return list.filter(function (connection) { return connection.id === id; })[0] || null;
}

function activeRowId() {
    var active = document.activeElement;
    if (!active || !active.closest) return null;
    var holder = active.closest("[data-session-id], [data-connection-id]");
    if (!holder) return null;
    return holder.hasAttribute("data-session-id")
        ? { kind: "session", id: holder.getAttribute("data-session-id") }
        : { kind: "connection", id: holder.getAttribute("data-connection-id") };
}

function focusRow(kind, id) {
    var target = Array.from(document.querySelectorAll("[data-select-" + kind + "]")).find(function (button) {
        return button.getAttribute("data-select-" + kind) === id;
    });
    if (target && typeof target.focus === "function") target.focus({ preventScroll: true });
}

function openDetail(kind, id) {
    if (!id) return;
    selected = { kind: kind, id: id };
    detailOpen = true;
    persistSelection();
    render();
    focusRow(kind, id);
}

function closeDetail() {
    if (!detailOpen || !selected) return;
    var target = selected;
    detailOpen = false;
    renderDetail();
    render();
    focusRow(target.kind, target.id);
}

function saveLabel(kind, id) {
    var input = document.getElementById("vdi-display-label");
    if (!input) return;
    setDisplayLabel(kind, id, input.value);
    VDI.toast(t("vdi-label-saved", "Label saved."), "success");
    render();
    if (typeof VDI.renderConnections === "function") VDI.renderConnections();
    var restored = document.getElementById("vdi-display-label");
    if (restored && typeof restored.focus === "function") restored.focus({ preventScroll: true });
}

function renderList(list, rows) {
    if (!list) return;
    var activeRow = activeRowId();
    list.innerHTML = rows.join("");
    if (activeRow && rows.length) focusRow(activeRow.kind, activeRow.id);
}

function render() {
    var section = document.getElementById("vdi-sessions-section");
    var list = document.getElementById("vdi-session-list");
    var count = document.getElementById("vdi-sessions-count");
    if (!section || !list) return;
    var active = findActive();
    var rows = [];
    sessions.forEach(function (session) {
        if (sessionMatches(session)) rows.push(sessionRowHtml(session));
    });
    section.hidden = sessions.size === 0 || active;
    if (count) count.textContent = String(rows.length);
    renderList(list, rows);
    if (!rows.length) {
        list.innerHTML = sessions.size && !active
            ? '<div class="vdi-empty-state" role="status" aria-live="polite">' +
              esc(t("vdi-no-matches", "No matching desktops or sessions.")) + "</div>"
            : "";
    }
    if (typeof VDI.renderFind === "function") VDI.renderFind();
    renderDetail();
}

document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
    var pickSession = target.closest("[data-select-session]");
    if (pickSession) {
        event.preventDefault();
        openDetail("session", pickSession.getAttribute("data-select-session"));
        return;
    }
    var pickConnection = target.closest("[data-select-connection]");
    if (pickConnection) {
        event.preventDefault();
        openDetail("connection", pickConnection.getAttribute("data-select-connection"));
        return;
    }
    var rowTarget = target.closest("[data-session-id], [data-connection-id]");
    if (rowTarget) {
        event.preventDefault();
        var isSession = rowTarget.hasAttribute("data-session-id");
        openDetail(isSession ? "session" : "connection",
            rowTarget.getAttribute(isSession ? "data-session-id" : "data-connection-id"));
        return;
    }
    if (target.closest("[data-detail-close]")) {
        event.preventDefault();
        closeDetail();
        return;
    }
    var save = target.closest("[data-label-save]");
    if (save) {
        event.preventDefault();
        var parts = save.getAttribute("data-label-save").split(":");
        saveLabel(parts[0], parts.slice(1).join(":"));
        return;
    }
    var resume = target.closest("[data-session-resume]");
    if (resume) {
        event.preventDefault();
        VDI.resumeSession(resume.getAttribute("data-session-resume"));
        return;
    }
    var focus = target.closest("[data-session-focus]");
    if (focus) {
        event.preventDefault();
        VDI.switchView("canvas");
        return;
    }
    var help = target.closest("[data-session-help]");
    if (help) {
        event.preventDefault();
        var session = sessions.get(help.getAttribute("data-session-help"));
        if (session) VDI.askAboutSession(session);
        return;
    }
    var end = target.closest("[data-session-end]");
    if (end) {
        event.preventDefault();
        var candidate = sessions.get(end.getAttribute("data-session-end"));
        if (candidate) VDI.confirmEnd(candidate, end);
        return;
    }
    var connect = target.closest("[data-connect-connection]");
    if (connect && typeof VDI.connectSaved === "function") {
        event.preventDefault();
        VDI.connectSaved(connect.getAttribute("data-connect-connection"));
    }
});

VDI.renderSessions = render;
VDI.findActive = findActive;
VDI.displayLabel = displayLabel;
VDI.setDisplayLabel = setDisplayLabel;
VDI.sessionRowHtml = sessionRowHtml;
VDI.renderSessionDetail = renderDetail;
VDI.openRowDetail = openDetail;
VDI.sessionDetailOpen = function () { return detailOpen; };
VDI.saveSessionLabel = saveLabel;
VDI.closeSessionDetail = closeDetail;
VDI.selectedRow = function () { return selected; };
render();
})();
