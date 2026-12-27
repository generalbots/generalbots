window.vibeMcp = window.vibeMcp || {
    _state: {
        projectId: "",
        botId: "",
        runId: "",
        runState: "",
        runToolCallCount: null,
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
            document.addEventListener("gb:vibe-run-context", function (event) {
                var detail = (event && event.detail) || {};
                var pid = self._projectId();
                if (detail.project_id && pid && String(detail.project_id) !== String(pid)) return;
                var previousRunId = String(self._state.runId || "");
                var nextRunId = detail.run_id != null ? String(detail.run_id) : "";
                self._setRunContext(detail);
                if (nextRunId && (nextRunId !== previousRunId || (!self._state.botId && detail.bot_id))) {
                    self.refreshServers();
                }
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

    _isSafeBotId: function (value) {
        return /^[A-Za-z0-9][A-Za-z0-9_-]{0,127}$/.test(String(value || "").trim());
    },

    _extractBotId: function (project) {
        if (!project || typeof project !== "object") return "";
        if (typeof project.bot_id === "string" && this._isSafeBotId(project.bot_id)) {
            return project.bot_id.trim();
        }
        if (project.payload && typeof project.payload === "object") {
            if (typeof project.payload.bot_id === "string" && this._isSafeBotId(project.payload.bot_id)) {
                return project.payload.bot_id.trim();
            }
            if (typeof project.payload.botId === "string" && this._isSafeBotId(project.payload.botId)) {
                return project.payload.botId.trim();
            }
        }
        return "";
    },

    /* A run carries the bot identity it executed against. Website/app
     * projects often have no payload.bot_id, so the selected or latest run is
     * the authoritative fallback for the MCP panel's bot mapping. */
    _isUsableBotId: function (value) {
        var id = String(value || "").trim();
        if (!this._isSafeBotId(id)) return false;
        return !/^0{8}-0{4}-0{4}-0{4}-0{12}$/.test(id);
    },

    _normalizeRunContext: function (raw) {
        if (!raw || typeof raw !== "object") return null;
        var runId = raw.run_id != null ? raw.run_id : raw.runId;
        if (!runId) return null;
        var bot = typeof raw.bot_id === "string" ? raw.bot_id
            : (typeof raw.botId === "string" ? raw.botId : "");
        bot = this._isUsableBotId(bot) ? String(bot).trim() : "";
        var count = raw.tool_call_count;
        if (count === null || typeof count === "undefined" || count === "") {
            count = raw.toolCallCount;
        }
        if (count === null || typeof count === "undefined" || count === "") {
            count = null;
        } else {
            count = Number(count);
            if (!isFinite(count) || count < 0) count = null;
        }
        return {
            runId: String(runId),
            projectId: (raw.project_id != null ? raw.project_id
                : (raw.projectId != null ? raw.projectId : "")) + "",
            botId: bot,
            state: raw.state != null ? String(raw.state) : "",
            toolCallCount: count
        };
    },

    _setRunContext: function (run) {
        var ctx = run ? this._normalizeRunContext(run) : null;
        this._state.runId = ctx ? ctx.runId : "";
        this._state.runState = ctx ? ctx.state : "";
        this._state.runToolCallCount = ctx ? ctx.toolCallCount : null;
        var node = document && typeof document.getElementById === "function"
            ? document.getElementById("vibeMcpRun")
            : null;
        if (!node) return;
        if (!ctx) {
            node.textContent = this.t("vibe-mcp-run-none", "Run: —");
            if (typeof node.removeAttribute === "function") node.removeAttribute("data-run-id");
            return;
        }
        var text = this.t("vibe-mcp-run", "Run: {run}", { run: ctx.runId });
        if (ctx.state) {
            text += " · " + this.t("vibe-mcp-run-state", "State: {state}", { state: ctx.state });
        }
        if (ctx.toolCallCount !== null) {
            text += " · " + this.t("vibe-mcp-run-calls", "{count} tool calls", { count: ctx.toolCallCount });
        }
        node.textContent = text;
        if (typeof node.setAttribute === "function") node.setAttribute("data-run-id", ctx.runId);
    },

    _selectedRun: function (projectId) {
        if (!window.VibeRun || typeof window.VibeRun.current !== "function") return null;
        var raw = null;
        try { raw = window.VibeRun.current(); } catch (ignore) { raw = null; }
        var ctx = this._normalizeRunContext(raw);
        if (!ctx) return null;
        if (ctx.projectId && projectId && ctx.projectId !== String(projectId)) return null;
        return ctx;
    },

    _fetchRunContext: function (projectId, seq) {
        var self = this;
        var selected = this._selectedRun(projectId);
        if (selected && selected.botId) return Promise.resolve(selected);
        if (selected && selected.runId) {
            return this.request("/api/vibe/run/" + encodeURIComponent(selected.runId), {
                headers: { "Accept": "application/json" },
                cache: "no-store"
            }).then(function (response) {
                return self._readJson(response);
            }).then(function (raw) {
                var ctx = self._normalizeRunContext(raw);
                if (!ctx || (ctx.projectId && String(ctx.projectId) !== String(projectId))) return selected;
                return ctx;
            }).catch(function () { return selected; });
        }
        return this.request("/api/vibe/runs?limit=8&project_id=" + encodeURIComponent(projectId), {
            headers: { "Accept": "application/json" },
            cache: "no-store"
        }).then(function (response) {
            return self._readJson(response);
        }).then(function (data) {
            var runs = Array.isArray(data) ? data : (data && Array.isArray(data.runs) ? data.runs : []);
            var filtered = runs.filter(function (run) {
                return run && run.run_id &&
                    (!run.project_id || String(run.project_id) === String(projectId));
            });
            if (!filtered.length) return null;
            var active = filtered.find(function (run) {
                var runState = String(run.state || "").toLowerCase();
                return runState === "running" || runState === "pending" ||
                    runState === "awaiting_approval";
            });
            return self._normalizeRunContext(active || filtered[0]);
        }).catch(function () { return null; });
    },

    _setBotContext: function (botId) {
        var id = this._isSafeBotId(botId) ? String(botId).trim() : "";
        this._state.botId = id;
        var node = document && typeof document.getElementById === "function"
            ? document.getElementById("vibeMcpBot")
            : null;
        if (!node) return;
        node.textContent = id ? this.t("vibe-mcp-bot", "Bot: {bot}", { bot: id }) : "";
        if (id) node.setAttribute("data-bot-id", id);
        else if (typeof node.removeAttribute === "function") node.removeAttribute("data-bot-id");
    },

    _stillOnProject: function (projectId) {
        return String(projectId || "") === String(this._projectId() || "");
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

    resolveBotId: function (projectId, fallbackBotId) {
        var self = this;
        if (!projectId) return Promise.resolve("");
        var fallback = this._isUsableBotId(fallbackBotId) ? String(fallbackBotId).trim() : "";
        var cached = this._extractBotId(this._knownProject(projectId));
        if (!cached && typeof window.currentProjectBotId === "string" &&
            String(window.currentProjectBotIdProject || "") === String(projectId) &&
            this._isSafeBotId(window.currentProjectBotId)) {
            cached = String(window.currentProjectBotId).trim();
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
            var botId = self._extractBotId(project) || fallback;
            if (botId && projectId === self._projectId()) {
                window.currentProjectBotId = botId;
                window.currentProjectBotIdProject = String(projectId);
            }
            return botId;
        }).catch(function () {
            if (fallback) return fallback;
            throw new Error(self.t("vibe-mcp-project-map-failed", "Could not resolve the bot linked to this project"));
        });
    },

    _selectedBotId: function (projectId) {
        if (String(projectId || "") === String(this._state.projectId || "") &&
            this._isUsableBotId(this._state.botId)) {
            return Promise.resolve(String(this._state.botId).trim());
        }
        return this.resolveBotId(projectId);
    },

    _readJson: function (response, label) {
        var self = this;
        if (!response) return Promise.reject(new Error(this.t("vibe-mcp-request-failed", "Request failed")));
        if (!response.ok) {
            var statusMessage = this.t("vibe-mcp-http-error", "Request failed (HTTP {status})", { status: response.status });
            if (typeof response.json !== "function") return Promise.reject(new Error(statusMessage));
            return Promise.resolve().then(function () {
                return response.json();
            }).then(function (data) {
                var detail = data && (data.error || data.message);
                throw new Error(detail ? self._safeError(detail) : statusMessage);
            }, function () {
                throw new Error(statusMessage);
            });
        }
        var contentType = response.headers && response.headers.get ? (response.headers.get("content-type") || "") : "";
        if (contentType && contentType.indexOf("application/json") === -1) {
            return Promise.reject(new Error(this.t("vibe-mcp-invalid-response", "Server returned an invalid response")));
        }
        return Promise.resolve().then(function () {
            return response.json();
        }).catch(function () {
            throw new Error(label ? String(label) : self.t("vibe-mcp-invalid-response", "Server returned an invalid response"));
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
        if (health === "disabled" && enabled) health = "unchecked";
        if (health === "connected" && raw && (raw.reachable === false || raw.stale === true)) {
            health = raw.stale === true ? "stale" : "unavailable";
        }
        if (health === "connected" && raw && raw.tools_active === false) {
            health = "stale";
        }
        var stale = health === "stale";
        var tools = Array.isArray(raw && raw.tools) ? raw.tools.filter(function (tool) {
            return tool && typeof tool === "object" && tool.name;
        }).map(function (tool) {
            return { name: String(tool.name), description: String(tool.description || "") };
        }) : [];
        var count = raw && raw.tools_count;
        if (count === null || typeof count === "undefined" || count === "") {
            count = null;
        } else {
            count = Number(count);
            if (!isFinite(count) || count < 0) count = null;
        }
        if (health === "connected") {
            if (count === null && raw && Array.isArray(raw.tools)) count = tools.length;
        } else {
            count = null;
        }
        var toolsActive = enabled && health === "connected" && !stale &&
            !(raw && raw.tools_active === false);
        return {
            name: String((raw && raw.name) || "Unnamed server"),
            command: String((raw && raw.server_type) || "") + (raw && raw.description ? " — " + raw.description : ""),
            enabled: enabled,
            health: health,
            reachable: health === "connected" ? true : (health === "unavailable" || health === "stale" ? false : null),
            stale: stale,
            tools: tools,
            tools_count: health === "connected" ? count : null,
            tools_active: toolsActive,
            last_checked: raw && raw.last_checked ? String(raw.last_checked) : null,
            response_time_ms: raw && typeof raw.response_time_ms === "number" ? raw.response_time_ms : null,
            error: raw && raw.error ? this._safeError(raw.error) : null,
            _raw: raw && typeof raw === "object" ? raw : null
        };
    },

    _safeError: function (message) {
        var text = String(message || "");
        if (/(?:https?:\/\/|authorization\s*[:=]|api[_-]?key\s*[:=]|access[_-]?token\s*[:=])/i.test(text)) {
            return this.t("vibe-mcp-invalid-response", "Server returned an invalid response");
        }
        return text;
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
            var message = self._safeError((err && err.message) || String(err));
            self._state.error = message;
            var container = document.getElementById("mcpServerList");
            if (container) container.innerHTML = '<div class="mcp-error">' + self._esc(message) + "</div>";
            self._publishAvailability();
        });
    },

    refreshServers: function () {
        var self = this;
        var seq = ++this._state.seq;
        var listContainer = document.getElementById("mcpServerList");
        var projectId = this._projectId();
        this._state.projectId = projectId;
        this._state.servers = [];
        this._state.error = "";
        this._state.unavailable = "";
        this._setRunContext(null);
        this._setBotContext("");
        this._setStatus("", false);
        this._publishAvailability();

        /* Compatibility for standalone embeds without the Vibe shell panel. */
        if (!projectId && !this._isShellPanel()) {
            if (listContainer) listContainer.innerHTML = '<div class="mcp-loading">' + this._esc(this.t("vibe-loading-servers", "Loading servers...")) + "</div>";
            return this._legacyRefresh(seq);
        }
        if (!projectId) {
            this._renderUnavailable(this.t("vibe-mcp-select-project", "Select a project to manage MCP servers."));
            return Promise.resolve();
        }
        if (listContainer) {
            listContainer.innerHTML = '<div class="mcp-loading">' + this._esc(this.t("vibe-loading-servers", "Loading servers...")) + "</div>";
        }
        return this._fetchRunContext(projectId, seq).then(function (runCtx) {
            if (seq !== self._state.seq || projectId !== self._projectId()) return;
            self._setRunContext(runCtx);
            return self.resolveBotId(projectId, runCtx && runCtx.botId).then(function (botId) {
                if (seq !== self._state.seq || projectId !== self._projectId()) return;
                if (!botId) {
                    self._renderUnavailable(self.t("vibe-mcp-no-bot-mapping", "No bot is linked to this project."));
                    return;
                }
                self._setBotContext(String(botId));
                return self._fetchServers(projectId, botId, seq);
            });
        }).catch(function (err) {
            if (seq !== self._state.seq || projectId !== self._projectId()) return;
            self._setBotContext("");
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
            self._state.error = self._safeError((err && err.message) || self.t("vibe-mcp-load-failed", "MCP servers unavailable"));
            self._renderUnavailable(self._state.error, true);
        });
    },

    _renderUnavailable: function (message, isError) {
        var listContainer = document.getElementById("mcpServerList");
        this._state.unavailable = this._safeError(message || "");
        if (listContainer) {
            listContainer.innerHTML =
                '<div class="mcp-empty' + (isError ? " mcp-error" : "") + '" role="status" aria-live="polite">' +
                '<div>' + this._esc(this._state.unavailable) + "</div>" +
                '<button type="button" class="mcp-retry-btn" onclick="vibeMcp.refreshServers()">' +
                this._esc(this.t("action-retry", "Retry")) + "</button></div>";
        }
        this._setStatus(this._state.unavailable, !!isError);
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
        var safe = this._safeError(message || "");
        this._state.error = safe;
        this._setStatus(safe, true);
        if (window.GBModal && typeof window.GBModal.alert === "function") {
            window.GBModal.alert(safe);
        }
    },

    _showErrorBanner: function (message) {
        var safe = this._safeError(message || "");
        this._state.error = safe;
        this._setStatus(safe, true);
        var listContainer = document.getElementById("mcpServerList");
        if (!listContainer) return;
        var banner = document.createElement("div");
        banner.className = "mcp-error mcp-error-banner";
        banner.setAttribute("role", "alert");
        banner.innerHTML = "<span>" + this._esc(safe) + "</span>" +
            '<button type="button" class="mcp-retry-btn" onclick="vibeMcp.refreshServers()">' +
            this._esc(this.t("action-retry", "Retry")) + "</button>";
        if (listContainer.firstChild) listContainer.insertBefore(banner, listContainer.firstChild);
        else listContainer.appendChild(banner);
    },

    _revertSwitch: function (name, enable) {
        if (!document || typeof document.querySelector !== "function") return;
        var input = document.querySelector('input[data-mcp-name="' +
            String(name).replace(/\\/g, "\\\\").replace(/"/g, '\\"') + '"]');
        if (input) input.checked = !enable;
    },

    toggleServer: function (name, enable) {
        var self = this;
        var projectId = this._projectId();
        var legacy = !projectId && !this._isShellPanel();
        var resolve = legacy ? Promise.resolve("") : this._selectedBotId(projectId);
        return resolve.then(function (botId) {
            if (!legacy && !self._stillOnProject(projectId)) return;
            if (!legacy && !botId) {
                var missing = self.t("vibe-mcp-no-bot-mapping", "No bot is linked to this project.");
                self._revertSwitch(name, enable);
                self._notifyError(missing);
                self._renderUnavailable(missing);
                return;
            }
            if (!legacy) self._setBotContext(String(botId));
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
                if (!self._stillOnProject(projectId)) return;
                return self.refreshServers();
            }).catch(function (err) {
                if (!self._stillOnProject(projectId)) return;
                var raw = (err && err.message) || self.t("vibe-mcp-toggle-failed", "MCP server update failed");
                var message = self._safeError(raw);
                self._revertSwitch(name, enable);
                self._notifyError(message);
                var readBack = self.refreshServers();
                return Promise.resolve(readBack).then(function () {
                    if (!self._stillOnProject(projectId)) return;
                    var current = (self._state.servers || []).find(function (item) { return item.name === name; });
                    if (current) self._revertSwitch(name, !current.enabled);
                    else self._revertSwitch(name, enable);
                    self._showErrorBanner(message);
                });
            });
        }).catch(function (err) {
            if (!self._stillOnProject(projectId)) return;
            var message = self._safeError((err && err.message) || self.t("vibe-mcp-toggle-failed", "MCP server update failed"));
            self._revertSwitch(name, enable);
            self._notifyError(message);
            self._renderUnavailable(message, true);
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
            }).then(function (response) { return self._readJson(response, self.t("vibe-mcp-check-failed", "MCP check failed")); }).then(function (data) {
                var ok = data && data.success === true && (!data.data || data.data.health === "connected");
                if (!ok) {
                    var errorMessage = self._safeError((data && (data.error || (data.data && (data.data.error || data.data.message)))) ||
                        self.t("vibe-mcp-check-failed", "MCP check failed"));
                    self._notifyError(errorMessage);
                    return self._asyncRefresh().then(function () {
                        self._showErrorBanner(errorMessage);
                    });
                }
                return self._asyncRefresh();
            }).catch(function (err) {
                var message = self._safeError((err && err.message) || self.t("vibe-mcp-check-failed", "MCP check failed"));
                self._notifyError(message);
                return self._asyncRefresh().then(function () {
                    self._showErrorBanner(message);
                });
            });
        }
        return this._selectedBotId(projectId).then(function (botId) {
            if (!self._stillOnProject(projectId)) return;
            if (!botId) {
                var missing = self.t("vibe-mcp-no-bot-mapping", "No bot is linked to this project.");
                self._notifyError(missing);
                self._renderUnavailable(missing);
                return;
            }
            self._setBotContext(String(botId));
            return self.request("/api/sources/mcp/" + encodeURIComponent(name) + "/test?bot_id=" + encodeURIComponent(botId), {
                method: "POST",
                headers: { "Content-Type": "application/json", "Accept": "application/json" },
                body: "{}"
            }).then(function (response) {
                return self._readJson(response, self.t("vibe-mcp-check-failed", "MCP check failed"));
            }).then(function (data) {
                if (!self._stillOnProject(projectId)) return;
                var ok = data && data.success === true && (!data.data || data.data.health === "connected");
                var errorMessage = ok ? "" : self._safeError((data && (data.error || (data.data && (data.data.error || data.data.message)))) ||
                    self.t("vibe-mcp-check-failed", "MCP check failed"));
                if (!ok) {
                    self._notifyError(errorMessage);
                    return self._asyncRefresh(projectId).then(function () {
                        if (!self._stillOnProject(projectId)) return;
                        self._showErrorBanner(errorMessage);
                    });
                }
                return self._asyncRefresh(projectId);
            }).catch(function (err) {
                if (!self._stillOnProject(projectId)) return;
                var message = self._safeError((err && err.message) || self.t("vibe-mcp-check-failed", "MCP check failed"));
                self._notifyError(message);
                return self._asyncRefresh(projectId).then(function () {
                    if (!self._stillOnProject(projectId)) return;
                    self._showErrorBanner(message);
                });
            });
        }).catch(function (err) {
            if (!self._stillOnProject(projectId)) return;
            var message = self._safeError((err && err.message) || self.t("vibe-mcp-check-failed", "MCP check failed"));
            self._notifyError(message);
            self._renderUnavailable(message, true);
        });
    },

    _asyncRefresh: function (projectId) {
        if (projectId !== undefined && !this._stillOnProject(projectId)) return Promise.resolve();
        var result = this.refreshServers();
        return result && typeof result.then === "function" ? result : Promise.resolve(result);
    },

    checkAll: function () {
        var self = this;
        var projectId = this._projectId();
        var enabled = (this._state.servers || []).filter(function (server) { return server.enabled; });
        return enabled.reduce(function (chain, server) {
            return chain.then(function () {
                if (!self._stillOnProject(projectId)) return;
                return self.testServer(server.name);
            });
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
            this._publishAvailability();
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
            } else if (server.enabled && server.health === "stale" && server.tools.length) {
                toolsHtml = '<div class="mcp-tools-stale" aria-disabled="true">' +
                    self.renderTools(server.tools, null, true) + "</div>";
                if (toolsSummary) {
                    toolsHtml += '<div class="mcp-no-tools">' + self._esc(toolsSummary) + "</div>";
                }
            } else if (toolsSummary) {
                toolsHtml = '<div class="mcp-no-tools">' + self._esc(toolsSummary) + "</div>";
            }
            var checkDisabled = !server.enabled ? " disabled" : "";
            var cardClass = "mcp-server-card mcp-health-" + server.health + (server.stale ? " is-stale" : "");
            html +=
                '<div class="' + cardClass + '" data-mcp-server="' + self._esc(server.name) + '"' +
                    ' data-mcp-health="' + self._esc(server.health) + '"' +
                    ' data-mcp-enabled="' + (server.enabled ? "true" : "false") + '">' +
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
                        '<button type="button" class="mcp-check-btn" data-mcp-check="' + self._esc(server.name) + '"' +
                            checkDisabled +
                            ' onclick="vibeMcp.testServer(this.getAttribute(\'data-mcp-check\'))">' +
                            self._esc(self.t("vibe-mcp-check", "Check")) + "</button>" +
                        '<button type="button" class="mcp-check-btn" data-mcp-edit="' + self._esc(server.name) + '"' +
                            ' onclick="vibeMcpEditor.openEdit(this.getAttribute(\'data-mcp-edit\'))">' +
                            self._esc(self.t("vibe-mcp-edit", "Edit")) + "</button>" +
                        '<button type="button" class="mcp-check-btn" data-mcp-remove="' + self._esc(server.name) + '"' +
                            ' onclick="vibeMcpEditor.removeServer(this.getAttribute(\'data-mcp-remove\'))">' +
                            self._esc(self.t("vibe-mcp-remove", "Remove")) + "</button>" +
                    "</div>" +
                    '<div class="mcp-tools-list">' + toolsHtml + "</div>" +
                "</div>";
        });
        listContainer.innerHTML = html;
        this._publishAvailability();
    },

    renderTools: function (tools, count, stale) {
        if (count === 0) return '<div class="mcp-no-tools">' + this._esc(this.t("vibe-mcp-tools-zero", "0 tools")) + "</div>";
        if (!tools || tools.length === 0) {
            if (count === null || typeof count === "undefined") {
                return '<div class="mcp-no-tools">' + this._esc(this.t("vibe-mcp-tools-unknown", "Tools unknown — not checked")) + "</div>";
            }
            return '<div class="mcp-no-tools">' + this._esc(this.t("vibe-mcp-tools-count", "{count} tools", { count: count })) + "</div>";
        }
        var displayTools = tools.slice(0, 3);
        var toolsHtml = displayTools.map(function (tool) {
            return '<div class="mcp-tool-pill' + (stale ? " is-stale" : "") + '" title="' +
                this._esc(tool.description || "") + '">' + this._esc(tool.name) + "</div>";
        }, this).join("");
        if (tools.length > 3) {
            toolsHtml += '<div class="mcp-tool-more">+' + (tools.length - 3) + "</div>";
        }
        if (count !== null && count !== undefined && count > tools.length) {
            toolsHtml += '<div class="mcp-tool-more">' + this._esc(this.t("vibe-mcp-tools-count", "{count} tools", { count: count })) + "</div>";
        }
        return toolsHtml;
    },

    _publishAvailability: function () {
        var servers = this._state.servers || [];
        var connected = servers.filter(function (server) {
            return server.enabled && server.health === "connected" && !server.stale && server.tools_active !== false;
        });
        var tools = [];
        connected.forEach(function (server) {
            if (!Array.isArray(server.tools)) return;
            server.tools.forEach(function (tool) {
                if (!tool || !tool.name) return;
                tools.push(server.name + "." + tool.name);
            });
        });
        var detail = {
            projectId: this._state.projectId,
            botId: this._state.botId,
            runId: this._state.runId || "",
            runState: this._state.runState || "",
            healthyServers: connected.length,
            totalServers: servers.length,
            tools: tools,
            hasVerifiedDiscovery: connected.length > 0,
            servers: servers.map(function (server) {
                return {
                    name: server.name,
                    enabled: server.enabled,
                    health: server.health,
                    stale: server.stale,
                    tools_active: server.tools_active,
                    tools_count: server.tools_count,
                    last_checked: server.last_checked
                };
            }),
            error: this._state.error || "",
            unavailable: this._state.unavailable || ""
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
        return String(str)
            .replace(/&/g, "&amp;")
            .replace(/</g, "&lt;")
            .replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;")
            .replace(/'/g, "&#39;");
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
