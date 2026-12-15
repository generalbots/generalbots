(function () {
'use strict';
var VDI = window.VDI;
if (!VDI || !VDI.sessions) return;

var sessions = VDI.sessions;
var STATE_KEYS = VDI.sessionStateLabels || {};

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

function labelFor(state) {
    var key = STATE_KEYS[state];
    return key ? t(key, state) : state;
}

function sessionTitle(session) {
    return session.name || t("vdi-desktop", "Desktop");
}

function render() {
    var section = document.getElementById("vdi-sessions-section");
    var list = document.getElementById("vdi-session-list");
    var count = document.getElementById("vdi-sessions-count");
    if (!section || !list) return;
    var active = document.activeElement;
    var activeRow = active && list.contains(active) && active.closest("[data-session-id]");
    var activeId = activeRow && activeRow.dataset.sessionId;
    var activeAction = activeId && ["resume", "focus", "help", "end"].find(function (action) {
        return active.hasAttribute("data-session-" + action);
    });
    var query = typeof VDI.dashboardQuery === "function" ? VDI.dashboardQuery() : "";
    var runningOnly = typeof VDI.dashboardRunningOnly === "function" && VDI.dashboardRunningOnly();
    var rows = [];
    sessions.forEach(function (session) {
        var haystack = [session.name, session.host, session.protocol, session.state].join(" ").toLocaleLowerCase();
        var running = session.connected === true || session.state === "ready";
        if (query && haystack.indexOf(query) === -1) return;
        if (runningOnly && !running) return;
        rows.push(session);
    });
    section.hidden = sessions.size === 0;
    if (count) count.textContent = String(rows.length);
    if (!rows.length) {
        list.innerHTML = sessions.size
            ? '<div class="vdi-empty-state" role="status" aria-live="polite">' + esc(t("vdi-no-matches", "No matching desktops or sessions.")) + "</div>"
            : "";
        return;
    }
    list.innerHTML = rows.map(function (session) {
        var state = session.state || "connecting";
        var resumable = state !== "ready";
        return '<div class="vdi-session-row" role="listitem" data-session-id="' + esc(session.id) + '">' +
            '<span class="vdi-session-icon" aria-hidden="true">&#128421;</span>' +
            '<div class="vdi-session-body">' +
            '<span class="vdi-session-name">' + esc(sessionTitle(session)) + '</span>' +
            '<span class="vdi-session-meta">' + esc(String(session.protocol || "vnc").toUpperCase()) +
            ' · ' + esc(labelFor(state)) + '</span>' +
            '</div>' +
            '<span class="vdi-session-state" data-state="' + esc(state) + '">' + esc(labelFor(state)) + '</span>' +
            '<div class="vdi-session-actions">' +
            (resumable
                ? '<button type="button" class="btn btn-primary btn-xs" data-session-resume="' + esc(session.id) + '">' +
                  esc(t("vdi-resume", "Resume")) + '</button>'
                : '<button type="button" class="btn btn-secondary btn-xs" data-session-focus="' + esc(session.id) + '">' +
                  esc(t("vdi-show", "Show")) + '</button>') +
            '<button type="button" class="btn btn-ghost btn-xs" data-session-help="' + esc(session.id) + '">' +
            esc(t("vdi-help", "Help")) + '</button>' +
            '<button type="button" class="btn btn-danger btn-xs" data-session-end="' + esc(session.id) + '">' +
            esc(t("vdi-end-session", "End")) + '</button>' +
            '</div></div>';
    }).join("");
    if (activeId && activeAction) {
        var restored = Array.from(list.querySelectorAll("[data-session-id]")).find(function (row) {
            return row.dataset.sessionId === activeId;
        });
        var target = restored && (
            restored.querySelector("[data-session-" + activeAction + "]") ||
            restored.querySelector("[data-session-resume], [data-session-focus]")
        );
        if (target) target.focus({ preventScroll: true });
    }
}

document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || !target.closest) return;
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
    }
});

VDI.renderSessions = render;
render();
})();
