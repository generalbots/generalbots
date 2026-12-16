(function () {
'use strict';
if (window.GBAppLifecycle) GBAppLifecycle.begin("vdi");
var VDI = window.VDI = window.VDI || {};

    var CONNECTIONS = [];
    var searchInput = document.getElementById("vdi-session-search");
    var sessionFilter = document.getElementById("vdi-session-filter");
    var savedSection = document.getElementById("vdi-saved-section");

    function queryText() {
        return searchInput ? searchInput.value.trim().toLocaleLowerCase() : "";
    }

    function filterRunning() {
        return !!(sessionFilter && sessionFilter.value === "running");
    }

    function findActive() {
        return typeof VDI.findActive === "function" && VDI.findActive();
    }

    function esc(s) {
        var d = document.createElement("div");
        d.textContent = s || "";
        return d.innerHTML;
    }

    function t(key, fallback, params) {
        return typeof window.gbT === "function"
            ? window.gbT(key, fallback, params || {})
            : fallback;
    }

    function toast(msg, type) {
        var container = document.getElementById("toast-container");
        if (!container) return;
        var el = document.createElement("div");
        el.className = "toast toast-" + (type || "info");
        el.textContent = msg;
        container.appendChild(el);
        setTimeout(function () {
            el.classList.add("toast-fade");
            setTimeout(function () { el.remove(); }, 300);
        }, 3000);
    }

    function showModal(title, bodyHtml) {
        var overlay = document.getElementById("modal-overlay");
        var titleEl = document.getElementById("modal-title");
        var bodyEl = document.getElementById("modal-body");
        if (titleEl) titleEl.textContent = title;
        if (bodyEl) bodyEl.innerHTML = bodyHtml;
        if (overlay) overlay.classList.remove("hidden");
    }

    function hideModal() {
        var overlay = document.getElementById("modal-overlay");
        if (overlay) overlay.classList.add("hidden");
    }

    function updateConnectionCount() {
        var badge = document.getElementById("connections-count");
        if (badge) badge.textContent = CONNECTIONS.length;
    }

    function switchView(view) {
        var sections = document.querySelectorAll(".vdi-dashboard");
        var canvas = document.getElementById("vdi-canvas");
        var tools = document.querySelector(".vdi-dashboard-tools");
        var findPanel = document.getElementById("vdi-find-results");
        for (var i = 0; i < sections.length; i += 1) {
            sections[i].classList.toggle("hidden", view === "canvas");
        }
        if (canvas) canvas.classList.toggle("hidden", view !== "canvas");
        if (tools) tools.classList.toggle("hidden", view === "canvas");
        if (findPanel) findPanel.classList.toggle("hidden", view === "canvas");
    }

    function renderConnectionsError(detail) {
        var grid = document.getElementById("connections-grid");
        if (!grid) return;
        var message = detail === 401 || detail === 403
            ? t("vdi-connections-denied", "You do not have access to these connections.")
            : t("vdi-connections-error", "Could not load connections ({status}).", { status: detail || 0 });
        grid.innerHTML =
            '<div class="vdi-empty-state" role="alert">' +
            '<div class="empty-icon">&#9888;</div>' +
            "<h3>" + esc(message) + "</h3>" +
            '<button type="button" class="btn btn-primary btn-xs" id="vdi-connections-retry">' +
            esc(t("vdi-connections-retry", "Retry")) + "</button>" +
            "</div>";
        var retry = document.getElementById("vdi-connections-retry");
        if (retry) retry.addEventListener("click", function () { loadConnections(); });
    }

    async function loadConnections() {
        var grid = document.getElementById("connections-grid");
        if (grid) grid.setAttribute("aria-busy", "true");
        try {
            var resp = await fetch("/api/desktop/connections");
            if (!resp.ok) {
                renderConnectionsError(resp.status);
                return;
            }
            var body = await resp.json();
            CONNECTIONS = (body && body.data) || [];
            renderConnections();
        } catch (e) {
            console.error("Failed to load connections:", e);
            renderConnectionsError(0);
        } finally {
            if (grid) grid.setAttribute("aria-busy", "false");
        }
    }

    function renderConnections() {
        var grid = document.getElementById("connections-grid");
        if (!grid) return;
        if (typeof VDI.renderFind === "function") VDI.renderFind();
        updateConnectionCount();
        if (savedSection) savedSection.hidden = filterRunning() || findActive();
        var query = queryText();
        var matches = CONNECTIONS.filter(function (connection) {
            if (!query) return true;
            var personal = typeof VDI.displayLabel === "function"
                ? VDI.displayLabel("connection", connection.id) : "";
            var haystack = [personal, connection.name, connection.host, connection.target_host,
                connection.protocol, connection.port].join(" ").toLocaleLowerCase();
            return haystack.indexOf(query) !== -1;
        });
        if (!matches.length && CONNECTIONS.length) {
            grid.innerHTML = '<div class="vdi-empty-state" role="status" aria-live="polite">' + esc(t("vdi-no-matches", "No matching desktops or sessions.")) + "</div>";
            return;
        }
        if (!CONNECTIONS.length) {
            grid.innerHTML =
                '<div class="vdi-empty-state">' +
                '<div class="empty-icon">&#128421;</div>' +
                '<h3>No connections yet</h3>' +
                '<p>Create a new connection to get started</p>' +
                "</div>";
            return;
        }
        grid.innerHTML = matches.map(function (c) {
            var host = c.host || c.target_host || "";
            var port = c.port || c.target_port || 5900;
            var personal = typeof VDI.displayLabel === "function"
                ? VDI.displayLabel("connection", c.id) : "";
            var name = personal || c.name || t("vdi-desktop", "Desktop");
            var machine = personal && c.name ? c.name : "";
            var lastUsed = c.last_used_at ? new Date(c.last_used_at) : null;
            return (
                '<div class="vdi-connection-card" data-id="' + esc(c.id) + '">' +
                '<div class="card-header">' +
                '<span class="card-icon">&#128187;</span>' +
                '<div class="card-info">' +
                '<div class="card-name">' + esc(name) + "</div>" +
                (machine ? '<div class="card-host">' + esc(machine) + "</div>" : "") +
                '<div class="card-host">' + esc(host) + ":" + esc(port) + "</div>" +
                (lastUsed && Number.isFinite(lastUsed.getTime())
                    ? '<div class="card-host">' + esc(t("vdi-last-used", "Last used")) + ": " + esc(lastUsed.toLocaleString()) + "</div>"
                    : "") +
                "</div>" +
                "</div>" +
                '<div class="card-footer">' +
                '<span class="card-protocol">' + esc(c.protocol || "vnc").toUpperCase() + "</span>" +
                '<div class="card-actions">' +
                '<button class="btn btn-primary btn-xs" onclick="VDI.connectSaved(\'' + esc(c.id) + "')\">Connect</button>" +
                '<button class="btn btn-ghost btn-xs btn-danger" onclick="VDI.deleteSaved(\'' + esc(c.id) + "')\">&#10005;</button>" +
                "</div>" +
                "</div>" +
                "</div>"
            );
        }).join("");
    }

    if (searchInput) searchInput.addEventListener("input", function () {
        renderConnections();
        if (typeof VDI.renderSessions === "function") VDI.renderSessions();
    });
    if (sessionFilter) sessionFilter.addEventListener("change", function () {
        renderConnections();
        if (typeof VDI.renderSessions === "function") VDI.renderSessions();
    });

    function canvasColor(name) {
        var style = getComputedStyle(document.documentElement);
        return style.getPropertyValue(name).trim()
            || style.getPropertyValue("--palette-000000").trim();
    }

    function drawStatusScreen(canvas, host, port, statusText) {
        var ctx = canvas.getContext("2d");
        var w = canvas.width = canvas.parentElement.clientWidth || 800;
        var h = canvas.height = canvas.parentElement.clientHeight || 600;
        ctx.fillStyle = canvasColor("--palette-1a1a2e");
        ctx.fillRect(0, 0, w, h);
        ctx.fillStyle = canvasColor("--palette-7aa2ff");
        ctx.font = "bold 20px monospace";
        ctx.textAlign = "center";
        ctx.fillText("Desktop VDI", w / 2, h / 2 - 60);
        ctx.fillStyle = canvasColor("--id-muted");
        ctx.font = "14px monospace";
        ctx.fillText("Target: " + host + ":" + port, w / 2, h / 2 - 20);
        ctx.fillStyle = canvasColor("--palette-a6e3a1");
        ctx.font = "16px monospace";
        ctx.fillText(statusText || "Connecting...", w / 2, h / 2 + 20);
        ctx.fillStyle = canvasColor("--id-muted");
        ctx.font = "12px monospace";
        ctx.fillText("VNC rendering requires noVNC library", w / 2, h / 2 + 60);
        ctx.fillText("Place noVNC files in /suite/desktop/vendor/novnc/", w / 2, h / 2 + 80);
    }

    VDI.toast = toast;
    VDI.showModal = showModal;
    VDI.hideModal = hideModal;
    VDI.switchView = switchView;
    VDI.drawStatusScreen = drawStatusScreen;
    VDI.loadConnections = loadConnections;
    VDI.renderConnections = renderConnections;
    VDI.dashboardQuery = queryText;
    VDI.dashboardRunningOnly = filterRunning;
    VDI.getConnections = function () { return CONNECTIONS; };
    VDI.removeConnection = function (id) {
        CONNECTIONS = CONNECTIONS.filter(function (c) { return c.id !== id; });
        renderConnections();
    };
})();
