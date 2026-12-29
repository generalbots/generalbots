"use strict";

/*
 * Command palette entry for the Vibe MCP panel (#4338).
 *
 * The MCP panel is mounted inside the Vibe shell; this hook keeps its
 * `vibe.mcp` command discoverable through Ctrl+K even when the focused window
 * is not Vibe or the toolbar control is outside the palette's local collector.
 */
(function (window) {
    if (!window || window.__vibeMcpPaletteInstalled) return;

    function label() {
        return typeof window.gbT === "function"
            ? window.gbT("vibe-mcp-servers", "MCP Servers")
            : "MCP Servers";
    }

    function panelExists() {
        return !!(window.document && typeof window.document.getElementById === "function" &&
            window.document.getElementById("vibeMcpPanel"));
    }

    function canOfferVibe() {
        var catalog = window.GBPaletteCatalog;
        if (catalog && typeof catalog.canOffer === "function") return !!catalog.canOffer("vibe");
        return true;
    }

    function shouldOffer(options) {
        var opts = options || {};
        if (opts.appFilter && opts.appFilter !== "vibe") return false;
        if (!canOfferVibe() || !panelExists()) return false;
        return true;
    }

    function appTitle(options) {
        var apps = (options && options.apps) || [];
        for (var i = 0; i < apps.length; i += 1) {
            if (apps[i] && apps[i].id === "vibe") return apps[i].title || "Vibe";
        }
        return "Vibe";
    }

    function buildRow(options) {
        var catalog = window.GBPaletteCatalog;
        return {
            id: "vibe.mcp",
            name: "vibe.mcp",
            label: label(),
            shortcut: "",
            disabled: false,
            appId: "vibe",
            appTitle: appTitle(options),
            element: null,
            instance: null,
            policyRevision: catalog && typeof catalog.policyRevision === "function"
                ? catalog.policyRevision() : ""
        };
    }

    function openMcp() {
        if (window.GBCommandPalette && typeof window.GBCommandPalette.close === "function") {
            try { window.GBCommandPalette.close(); } catch (ignore) { /* palette closed already */ }
        }
        if (window.VibeShell && window.VibeShell.palettes &&
            typeof window.VibeShell.palettes.open === "function") {
            window.VibeShell.palettes.open("vibe-palette-mcp");
            return true;
        }
        if (window.vibeMcp && typeof window.vibeMcp.refreshServers === "function") {
            window.vibeMcp.refreshServers();
            return true;
        }
        return false;
    }

    function install() {
        var editor = window.GBPaletteEditor;
        if (!editor || typeof editor.collect !== "function" || editor.__vibeMcpWrapped) return false;
        var originalCollect = editor.collect;
        var originalRun = editor.run;
        editor.collect = function (options) {
            var rows = originalCollect.apply(this, arguments) || [];
            try {
                if (shouldOffer(options)) {
                    var exists = rows.some(function (row) {
                        return row && (row.id === "vibe.mcp" || row.name === "vibe.mcp");
                    });
                    if (!exists) rows.push(buildRow(options));
                }
            } catch (ignore) { /* palette still works without the extra row */ }
            return rows;
        };
        editor.run = function (row) {
            if (row && (row.id === "vibe.mcp" || row.name === "vibe.mcp")) {
                if (row.disabled) return false;
                return openMcp();
            }
            return typeof originalRun === "function" ? originalRun.apply(this, arguments) : false;
        };
        editor.__vibeMcpWrapped = true;
        window.__vibeMcpPaletteInstalled = true;
        return true;
    }

    // A Chat tab can be discussing a different bot from the selected Vibe project.
    function status(chatBotId) {
        var current = window.vibeMcpAvailability;
        var project = window.document.getElementById("vibeShellProjectSelect");
        if (!project || !project.value || !current || current.projectId !== project.value ||
            !current.botId || !window.vibeMcp) return "";
        var mcp = window.vibeMcp;
        if (arguments.length && chatBotId !== current.botId) {
            return mcp.t("vibe-mcp-tools-unavailable", "Tools unavailable");
        }
        var active = current.servers.filter(function (server) {
            return server.enabled && server.health === "connected" && !server.stale && server.tools_active;
        });
        if (active.length && active.every(function (server) { return Number.isInteger(server.tools_count); })) {
            var count = active.reduce(function (sum, server) { return sum + server.tools_count; }, 0);
            if (count || current.servers.every(function (server) {
                return !server.enabled || active.indexOf(server) !== -1;
            })) return mcp.t("vibe-mcp-tools-count", "{count} tools", { count: count });
        }
        if (current.servers.some(function (server) { return server.enabled && server.health === "unchecked"; })) {
            return mcp.t("vibe-mcp-status-unchecked", "Not checked");
        }
        return mcp.t("vibe-mcp-tools-unavailable", "Tools unavailable");
    }

    function updateProjectStatus() {
        var button = window.document.querySelector(".vibe-shell-tb-mcp");
        if (!button) return;
        var summary = status();
        button.title = summary ? label() + " · " + summary : label();
        button.setAttribute("aria-label", button.title);
    }

    window.vibeMcpPalette = { install: install, open: openMcp, status: status };
    if (window.document && typeof window.document.addEventListener === "function") {
        window.document.addEventListener("gb:vibe-mcp-status", updateProjectStatus);
    }
    if (!install()) {
        if (window.document && typeof window.document.addEventListener === "function") {
            window.document.addEventListener("DOMContentLoaded", install);
        }
        if (typeof window.addEventListener === "function") {
            window.addEventListener("load", install);
            window.addEventListener("gb:apps-catalog-loaded", install);
        }
    }
})(window);
