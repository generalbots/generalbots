(function () {
'use strict';
var VDI = window.VDI;
if (!VDI || !VDI.sessions) return;

/* #3971 — one Find desktop field: Current sessions + Saved connections in
   groups, a Running filter, and a personal label per row. Selecting a result
   only opens its detail; Resume/Connect/End stay explicit buttons there. */

var sessions = VDI.sessions;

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

function query() {
    return typeof VDI.dashboardQuery === "function" ? VDI.dashboardQuery() : "";
}

function runningOnly() {
    return typeof VDI.dashboardRunningOnly === "function" && VDI.dashboardRunningOnly();
}

function matches(values, needle) {
    if (!needle) return true;
    return values.join(" ").toLocaleLowerCase().indexOf(needle) !== -1;
}

function stateLabel(state) {
    var key = VDI.sessionStateLabels && VDI.sessionStateLabels[state];
    return key ? t(key, state) : state;
}

function sessionMatches(session) {
    var running = session.connected === true || session.state === "ready";
    if (runningOnly() && !running) return false;
    return matches([
        VDI.displayLabel("session", session.id),
        session.name,
        session.host,
        session.protocol,
        session.state,
        stateLabel(session.state)
    ], query());
}

function connectionMatches(connection) {
    if (runningOnly()) return false;
    return matches([
        VDI.displayLabel("connection", connection.id),
        connection.name,
        connection.host,
        connection.target_host,
        connection.protocol,
        connection.port
    ], query());
}

function selectedRow() {
    return typeof VDI.selectedRow === "function" ? VDI.selectedRow() : null;
}

function connectionRowHtml(connection) {
    var chosen = selectedRow();
    var personal = VDI.displayLabel("connection", connection.id);
    var label = personal || connection.name || t("vdi-desktop", "Desktop");
    var host = connection.host || connection.target_host || "";
    var port = connection.port || connection.target_port || 5900;
    var meta = [host + ":" + port, String(connection.protocol || "vnc").toUpperCase()].join(" · ");
    var usedAt = connection.last_used_at || connection.lastUsedAt || connection.lastUsed;
    var used = usedAt ? new Date(usedAt) : null;
    var lastUsed = used && Number.isFinite(used.getTime())
        ? '<span class="vdi-session-meta">' + esc(t("vdi-last-used", "Last used") + ": " +
            used.toLocaleString()) + '</span>'
        : "";
    return '<div class="vdi-session-row' +
        (chosen && chosen.kind === "connection" && chosen.id === connection.id ? " is-selected" : "") +
        '" role="listitem" data-connection-id="' + attr(connection.id) + '">' +
        '<span class="vdi-session-icon" aria-hidden="true">&#128187;</span>' +
        '<button type="button" class="vdi-session-select" data-select-connection="' + attr(connection.id) + '"' +
        ' aria-pressed="' + (chosen && chosen.kind === "connection" && chosen.id === connection.id
            ? "true" : "false") + '"' +
        ' aria-controls="vdi-find-detail"' +
        ' aria-label="' + attr(t("vdi-select-connection", "Select this saved connection") +
            ": " + label) + '">' +
        '<span class="vdi-session-body">' +
        '<span class="vdi-session-name">' + esc(label) + '</span>' +
        '<span class="vdi-session-meta">' + esc(meta) + '</span>' +
        lastUsed +
        '</span>' +
        '</button>' +
        '</div>';
}

function renderFind() {
    var panel = document.getElementById("vdi-find-results");
    if (!panel) return;
    var currentList = document.getElementById("vdi-find-current");
    var savedList = document.getElementById("vdi-find-saved");
    var currentGroup = document.getElementById("vdi-find-current-group");
    var savedGroup = document.getElementById("vdi-find-saved-group");
    var empty = document.getElementById("vdi-find-empty");
    var summary = document.getElementById("vdi-find-summary");
    var dashboard = document.getElementById("vdi-dashboard");
    var active = VDI.findActive();
    if (dashboard) dashboard.classList.toggle("hidden", active);
    panel.hidden = !active;
    if (!active) {
        if (currentList) currentList.innerHTML = "";
        if (savedList) savedList.innerHTML = "";
        if (currentGroup) currentGroup.hidden = true;
        if (savedGroup) savedGroup.hidden = true;
        if (empty) {
            empty.hidden = true;
            empty.textContent = "";
        }
        if (summary) summary.textContent = "";
        var confirm = document.getElementById("vdi-find-confirm");
        if (confirm) {
            confirm.classList.add("hidden");
            confirm.textContent = "";
        }
        if (typeof VDI.renderSessionDetail === "function") VDI.renderSessionDetail();
        return;
    }
    var current = [];
    sessions.forEach(function (session) {
        if (sessionMatches(session)) current.push(VDI.sessionRowHtml(session));
    });
    var saved = (typeof VDI.getConnections === "function" ? VDI.getConnections() : [])
        .filter(connectionMatches).map(connectionRowHtml);
    if (summary) {
        summary.textContent = t("vdi-find-summary", "{current} current, {saved} saved", {
            current: current.length, saved: saved.length
        });
    }
    if (currentGroup) currentGroup.hidden = !current.length;
    if (savedGroup) savedGroup.hidden = !saved.length;
    if (currentList) currentList.innerHTML = current.join("");
    if (savedList) savedList.innerHTML = saved.join("");
    if (empty) {
        empty.hidden = !!(current.length || saved.length);
        empty.textContent = current.length || saved.length ? "" :
            t("vdi-no-matches", "No matching desktops or sessions.");
    }
    if (typeof VDI.renderSessionDetail === "function") VDI.renderSessionDetail();
}

function clearFind() {
    var chosen = selectedRow();
    if (chosen && chosen.kind === "connection" &&
        typeof VDI.closeSessionDetail === "function") {
        VDI.closeSessionDetail();
    }
    var search = document.getElementById("vdi-session-search");
    var filter = document.getElementById("vdi-session-filter");
    if (search) search.value = "";
    if (filter) filter.value = "all";
    if (typeof VDI.renderConnections === "function") VDI.renderConnections();
    if (typeof VDI.renderSessions === "function") VDI.renderSessions();
    if (search && typeof search.focus === "function") search.focus();
}

document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest || !target.closest("#vdi-find-clear")) return;
    event.preventDefault();
    clearFind();
});

