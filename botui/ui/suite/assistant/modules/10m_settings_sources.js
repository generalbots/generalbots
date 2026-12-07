"use strict";

/*
 * #3292 — "Sources" section for the assistant Settings rail: the MCP servers
 * and Agent Skills panels the suite renders in Settings › Integrations
 * (botui/ui/suite/settings/partials/04_integrations_billing.html:76,93).
 *
 * Endpoints are the suite's, unchanged and verbatim
 * (suite/settings/settings-mcp.js:5-14 and settings-skills.js:5):
 *   GET  /api/sources/mcp                       list servers
 *   POST /api/sources/mcp/{name}/enable|disable toggle one server
 *   GET  /api/sources/skills                    installed skills
 *   POST /api/sources/skills                    import one SKILL.md package
 *   POST /api/sources/skills/{id}/enable|disable
 *   DELETE /api/sources/skills/{id}             remove one skill
 *
 * The suite modules cannot be loaded here as shared scripts: they bind to
 * `#settings-mcp-list` / `#settings-skills-list` on DOMContentLoaded (so they
 * no-op inside a panel rendered later), they resolve the bot from
 * `window.__INITIAL_BOT_NAME__` and they hardcode English labels ("Active",
 * "Disable", …). Calling their `init()` after rendering would still leave the
 * hardcoded strings and the suite's `fetch` (not the assistant's `A.apiFetch`,
 * which carries A.origin and the token). This module is that thin adapter: it
 * reuses the routes and the response shapes, adds the catalogue keys and the
 * `gb-set-*` shell.
 */
