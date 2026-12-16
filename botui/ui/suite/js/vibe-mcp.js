window.vibeMcp = window.vibeMcp || {
    _state: {
        projectId: "",
        botId: "",
        seq: 0,
        servers: [],
        error: "",
        unavailable: ""
    },
    _eventsBound: false,

    init: function () {
        this._bindProjectEvents();
        this.refreshServers();
    },

    t: function (key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback) : fallback;
        if (!params) return text;
        return Object.keys(params).reduce(function (out, name) {
            return out.split("{" + name + "}").join(String(params[name]))
                .split("{ " + name + " }").join(String(params[name]));
        }, text);
    },

    _bindProjectEvents: function () {
        if (this._eventsBound) return;
        this._eventsBound = true;
        var self = this;
        if (document && typeof document.addEventListener === "function") {
            ["gb:vibe-project", "gb:vibe-project-created", "gb:vibe-mcp-refresh", "gb:mcp-config-changed"].forEach(function (name) {
                document.addEventListener(name, function () { self.refreshServers(); });
            });
        }
        if (typeof window.addEventListener === "function") {
            window.addEventListener("storage", function (event) {
                var key = event && event.key;
                if (key === "gb-vibe-project-id" || key === "gb-vibe-project-bot-id") {
                    self.refreshServers();
                }
            });
        }
    },

    /* #4150 — Vibe never resolves or forwards a bearer token. The HttpOnly
     * session cookie authenticates the request; the shared GBSession
     * transport owns same-origin enforcement and CSRF. A missing transport is
     * not a reason to fall back to Web Storage. */
    request: function (path, options) {
        const session = window.GBSession;
        if (session && typeof session.fetchCookie === "function") {
            return session.fetchCookie(path, options || {});
        }
        const init = Object.assign({ credentials: "same-origin", redirect: "error" }, options || {});
        const headers = Object.assign({}, init.headers || {});
        Object.keys(headers).forEach(function (name) {
            if (/^(?:authorization|x-session-id)$/i.test(name)) delete headers[name];
        });
        const csrf = window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function"
            ? window.GBSecurity.getCsrfToken()
            : null;
        if (csrf && !headers["X-CSRF-Token"]) headers["X-CSRF-Token"] = csrf;
        init.headers = headers;
        const native = document.__gbNativeSessionFetch;
        if (typeof native === "function") return native.call(window, path, init);
        return fetch(path, init);
    },

    _isShellPanel: function () {
        return !!(document && typeof document.getElementById === "function" && document.getElementById("vibeMcpPanel"));
    },

    _projectId: function () {
        var id = "";
        if (window.VibeShell && typeof window.VibeShell.projectId === "function") {
            try { id = window.VibeShell.projectId() || ""; } catch (ignore) { id = ""; }
        }
        if (!id && window.currentProjectId) id = window.currentProjectId;
        if (!id) {
            try {
                id = sessionStorage.getItem("gb-vibe-project-id") ||
                    localStorage.getItem("gb-vibe-project-id") || "";
            } catch (ignore) { id = ""; }
        }
        return id ? String(id) : "";
    },

    _extractBotId: function (project) {
        if (!project || typeof project !== "object") return "";
        if (typeof project.bot_id === "string" && project.bot_id.trim()) return project.bot_id.trim();
        if (project.payload && typeof project.payload === "object") {
            if (typeof project.payload.bot_id === "string" && project.payload.bot_id.trim()) {
                return project.payload.bot_id.trim();
            }
            if (typeof project.payload.botId === "string" && project.payload.botId.trim()) {
                return project.payload.botId.trim();
            }
        }
        return "";
    },

    _knownProject: function (projectId) {
        try {
            if (typeof knownProjects !== "undefined" && Array.isArray(knownProjects)) {
                return knownProjects.find(function (project) {
                    var id = project && (project.project_id || project.id);
                    return id != null && String(id) === String(projectId);
                }) || null;
            }
        } catch (ignore) { /* not loaded yet */ }
        return null;
    },

    resolveBotId: function (projectId) {
        var self = this;
        if (!projectId) return Promise.resolve("");
        var cached = this._extractBotId(this._knownProject(projectId));
        if (!cached && typeof window.currentProjectBotId === "string" &&
            String(window.currentProjectBotIdProject || "") === String(projectId)) {
            cached = window.currentProjectBotId;
        }
        if (cached) return Promise.resolve(cached);
        return this.request("/api/vibe/projects/" + encodeURIComponent(projectId), {
            headers: { "Accept": "application/json" },
            cache: "no-store"
        }).then(function (response) {
            if (!response.ok) {
                throw new Error(self.t("vibe-mcp-project-map-failed", "Could not resolve the bot linked to this project"));
            }
            var contentType = response.headers && response.headers.get ? (response.headers.get("content-type") || "") : "";
            if (contentType && contentType.indexOf("application/json") === -1) {
                throw new Error(self.t("vibe-mcp-project-map-failed", "Could not resolve the bot linked to this project"));
            }
            return response.json();
        }).then(function (payload) {
            if (!payload || payload.success === false) {
                throw new Error(self.t("vibe-mcp-project-map-failed", "Could not resolve the bot linked to this project"));
            }
            var project = payload.project || (payload.data && payload.data.project) || payload.data || payload;
            var botId = self._extractBotId(project);
            if (botId) {
                window.currentProjectBotId = botId;
                window.currentProjectBotIdProject = String(projectId);
            }
            return botId;
        }).catch(function () {
            throw new Error(self.t("vibe-mcp-project-map-failed", "Could not resolve the bot linked to this project"));
        });
    },

    _readJson: function (response, label) {
        if (!response) throw new Error(this.t("vibe-mcp-request-failed", "Request failed"));
        if (!response.ok) {
            throw new Error(this.t("vibe-mcp-http-error", "Request failed (HTTP {status})", { status: response.status }));
        }
        var contentType = response.headers && response.headers.get ? (response.headers.get("content-type") || "") : "";
        if (contentType && contentType.indexOf("application/json") === -1) {
            throw new Error(this.t("vibe-mcp-invalid-response", "Server returned an invalid response"));
        }
        return response.json().catch(function () {
            throw new Error(label ? String(label) : "invalid JSON");
        });
    },

    _normalizeServer: function (raw) {
        var enabled = raw && raw.enabled === true;
        var health = String((raw && raw.health) || "").toLowerCase();
        if (!enabled) {
            health = "disabled";
        } else if (health !== "connected" && health !== "unavailable" && health !== "stale" &&
            health !== "unchecked" && health !== "disabled") {
            if (raw && raw.stale === true) health = "stale";
            else if (raw && raw.reachable === true) health = "connected";
            else if (raw && raw.reachable === false) health = "unavailable";
            else health = "unchecked";
        }
        var count = raw && raw.tools_count;
        if (count === null || typeof count === "undefined" || count === "") {
            count = null;
        } else {
            count = Number(count);
            if (!isFinite(count) || count < 0) count = null;
        }
        var tools = Array.isArray(raw && raw.tools) ? raw.tools.filter(function (tool) {
            return tool && typeof tool === "object" && tool.name;
        }).map(function (tool) {
            return { name: String(tool.name), description: String(tool.description || "") };
        }) : [];
        if (enabled && health === "connected" && count === null) count = tools.length;
        return {
            name: String((raw && raw.name) || "Unnamed server"),
            command: String((raw && raw.server_type) || "") + (raw && raw.description ? " — " + raw.description : ""),
            enabled: enabled,
            health: health,
            reachable: raw && typeof raw.reachable === "boolean" ? raw.reachable : (health === "connected" ? true : (health === "unavailable" || health === "stale" ? false : null)),
            stale: !!(raw && raw.stale) || health === "stale",
            tools: tools,
            tools_count: count,
            tools_active: !!(raw && raw.tools_active) || health === "connected",
            last_checked: raw && raw.last_checked ? String(raw.last_checked) : null,
            response_time_ms: raw && typeof raw.response_time_ms === "number" ? raw.response_time_ms : null,
            error: raw && raw.error ? String(raw.error) : null
        };
    },

    _legacyRefresh: function (seq) {
        var self = this;
        return this.request("/api/sources/mcp", {
            headers: { "Content-Type": "application/json", "Accept": "application/json" }
        }).then(function (response) {
            return self._readJson(response);
        }).then(function (data) {
            if (seq !== undefined && seq !== self._state.seq) return;
            if (!data || data.success !== true) {
                throw new Error((data && data.error) || "MCP endpoint reported failure");
            }
            var servers = (Array.isArray(data.data) ? data.data : []).map(function (server) {
                return self._normalizeServer(server);
            });
            self._state.servers = servers;
            self.renderServers(servers);
        }).catch(function (err) {
            if (seq !== undefined && seq !== self._state.seq) return;
            var container = document.getElementById("mcpServerList");
            if (container) container.innerHTML = '<div class="mcp-error">' + self._esc(err.message || String(err)) + "</div>";
        });
    },

    refreshServers: function () {
        var self = this;
        var seq = ++this._state.seq;
        var listContainer = document.getElementById("mcpServerList");
        var projectId = this._projectId();
        this._state.projectId = projectId;
        this._state.error = "";
        this._state.unavailable = "";

        /* Compatibility for standalone embeds without the Vibe shell panel. */
        if (!projectId && !this._isShellPanel()) {
            if (listContainer) listContainer.innerHTML = '<div class="mcp-loading">' + this._esc(this.t("vibe-loading-servers", "Loading servers...")) + "</div>";
            return this._legacyRefresh(seq);
        }
        if (!projectId) {
            this._state.botId = "";
            this._renderUnavailable(this.t("vibe-mcp-select-project", "Select a project to manage MCP servers."));
            return Promise.resolve();
        }
        if (listContainer) {
            listContainer.innerHTML = '<div class="mcp-loading">' + this._esc(this.t("vibe-loading-servers", "Loading servers...")) + "</div>";
        }
        return this.resolveBotId(projectId).then(function (botId) {
            if (seq !== self._state.seq || projectId !== self._projectId()) return;
            if (!botId) {
                self._state.botId = "";
                self._renderUnavailable(self.t("vibe-mcp-no-bot-mapping", "No bot is linked to this project."));
                return;
            }
            self._state.botId = String(botId);
            return self._fetchServers(projectId, botId, seq);
        }).catch(function (err) {
            if (seq !== self._state.seq || projectId !== self._projectId()) return;
            self._state.botId = "";
            self._state.servers = [];
            self._renderUnavailable((err && err.message) || self.t("vibe-mcp-project-map-failed", "Could not resolve the bot linked to this project."), true);
        });
    },

    _fetchServers: function (projectId, botId, seq) {
        var self = this;
        var path = "/api/sources/mcp?bot_id=" + encodeURIComponent(botId);
        return this.request(path, {
            headers: { "Content-Type": "application/json", "Accept": "application/json" },
            cache: "no-store"
        }).then(function (response) {
            return self._readJson(response);
        }).then(function (data) {
            if (seq !== self._state.seq || projectId !== self._projectId()) return;
            if (!data || data.success !== true) {
                throw new Error((data && data.error) || self.t("vibe-mcp-load-failed", "MCP servers unavailable"));
            }
            var servers = (Array.isArray(data.data) ? data.data : []).map(function (server) {
                return self._normalizeServer(server);
            });
            self._state.servers = servers;
            self.renderServers(servers);
            self._publishAvailability();
        }).catch(function (err) {
            if (seq !== self._state.seq || projectId !== self._projectId()) return;
            self._state.error = (err && err.message) || self.t("vibe-mcp-load-failed", "MCP servers unavailable");
            self._renderUnavailable(self._state.error, true);
        });
    },

    _renderUnavailable: function (message, isError) {
        var listContainer = document.getElementById("mcpServerList");
        this._state.unavailable = message || "";
        if (listContainer) {
            listContainer.innerHTML =
                '<div class="mcp-empty' + (isError ? " mcp-error" : "") + '" role="status" aria-live="polite">' +
                '<div>' + this._esc(message) + "</div>" +
                '<button type="button" class="mcp-retry-btn" onclick="vibeMcp.refreshServers()">' +
                this._esc(this.t("action-retry", "Retry")) + "</button></div>";
        }
        this._setStatus(message, !!isError);
        this._publishAvailability();
    },

    _setStatus: function (message, isError) {
        var statusNode = document.getElementById("mcpPanelStatus");
        if (!statusNode) return;
        statusNode.textContent = message || "";
        statusNode.className = "mcp-panel-status" + (isError ? " is-error" : "");
        statusNode.setAttribute("role", isError ? "alert" : "status");
        statusNode.setAttribute("aria-live", isError ? "assertive" : "polite");
    },

    _notifyError: function (message) {
        this._state.error = message;
        this._setStatus(message, true);
        if (window.GBModal && typeof window.GBModal.alert === "function") {
            window.GBModal.alert(message);
        }
    },

    _showErrorBanner: function (message) {
        this._state.error = message;
        this._setStatus(message, true);
        var listContainer = document.getElementById("mcpServerList");
        if (!listContainer) return;
        var banner = document.createElement("div");
        banner.className = "mcp-error mcp-error-banner";
        banner.setAttribute("role", "alert");
        banner.innerHTML = "<span>" + this._esc(message) + "</span>" +
            '<button type="button" class="mcp-retry-btn" onclick="vibeMcp.refreshServers()">' +
            this._esc(this.t("action-retry", "Retry")) + "</button>";
        if (listContainer.firstChild) listContainer.insertBefore(banner, listContainer.firstChild);
        else listContainer.appendChild(banner);
    },

    toggleServer: function (name, enable) {
        var self = this;
        var projectId = this._projectId();
        var legacy = !projectId && !this._isShellPanel();
        var resolve = legacy ? Promise.resolve("") : this.resolveBotId(projectId);
        return resolve.then(function (botId) {
            if (!legacy && !botId) {
                var missing = self.t("vibe-mcp-no-bot-mapping", "No bot is linked to this project.");
                self._notifyError(missing);
                self._renderUnavailable(missing);
                return;
            }
            if (!legacy) self._state.botId = String(botId);
            var path = "/api/sources/mcp/" + encodeURIComponent(name) + "/" + (enable ? "enable" : "disable");
            if (!legacy) path += "?bot_id=" + encodeURIComponent(botId);
            return self.request(path, {
                method: "POST",
                headers: { "Content-Type": "application/json", "Accept": "application/json" },
                body: "{}"
            }).then(function (response) {
                return self._readJson(response, self.t("vibe-mcp-toggle-failed", "MCP server update failed"));
            }).then(function (data) {
                if (!data || data.success !== true) {
                    throw new Error((data && data.error) || self.t("vibe-mcp-toggle-failed", "MCP server update failed"));
                }
                return self.refreshServers();
            }).catch(function (err) {
                var message = (err && err.message) || self.t("vibe-mcp-toggle-failed", "MCP server update failed");
                var input = document.querySelector ? document.querySelector('input[data-mcp-name="' + String(name).replace(/"/g, '\\"') + '"]') : null;
                if (input) input.checked = !enable;
                self._notifyError(message);
                var readBack = self.refreshServers();
                return Promise.resolve(readBack).then(function () {
                    self._showErrorBanner(message);
                });
            });
        });
    },

    testServer: function (name) {
        var self = this;
        var projectId = this._projectId();
        var server = (this._state.servers || []).find(function (item) { return item.name === name; });
        if (server && !server.enabled) {
            this._setStatus(this.t("vibe-mcp-disabled-no-probe", "MCP server is disabled; no probe was sent"), true);
            return Promise.resolve();
        }
        if (!projectId && !this._isShellPanel()) {
            return this.request("/api/sources/mcp/" + encodeURIComponent(name) + "/test", {
                method: "POST",
                headers: { "Content-Type": "application/json", "Accept": "application/json" },
                body: "{}"
            }).then(function (response) { return self._readJson(response); }).then(function () {
                return self.refreshServers();
            });
        }
        return this.resolveBotId(projectId).then(function (botId) {
            if (!botId) {
                var missing = self.t("vibe-mcp-no-bot-mapping", "No bot is linked to this project.");
                self._notifyError(missing);
                self._renderUnavailable(missing);
                return;
            }
            self._state.botId = String(botId);
            return self.request("/api/sources/mcp/" + encodeURIComponent(name) + "/test?bot_id=" + encodeURIComponent(botId), {
                method: "POST",
                headers: { "Content-Type": "application/json", "Accept": "application/json" },
                body: "{}"
            }).then(function (response) {
                return self._readJson(response, self.t("vibe-mcp-check-failed", "MCP check failed"));
            }).then(function (data) {
                var ok = data && data.success === true && (!data.data || data.data.health === "connected");
                var errorMessage = ok ? "" : ((data && (data.error || (data.data && data.data.error || data.data && data.data.message))) ||
                    self.t("vibe-mcp-check-failed", "MCP check failed"));
                if (!ok) {
                    self._notifyError(errorMessage);
                    return self._asyncRefresh().then(function () {
                        self._showErrorBanner(errorMessage);
                    });
                }
                return self._asyncRefresh();
            }).catch(function (err) {
                var message = (err && err.message) || self.t("vibe-mcp-check-failed", "MCP check failed");
                self._notifyError(message);
                return self._asyncRefresh().then(function () {
                    self._showErrorBanner(message);
                });
            });
        }).catch(function (err) {
            var message = (err && err.message) || self.t("vibe-mcp-check-failed", "MCP check failed");
            self._notifyError(message);
            self._renderUnavailable(message, true);
        });
    },

    _asyncRefresh: function () {
        var result = this.refreshServers();
        return result && typeof result.then === "function" ? result : Promise.resolve(result);
    },

    checkAll: function () {
        var self = this;
        var enabled = (this._state.servers || []).filter(function (server) { return server.enabled; });
        return enabled.reduce(function (chain, server) {
            return chain.then(function () { return self.testServer(server.name); });
        }, Promise.resolve());
    },

    _statusLabel: function (server) {
        if (!server.enabled) return this.t("vibe-mcp-status-disabled", "Disabled");
        switch (server.health) {
            case "connected": return this.t("vibe-mcp-status-connected", "Connected");
            case "unavailable": return this.t("vibe-mcp-status-unavailable", "Unavailable");
            case "stale": return this.t("vibe-mcp-status-stale", "Stale");
            default: return this.t("vibe-mcp-status-unchecked", "Not checked");
        }
    },

    _statusClass: function (server) {
        if (!server.enabled) return "status-inactive";
        if (server.health === "connected") return "status-connected";
        if (server.health === "unavailable") return "status-unavailable";
        if (server.health === "stale") return "status-stale";
        return "status-unchecked";
    },

    _toolsSummary: function (server) {
        if (!server.enabled) return this.t("vibe-mcp-disabled-no-probe", "MCP server is disabled; no probe was sent");
        if (server.health === "unchecked") return this.t("vibe-mcp-tools-unknown", "Tools unknown — not checked");
        if (server.health === "unavailable") {
            return this.t("vibe-mcp-tools-unavailable", "Tools unavailable") +
                (server.error ? " — " + server.error : "");
        }
        if (server.health === "stale") {
            return this.t("vibe-mcp-tools-stale", "Previous discovery is stale; re-check to validate");
        }
        if (server.health === "connected") {
            if (server.tools_count === 0) return this.t("vibe-mcp-tools-zero", "0 tools");
            if (server.tools.length) return "";
            return this.t("vibe-mcp-tools-count", "{count} tools", { count: server.tools_count });
        }
        return "";
    },

    renderServers: function (servers) {
        var listContainer = document.getElementById("mcpServerList");
        if (!listContainer) return;
        this._state.servers = servers || [];

        if (!servers || servers.length === 0) {
            listContainer.innerHTML = '<div class="mcp-empty">' +
                this._esc(this.t("vibe-mcp-empty", "No MCP servers configured for the selected bot.")) + "</div>";
            return;
        }

        var self = this;
        var html = "";
        servers.forEach(function (server) {
            var statusLabel = self._statusLabel(server);
            var statusClass = self._statusClass(server);
            var checked = "";
            if (server.last_checked) {
                checked = self.t("vibe-mcp-last-checked", "Last checked {time}", { time: server.last_checked });
                if (server.response_time_ms !== null) {
                    checked += " · " + self.t("vibe-mcp-response-time", "{ms} ms", { ms: server.response_time_ms });
                }
            }
            var toolsSummary = self._toolsSummary(server);
            var toolsHtml = "";
            if (server.enabled && server.health === "connected" && server.tools.length) {
                toolsHtml = self.renderTools(server.tools, server.tools_count);
            } else if (toolsSummary) {
                toolsHtml = '<div class="mcp-no-tools">' + self._esc(toolsSummary) + "</div>";
            }
            var checkDisabled = !server.enabled ? " disabled" : "";
            var cardClass = "mcp-server-card mcp-health-" + server.health + (server.stale ? " is-stale" : "");
            html +=
                '<div class="' + cardClass + '" data-mcp-server="' + self._esc(server.name) + '">' +
                    '<div class="mcp-server-header">' +
                        '<span class="mcp-status-dot ' + statusClass + '" aria-hidden="true"></span>' +
                        '<div class="mcp-server-info">' +
                            '<h4>' + self._esc(server.name) + "</h4>" +
                            '<span class="mcp-server-cmd">' + self._esc(server.command) + "</span>" +
                            '<span class="mcp-health-label ' + statusClass + '">' + self._esc(statusLabel) + "</span>" +
                            (checked ? '<span class="mcp-last-checked">' + self._esc(checked) + "</span>" : "") +
                        "</div>" +
                        '<label class="mcp-toggle-switch">' +
                            '<input type="checkbox" data-mcp-name="' + self._esc(server.name) + '" ' +
                                (server.enabled ? "checked " : "") +
                                'aria-label="' + self._esc(server.name) + '" ' +
                                'onchange="vibeMcp.toggleServer(this.getAttribute(\'data-mcp-name\'), this.checked)">' +
                            '<span class="mcp-slider round"></span>' +
                        "</label>" +
                    "</div>" +
                    '<div class="mcp-server-actions">' +
                        '<button type="button" class="mcp-check-btn" data-mcp-check="' + self._esc(server.name) + '" ' +
                            (server.enabled ? "" : "disabled ") +
                            'onclick="vibeMcp.testServer(this.getAttribute(\'data-mcp-check\'))">' +
                            self._esc(self.t("vibe-mcp-check", "Check")) + "</button>" +
                    "</div>" +
                    '<div class="mcp-tools-list">' + toolsHtml + "</div>" +
                "</div>";
        });
        listContainer.innerHTML = html;
        this._publishAvailability();
    },

    renderTools: function (tools, count) {
        if (count === 0) return '<div class="mcp-no-tools">' + this._esc(this.t("vibe-mcp-tools-zero", "0 tools")) + "</div>";
        if (!tools || tools.length === 0) {
            return '<div class="mcp-no-tools">' + this._esc(this.t("vibe-mcp-tools-count", "{count} tools", { count: count === null ? "?" : count })) + "</div>";
        }
        var displayTools = tools.slice(0, 3);
        var toolsHtml = displayTools.map(function (tool) {
            return '<div class="mcp-tool-pill" title="' + this._esc(tool.description || "") + '">' + this._esc(tool.name) + "</div>";
        }, this).join("");
        if (tools.length > 3) {
            toolsHtml += '<div class="mcp-tool-more">+' + (tools.length - 3) + "</div>";
        }
        if (count !== null && count > tools.length) {
            toolsHtml += '<div class="mcp-tool-more">' + this._esc(this.t("vibe-mcp-tools-count", "{count} tools", { count: count })) + "</div>";
        }
        return toolsHtml;
    },

    _publishAvailability: function () {
        var servers = this._state.servers || [];
        var connected = servers.filter(function (server) { return server.enabled && server.health === "connected" && !server.stale; });
        var tools = [];
        connected.forEach(function (server) {
            (server.tools || []).forEach(function (tool) {
                tools.push(server.name + "." + tool.name);
            });
        });
        var detail = {
            projectId: this._state.projectId,
            botId: this._state.botId,
            healthyServers: connected.length,
            totalServers: servers.length,
            tools: tools
        };
        window.vibeMcpAvailability = detail;
        try {
            if (document && typeof document.dispatchEvent === "function" && typeof CustomEvent !== "undefined") {
                document.dispatchEvent(new CustomEvent("gb:vibe-mcp-status", { detail: detail }));
            }
        } catch (ignore) { /* event unavailable in offline harness */ }
    },

    _esc: function (str) {
        if (str === null || str === undefined) return "";
        var div = document.createElement("div");
        div.textContent = String(str);
        return div.innerHTML;
    }
};

(function () {
    var __cb = function () {
        if (window.vibeMcp && typeof window.vibeMcp.init === "function") {
            window.vibeMcp.init();
        }
    };
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", __cb);
    } else {
        __cb();
    }
})();