document.addEventListener("keydown", function (event) {
    var target = event.target;
    if (!target) return;
    if (event.key === "Escape" && typeof VDI.sessionDetailOpen === "function" &&
        VDI.sessionDetailOpen()) {
        event.preventDefault();
        VDI.closeSessionDetail();
        return;
    }
    if (target.id === "vdi-session-search" && event.key === "Enter") {
        event.preventDefault();
        var first = document.querySelector("[data-select-session], [data-select-connection]");
        if (!first) return;
        var isSession = first.hasAttribute("data-select-session");
        VDI.openRowDetail(isSession ? "session" : "connection",
            first.getAttribute(isSession ? "data-select-session" : "data-select-connection"));
        return;
    }
    if (target.id === "vdi-session-filter" && event.key === "Enter") {
        event.preventDefault();
        return;
    }
    if (target.id === "vdi-display-label" && event.key === "Enter") {
        event.preventDefault();
        var chosen = selectedRow();
        if (chosen) VDI.saveSessionLabel(chosen.kind, chosen.id);
        return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    if (!target.closest || !target.closest("[data-select-session], [data-select-connection]")) return;
    var container = target.closest("#vdi-session-list, #vdi-find-current, #vdi-find-saved");
    if (!container) return;
    var buttons = Array.from(container.querySelectorAll("[data-select-session], [data-select-connection]"));
    var index = buttons.indexOf(target);
    if (index < 0) return;
    var next = buttons[index + (event.key === "ArrowDown" ? 1 : -1)];
    if (!next) return;
    event.preventDefault();
    next.focus({ preventScroll: true });
});

VDI.renderFind = renderFind;
VDI.clearFind = clearFind;
if (typeof VDI.renderSessions === "function") VDI.renderSessions();
renderFind();
})();