(function () {
    var A = window.GBAssistant;
    if (!A || typeof A.registerSettingsSection !== "function") { return; }

    var MCP = "/api/sources/mcp";
    var SKILLS = "/api/sources/skills";

    function esc(value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;")
            .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    }

    function t(key, fallback, name) {
        var text = A.t(key, fallback);
        return name == null ? text : String(text).replace("%n", String(name));
    }

    function botParam() {
        return "bot_id=" + encodeURIComponent(A.botName || "default");
    }

    function api(path, options) {
        var opts = options || {};
        var init = { method: opts.method || "GET" };
        if (opts.body !== undefined) {
            init.body = JSON.stringify(opts.body);
            init.headers = { "Content-Type": "application/json" };
        }
        return A.apiFetch(path, init).then(function (response) {
            return response.text().then(function (text) {
                var data = null;
                try { data = text ? JSON.parse(text) : null; } catch (e) { data = null; }
                /* The MCP routes answer `{success,data,error}` (ApiResponse) and
                 * the skills routes answer `{ok,…}`; the suite only checks the
                 * HTTP status, which hides a `success:false` body. */
                if (!response.ok || (data && (data.ok === false || data.success === false))) {
                    var reason = data && (data.error || data.message);
                    throw new Error(reason || "HTTP " + response.status);
                }
                return data || {};
            });
        });
    }

    function badge(label, tone) {
        return '<span class="gb-badge' + (tone ? " gb-badge-" + tone : "") + '">' + esc(label) + "</span>";
    }

    function toolsText(count) {
        if (!count) { return ""; }
        return count === 1
            ? t("settings.sources-tool-single", "%n tool", count)
            : t("settings.sources-tool-count", "%n tools", count);
    }

    /* Same normalisation as suite/settings/settings-mcp.js:41-67. */
    function mcpServers(payload) {
        var items = [];
        if (payload && Array.isArray(payload.data)) { items = payload.data; }
        else if (payload && Array.isArray(payload.items)) { items = payload.items; }
        else if (Array.isArray(payload)) { items = payload; }
        return items.filter(function (server) { return server && typeof server === "object"; })
            .map(function (server) {
                var count = Number(server.tools_count);
                return {
                    name: String(server.name || ""),
                    description: String(server.description || ""),
                    type: String(server.server_type || "stdio"),
                    enabled: server.enabled === true,
                    tools: isFinite(count) && count > 0 ? count : 0
                };
            });
    }

    function mcpRow(server) {
        var meta = [server.type, toolsText(server.tools), server.description].filter(Boolean).join(" · ");
        return '<div class="gb-set-model-row" role="listitem" data-mcp="' + esc(server.name) + '">' +
            '<div class="gb-set-toggle-row"><div class="gb-set-model-info">' +
            '<span class="gb-set-model-row-name">' + esc(server.name) + "</span>" +
            badge(server.enabled ? t("settings.sources-active", "Active") : t("settings.sources-inactive", "Disabled"),
                server.enabled ? "ok" : "danger") +
            "</div>" +
            '<button type="button" class="gb-set-btn-sm" data-mcp-toggle="' + esc(server.name) +
            '" data-enabled="' + (server.enabled ? "true" : "false") + '">' +
            esc(server.enabled ? t("settings.sources-disable", "Disable") : t("settings.sources-enable", "Enable")) +
            "</button></div>" +
            '<p class="gb-set-model-meta">' + esc(meta) + "</p></div>";
    }

    function skillRow(skill) {
        var meta = ["v" + (skill.version || "?"), String(skill.hash || "").slice(0, 10), skill.description]
            .filter(Boolean).join(" · ");
        return '<div class="gb-set-model-row" role="listitem" data-skill="' + esc(skill.id) + '">' +
            '<div class="gb-set-toggle-row"><div class="gb-set-model-info">' +
            '<span class="gb-set-model-row-name">' + esc(skill.name) + "</span>" +
            badge(skill.enabled ? t("settings.sources-active", "Active") : t("settings.sources-inactive", "Disabled"),
                skill.enabled ? "ok" : "danger") +
            (skill.agent_authored ? badge(t("settings.sources-agent", "From the agent"), "") : "") +
            "</div>" +
            '<span class="gb-set-model-actions">' +
            '<button type="button" class="gb-set-btn-sm" data-skill-toggle="' + esc(skill.id) +
            '" data-enabled="' + (skill.enabled ? "true" : "false") + '">' +
            esc(skill.enabled ? t("settings.sources-disable", "Disable") : t("settings.sources-enable", "Enable")) +
            '</button><button type="button" class="gb-set-btn-sm gb-set-btn-danger" data-skill-remove="' +
            esc(skill.id) + '">' + esc(t("settings.sources-remove", "Remove")) + "</button></span></div>" +
            '<p class="gb-set-model-meta">' + esc(meta) + "</p></div>";
    }

    function retryBlock(message, hint, target) {
        return '<div class="gb-set-desc"><p>' + esc(message) + "</p>" +
            (hint ? "<p>" + esc(hint) + "</p>" : "") +
            '<button type="button" class="gb-set-btn-sm gb-set-btn-accent" data-sources-retry="' +
            esc(target) + '">' + esc(A.t("settings.retry", "Try again")) + "</button></div>";
    }

    function say(panel, id, text, tone) {
        var node = panel.querySelector("#" + id);
        if (!node) { return; }
        node.textContent = text || "";
        node.className = "gb-of-say" + (tone ? " " + tone : "");
    }

    function busy(list, on) {
        if (!list) { return; }
        list.setAttribute("aria-busy", on ? "true" : "false");
        list.querySelectorAll("button").forEach(function (button) { button.disabled = on; });
    }

    function loadMcp(panel, announce) {
        var list = panel.querySelector("#gbSetMcpList");
        if (!list) { return Promise.resolve(); }
        busy(list, true);
        return api(MCP + "?" + botParam()).then(function (payload) {
            if (!panel.isConnected) { return; }
            var servers = mcpServers(payload);
            list.innerHTML = servers.length
                ? servers.map(mcpRow).join("")
                : '<div class="gb-set-desc"><p>' + esc(t("settings.sources-mcp-empty", "No MCP servers registered")) +
                  "</p><p>" + esc(t("settings.sources-mcp-empty-hint",
                      "Add an MCP server in the Sources app to give the agent more tools.")) + "</p></div>";
            busy(list, false);
            var count = servers.length
                ? t("settings.sources-mcp-count", "%n configured", servers.length) : "";
            say(panel, "gbSetMcpStatus", [count, announce].filter(Boolean).join(" · "),
                announce ? "gb-set-ok" : "");
        }).catch(function (error) {
            if (!panel.isConnected) { return; }
            busy(list, false);
            list.innerHTML = retryBlock(t("settings.sources-unavailable", "Sources unavailable"),
                t("settings.sources-unavailable-hint", "The sources service did not respond."), "mcp");
            say(panel, "gbSetMcpStatus",
                t("settings.sources-load-failed", "Could not load: %n", error.message), "gb-set-warn");
        });
    }

    function loadSkills(panel, announce) {
        var list = panel.querySelector("#gbSetSkillsList");
        if (!list) { return Promise.resolve(); }
        busy(list, true);
        return api(SKILLS + "?" + botParam()).then(function (payload) {
            if (!panel.isConnected) { return; }
            var skills = (payload && Array.isArray(payload.skills) ? payload.skills : [])
                .filter(function (skill) { return skill && typeof skill === "object"; })
                .map(function (skill) {
                    return {
                        id: String(skill.id || ""),
                        name: String(skill.name || skill.id || ""),
                        description: String(skill.description || ""),
                        version: String(skill.version || ""),
                        hash: String(skill.hash || ""),
                        enabled: skill.enabled !== false,
                        agent_authored: skill.agent_authored === true
                    };
                });
            list.innerHTML = skills.length
                ? skills.map(skillRow).join("")
                : '<div class="gb-set-desc"><p>' + esc(t("settings.sources-skills-empty", "No skills installed")) +
                  "</p><p>" + esc(t("settings.sources-skills-empty-hint",
                      "Import the first SKILL.md document above.")) + "</p></div>";
            busy(list, false);
            var count = skills.length
                ? t("settings.sources-skills-count", "%n installed", skills.length) : "";
            say(panel, "gbSetSkillsStatus", [count, announce].filter(Boolean).join(" · "),
                announce ? "gb-set-ok" : "");
        }).catch(function (error) {
            if (!panel.isConnected) { return; }
            busy(list, false);
            list.innerHTML = retryBlock(t("settings.sources-unavailable", "Sources unavailable"),
                t("settings.sources-unavailable-hint", "The sources service did not respond."), "skills");
            say(panel, "gbSetSkillsStatus",
                t("settings.sources-load-failed", "Could not load: %n", error.message), "gb-set-warn");
        });
    }

    function toggleMcp(panel, button) {
        var name = button.getAttribute("data-mcp-toggle");
        var enabled = button.getAttribute("data-enabled") === "true";
        button.disabled = true;
        api(MCP + "/" + encodeURIComponent(name) + "/" + (enabled ? "disable" : "enable") + "?" + botParam(),
            { method: "POST", body: {} })
            .then(function () {
                return loadMcp(panel, t("settings.sources-toggled", "%n updated", name));
            })
            .catch(function (error) {
                button.disabled = false;
                say(panel, "gbSetMcpStatus",
                    t("settings.sources-toggle-failed", "Update failed: %n", error.message), "gb-set-warn");
            });
    }

    function toggleSkill(panel, button) {
        var id = button.getAttribute("data-skill-toggle");
        var enabled = button.getAttribute("data-enabled") === "true";
        button.disabled = true;
        api(SKILLS + "/" + encodeURIComponent(id) + (enabled ? "/disable" : "/enable") + "?" + botParam(),
            { method: "POST", body: {} })
            .then(function () {
                return loadSkills(panel, t("settings.sources-toggled", "%n updated", id));
            })
            .catch(function (error) {
                button.disabled = false;
                say(panel, "gbSetSkillsStatus",
                    t("settings.sources-toggle-failed", "Update failed: %n", error.message), "gb-set-warn");
            });
    }

    function removeSkill(panel, id) {
        var run = function () {
            api(SKILLS + "/" + encodeURIComponent(id) + "?" + botParam(), { method: "DELETE" })
                .then(function () {
                    return loadSkills(panel, t("settings.sources-removed", "%n removed", id));
                })
                .catch(function (error) {
                    say(panel, "gbSetSkillsStatus",
                        t("settings.sources-remove-failed", "Removal failed: %n", error.message), "gb-set-warn");
                });
        };
        if (typeof A._inlineConfirm === "function") {
            A._inlineConfirm(t("settings.sources-remove-confirm",
                "Delete skill %n? This cannot be undone.", id), run);
            return;
        }
        run();
    }

    function importSkill(panel) {
        var input = panel.querySelector("#gbSetSkillsInput");
        if (!input) { return; }
        var content = String(input.value || "").trim();
        if (!content) {
            say(panel, "gbSetSkillsStatus",
                t("settings.sources-paste-first", "Paste a SKILL.md document first"), "gb-set-warn");
            input.focus();
            return;
        }
        var button = panel.querySelector("#gbSetSkillsImport");
        if (button) { button.disabled = true; }
        say(panel, "gbSetSkillsStatus", t("settings.sources-importing", "Importing…"));
        api(SKILLS + "?" + botParam(), { method: "POST", body: { content: content } })
            .then(function (payload) {
                input.value = "";
                var name = String((payload && payload.skill && payload.skill.name) || "");
                return loadSkills(panel,
                    t("settings.sources-imported", "%n imported", name || "SKILL.md"));
            })
            .catch(function (error) {
                say(panel, "gbSetSkillsStatus",
                    t("settings.sources-import-failed", "Import failed: %n", error.message), "gb-set-warn");
            })
            .then(function () { if (button) { button.disabled = false; } });
    }

    function bind(panel) {
        var mcpList = panel.querySelector("#gbSetMcpList");
        var skillsList = panel.querySelector("#gbSetSkillsList");
        var importButton = panel.querySelector("#gbSetSkillsImport");

        if (mcpList) {
            mcpList.addEventListener("click", function (event) {
                var retry = event.target.closest("[data-sources-retry]");
                if (retry) { loadMcp(panel); return; }
                var toggle = event.target.closest("[data-mcp-toggle]");
                if (toggle) { toggleMcp(panel, toggle); }
            });
        }
        if (skillsList) {
            skillsList.addEventListener("click", function (event) {
                var retry = event.target.closest("[data-sources-retry]");
                if (retry) { loadSkills(panel); return; }
                var toggle = event.target.closest("[data-skill-toggle]");
                if (toggle) { toggleSkill(panel, toggle); return; }
                var remove = event.target.closest("[data-skill-remove]");
                if (remove) { removeSkill(panel, remove.getAttribute("data-skill-remove")); }
            });
        }
        if (importButton) {
            importButton.addEventListener("click", function () { importSkill(panel); });
        }
    }

    function renderSources(panel) {
        var mcpTitle = t("settings.sources-mcp-title", "MCP servers");
        var skillsTitle = t("settings.sources-skills-title", "Agent Skills");
        var placeholder = t("settings.sources-skills-placeholder", "Paste a SKILL.md document");
        var heading = typeof A.settingsHeading === "function"
            ? A.settingsHeading(t("settings.sources", "Sources"),
                t("settings.sources-heading", "Servers and skills"),
                t("settings.sources-desc",
                    "What this assistant can call in every conversation: MCP servers that add tools, and Agent Skills that add procedures."))
            : "";
        panel.innerHTML = heading +
            '<div class="gb-set-card"><h2 class="gb-set-title">' + esc(mcpTitle) + "</h2>" +
            '<p class="gb-set-desc">' + esc(t("settings.sources-mcp-hint",
                "Servers the agent can call over the Model Context Protocol; each one adds tools and UI resources.")) + "</p>" +
            '<div id="gbSetMcpList" role="list" aria-busy="true"><p class="gb-set-busy">' +
            esc(t("settings.sources-loading-mcp", "Loading MCP servers…")) + "</p></div>" +
            '<p class="gb-of-say" id="gbSetMcpStatus" role="status" aria-live="polite" aria-atomic="true"></p></div>' +
            '<div class="gb-set-card"><h2 class="gb-set-title">' + esc(skillsTitle) + "</h2>" +
            '<p class="gb-set-desc">' + esc(t("settings.sources-skills-hint",
                "Paste a SKILL.md package to teach this bot a reusable procedure.")) + "</p>" +
            '<textarea class="gb-set-textarea" id="gbSetSkillsInput" rows="6" spellcheck="false" autocomplete="off"' +
            ' placeholder="' + esc(placeholder) + '" aria-label="' + esc(placeholder) + '"></textarea>' +
            '<div class="gb-set-form-actions"><button type="button" class="gb-set-btn-sm gb-set-btn-accent"' +
            ' id="gbSetSkillsImport">' + esc(t("settings.sources-skills-import", "Import skill")) + "</button></div>" +
            '<div id="gbSetSkillsList" role="list" aria-busy="true"><p class="gb-set-busy">' +
            esc(t("settings.sources-loading-skills", "Loading skills…")) + "</p></div>" +
            '<p class="gb-of-say" id="gbSetSkillsStatus" role="status" aria-live="polite" aria-atomic="true"></p></div>';

        bind(panel);
        return Promise.all([loadMcp(panel), loadSkills(panel)]);
    }

    A.registerSettingsSection({
        id: "sources",
        icon: "server",
        key: "settings.sources",
        render: renderSources
    });
})();
