"use strict";
/* Desktop terminal connection lifecycle (#3491), split from the tab/search UI.
 * #4465 — a project-scoped terminal resolves one exact project + environment
 * and never falls back to another project, the agent workspace, or another
 * environment. Standalone (context-free) terminals keep the workspace VM. */
(function (window) {
    if (window.GBTerminalSession) return;
    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }
    function logError(err, where) {
        if (window.gbLogError) window.gbLogError(err, where);
        else console.error(where, err);
    }
    function canonicalEnv(value) {
        var env = String(value == null ? "" : value).trim().toLowerCase();
        return env === "dev" ? "development" : env === "prod" ? "production" : env;
    }
    function normalizeEnv(value) { return canonicalEnv(value) || "development"; }
    function parseQuery() {
        var out = {};
        var search = "";
        try {
            search = window.location && window.location.search ? String(window.location.search) : "";
        } catch (e) {
            return out;
        }
        if (!search) return out;
        search.replace(/^\?/, "").split("&").forEach(function (pair) {
            if (!pair) return;
            var index = pair.indexOf("=");
            var key = index === -1 ? pair : pair.slice(0, index);
            var value = index === -1 ? "" : pair.slice(index + 1);
            try {
                key = decodeURIComponent(key.replace(/\+/g, " "));
                value = decodeURIComponent(value.replace(/\+/g, " "));
            } catch (e) {
                return;
            }
            if (key) out[key] = value;
        });
        return out;
    }
    function contextFromParams(params) {
        params = params || {};
        var query = parseQuery();
        var rawProject =
            params.project != null ? params.project :
            params.projectId != null ? params.projectId :
            params.project_id != null ? params.project_id :
            query.project != null ? query.project :
            query.projectId != null ? query.projectId : query.project_id;
        var project = rawProject == null ? "" : String(rawProject).trim();
        if (!project) return null;
        var rawEnv =
            params.environment != null ? params.environment :
            params.env != null ? params.env :
            query.environment != null ? query.environment : query.env;
        return { project: project, env: normalizeEnv(rawEnv) };
    }
    function contextKey(context) {
        return context && context.project ? String(context.project) + "\u0000" + normalizeEnv(context.env) : "";
    }
    function sameContext(a, b) { return contextKey(a) === contextKey(b); }
    function currentContext(app) {
        var live = contextFromParams(window.__gbAppParams__ || {});
        if (app && Object.prototype.hasOwnProperty.call(app, "terminalContext")) {
            var bound = app.terminalContext || null;
            if (bound && live && !sameContext(live, bound)) return live;
            return bound;
        }
        return live;
    }
    function resultFor(context, state, container, vm) {
        return { context: context, state: state, container: container || null, vm: vm || null, ok: state === "running" && !!container };
    }
    function matchesContext(vm, context) {
        if (!vm) return false;
        if (canonicalEnv(vm.env) !== context.env) return false;
        if (vm.project_id != null && String(vm.project_id) !== String(context.project)) return false;
        return true;
    }
    function isRunningVm(vm) {
        return String((vm && vm.status) || "").toLowerCase() === "running" &&
            !!(vm.container_name && String(vm.container_name).trim());
    }
    function contextFailureMessage(result) {
        var context = (result && result.context) || {};
        var params = {
            env: context.env || "development",
            status: (result && result.vm && result.vm.status) || "unknown"
        };
        switch (result && result.state) {
            case "failed":
                return t("terminal-context-vm-failed",
                    "The {env} VM for this project failed to start. Use Run to retry it, then reopen the terminal.",
                    params);
            case "stopped":
                return t("terminal-context-vm-stopped",
                    "The {env} VM for this project is stopped. Use Run to start it, then reopen the terminal.",
                    params);
            case "not_running":
                return t("terminal-context-vm-not-running",
                    "The {env} VM for this project is not running ({status}). Use Run to start it, then reopen the terminal.",
                    params);
            case "missing":
                return t("terminal-context-no-vm",
                    "No {env} VM exists for this project. Use Run to start it, then reopen the terminal.",
                    params);
            case "forbidden":
                return t("terminal-context-forbidden",
                    "You do not have access to this project's {env} VM.",
                    params);
            default:
                return t("terminal-context-lookup-failed",
                    "Could not verify this project's {env} VM. Use Run to start it, or try again.",
                    params);
        }
    }
    function capabilityMessage() {
        var cfg = window.productConfig;
        if (cfg && cfg.terminal_available === false) {
            return t("terminal-unavailable-agent-vm", "Terminal requires the agent VM, which is not available in this build.");
        }
        return "";
    }
    function errorMessage(data, status, context) {
        var code = (data && (data.error || data.code)) || "";
        var detail = data && (data.message || data.error);
        if (context && (code === "vm_not_found" || code === "vm_stopped" || code === "no_workspace_vm")) {
            return contextFailureMessage({
                context: context,
                state: code === "vm_stopped" ? "stopped" : "missing"
            });
        }
        var map = {
            agent_vm_unavailable: ["terminal-unavailable-agent-vm", "Terminal requires the agent VM, which is not available in this build."],
            no_workspace_vm: ["terminal-hint-no-workspace-vm", "No workspace VM is available for your account."],
            vm_not_found: ["terminal-hint-start-vm", "Send a message in chat to start your workspace VM, then reopen the terminal."],
            vm_stopped: ["terminal-hint-start-vm", "Send a message in chat to start your workspace VM, then reopen the terminal."],
            incus_unavailable: ["terminal-unavailable-incus", "Terminal needs Incus, but it is not available on this machine."],
            terminal_forbidden: ["terminal-unavailable-forbidden", "The terminal cannot access the workspace VM. Check the Incus permissions."],
            not_found: ["terminal-unavailable-build", "Terminal is not available in this build."]
        };
        if (map[code]) return t(map[code][0], map[code][1]);
        if (status === 404) return t("terminal-unavailable-build", "Terminal is not available in this build.");
        return detail || t("terminal-error-http", "Request failed ({status})", { status: status });
    }
    function authHeaders(json) {
        var headers = json ? { "Content-Type": "application/json" } : {};
        var security = window.GBSecurity;
        return security && typeof security.buildAuthHeaders === "function"
            ? security.buildAuthHeaders(headers) : headers;
    }
    async function resolveContext(context, options) {
        options = options || {};
        var isCurrent = typeof options.isCurrent === "function" ? options.isCurrent : function () { return true; };
        if (!context || !context.project) return resultFor(context, "missing", null, null);
        if (!isCurrent()) return resultFor(context, "stale", null, null);
        var response;
        try {
            var fetcher = typeof options.fetch === "function"
                ? options.fetch
                : (typeof window.fetch === "function" ? window.fetch.bind(window) : null);
            if (!fetcher) throw new Error("fetch unavailable");
            response = await fetcher("/api/vibe/projects/" + encodeURIComponent(context.project) + "/vms", {
                headers: authHeaders(false),
                credentials: "same-origin"
            });
        } catch (e) {
            logError(e, "terminal.resolveContext.fetch");
            if (!isCurrent()) return resultFor(context, "stale", null, null);
            return resultFor(context, "lookup_error", null, null);
        }
        if (!isCurrent()) return resultFor(context, "stale", null, null);
        var status = response && typeof response.status === "number" ? response.status : 200;
        var ok = !(response && (response.ok === false || status >= 400));
        var data = null;
        try {
            if (response && typeof response.json === "function") data = await response.json();
        } catch (e) {
            data = null;
        }
        if (!isCurrent()) return resultFor(context, "stale", null, null);
        if (!ok) {
            if (status === 401 || status === 403) return resultFor(context, "forbidden", null, null);
            return resultFor(context, "lookup_error", null, null);
        }
        if (!data || typeof data !== "object" || data.success === false) {
            return resultFor(context, "lookup_error", null, null);
        }
        var vms = data.vms || (data.data && data.data.vms) || [];
        if (!Array.isArray(vms)) return resultFor(context, "lookup_error", null, null);
        var matching = vms.filter(function (vm) { return matchesContext(vm, context); });
        var running = matching.find(isRunningVm);
        if (running) return resultFor(context, "running", String(running.container_name).trim(), running);
        if (!matching.length) return resultFor(context, "missing", null, null);
        var failed = matching.find(function (vm) {
            return String(vm.status || "").toLowerCase() === "failed";
        });
        if (failed) return resultFor(context, "failed", null, failed);
        var stopped = matching.find(function (vm) {
            return String(vm.status || "").toLowerCase() === "stopped";
        });
        if (stopped) return resultFor(context, "stopped", null, stopped);
        return resultFor(context, "not_running", null, matching[0]);
    }
    async function resolveUserVm() {
        async function api(url) {
            var response = await fetch(url, { headers: authHeaders(false) });
            return response.ok ? response.json() : null;
        }
        var projects = await api("/api/vibe/projects");
        var list = (projects && projects.projects) || [];
        var vms = [];
        for (var i = 0; i < list.length && i < 20; i++) {
            if (!list[i] || !list[i].id) continue;
            var data = await api("/api/vibe/projects/" + encodeURIComponent(list[i].id) + "/vms");
            ((data && data.vms) || []).forEach(function (vm) {
                if (vm && vm.container_name) vms.push(vm);
            });
        }
        if (!vms.length) return null;
        var running = vms.filter(function (vm) { return String(vm.status || "").indexOf("run") !== -1; });
        var preferred = running.find(function (vm) {
            return String(vm.env || "").indexOf("development") !== -1;
        }) || running[0] || vms[0];
        return preferred.container_name;
    }
    async function resolveAgentVm() {
        var response = await fetch("/api/agent/vm/status", { headers: authHeaders(false) });
        if (!response.ok) return null;
        var data = await response.json();
        return data && data.has_vm && data.vm_name ? data.vm_name : null;
    }
    async function resolveStandaloneContainer(app) {
        if (app.container) return app.container;
        var agentVm = await resolveAgentVm();
        app.container = agentVm || (await resolveUserVm());
        return app.container;
    }
    async function createSession(app, tab, container, generation, context) {
        if (tab.disposed || app.disposed) return;
        if (context && !sameContext(currentContext(app), context)) {
            if (generation === tab.generation) connect(app, tab);
            return;
        }
        tab.term.write("\x1b[36m" + t("terminal-connecting-to", "Connecting to VM {vm}…", { vm: container }) + "\x1b[0m\r\n");
        var response = await fetch("/api/terminal/create", {
            method: "POST",
            headers: authHeaders(true),
            body: JSON.stringify({ container: container })
        });
        var text = await response.text();
        var data = {};
        try { data = text ? JSON.parse(text) : {}; } catch (e) { data = { error: text }; }
        if (generation !== tab.generation || tab.disposed || app.disposed) return;
        if (context && !sameContext(currentContext(app), context)) {
            connect(app, tab);
            return;
        }
        if (!response.ok || !data || !data.id) {
            tab.state = "error";
            tab.term.write("\r\n\x1b[31m" + t("terminal-session-failed", "Terminal session failed — {error}", {
                error: errorMessage(data, response.status, context)
            }) + "\x1b[0m\r\n");
            app.renderTabs();
            app.updateToolbar();
            return;
        }
        tab.sessionId = data.id;
        tab.containerName = container;
        var protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
        var url = protocol + "//" + window.location.host + "/api/terminal/ws?id=" +
            encodeURIComponent(data.id) + "&capability=" + encodeURIComponent(data.capability || "");
        var ws = new WebSocket(url);
        tab.ws = ws;
        ws.onopen = function () {
            if (generation !== tab.generation || tab.disposed || app.disposed) return;
            tab.state = "connected";
            tab.attempts = 0;
            tab.term.options.disableStdin = false;
            tab.term.write("\x1b[32m" + t("terminal-connected-to", "Connected to VM terminal ({vm})", { vm: container }) + "\x1b[0m\r\n\r\n");
            app.renderTabs();
            app.updateToolbar();
            if (tab === app.activeTab()) tab.term.focus();
        };
        ws.onmessage = function (event) {
            if (generation !== tab.generation || tab.disposed || app.disposed) return;
            try {
                var message = JSON.parse(event.data);
                if (message.type === "connected") {
                    tab.term.write("\x1b[33m" + t("terminal-container-line", "Container: {vm}", { vm: message.container || container }) + "\x1b[0m\r\n");
                } else if (message.type === "system") {
                    tab.term.write("\x1b[90m" + message.message + "\x1b[0m");
                } else if (message.type === "error") {
                    tab.term.write("\x1b[31m" + t("terminal-error-line", "Error: {message}", { message: message.message }) + "\x1b[0m\r\n");
                } else if (message.data != null) {
                    app.writeOutput(tab, message.data);
                }
            } catch (e) {
                app.writeOutput(tab, event.data);
            }
        };
        ws.onerror = function () {
            if (generation !== tab.generation || tab.disposed || app.disposed) return;
            tab.term.write("\x1b[31m" + t("terminal-connection-error", "Connection error.") + "\x1b[0m\r\n");
        };
        ws.onclose = function () {
            if (generation !== tab.generation || tab.intentional || tab.disposed || app.disposed) return;
            if (tab.attempts < 5) {
                tab.attempts += 1;
                tab.state = "connecting";
                tab.term.write("\x1b[33m" + t("terminal-reconnecting", "Connection closed. Reconnecting…") + "\x1b[0m\r\n");
                app.renderTabs();
                app.updateToolbar();
                tab.reconnectTimer = setTimeout(function () {
                    tab.reconnectTimer = null;
                    if (generation === tab.generation && !tab.disposed && !app.disposed) connect(app, tab);
                }, 2000 * tab.attempts);
            } else {
                tab.state = "disconnected";
                tab.term.options.disableStdin = true;
                tab.term.write("\x1b[33m" + t("terminal-disconnected", "Disconnected.") + "\x1b[0m\r\n");
                app.renderTabs();
                app.updateToolbar();
            }
        };
    }
    async function connect(app, tab) {
        if (tab.disposed || app.disposed) return;
        tab.generation += 1;
        var generation = tab.generation;
        if (tab.reconnectTimer) {
            clearTimeout(tab.reconnectTimer);
            tab.reconnectTimer = null;
        }
        if (tab.ws) {
            var previousSocket = tab.ws;
            tab.ws = null;
            try { previousSocket.close(); } catch (e) { logError(e, "terminal.close-previous"); }
        }
        tab.intentional = false;
        tab.sessionId = null;
        tab.containerName = "";
        tab.state = "connecting";
        app.renderTabs();
        app.updateToolbar();
        var unavailable = capabilityMessage();
        if (unavailable) {
            tab.state = "unavailable";
            tab.term.write("\r\n\x1b[31m" + unavailable + "\x1b[0m\r\n");
            app.renderTabs();
            app.updateToolbar();
            return;
        }
        tab.term.write("\x1b[36m" + t("terminal-resolving-vm", "Resolving your workspace VM…") + "\x1b[0m\r\n");
        if (app && window.GBTerminalTabs === app && !Object.prototype.hasOwnProperty.call(app, "terminalContext")) {
            app.terminalContext = contextFromParams(window.__gbAppParams__ || {});
        }
        var snapshot = currentContext(app);
        try {
            if (snapshot) {
                var result = await resolveContext(snapshot, {
                    isCurrent: function () {
                        return generation === tab.generation && !tab.disposed && !app.disposed && sameContext(currentContext(app), snapshot);
                    }
                });
                if (generation !== tab.generation || tab.disposed || app.disposed) return;
                if (result.state === "stale" || !sameContext(currentContext(app), snapshot)) {
                    connect(app, tab);
                    return;
                }
                if (!result.ok) {
                    tab.state = "unavailable";
                    tab.term.write("\r\n\x1b[31m" + contextFailureMessage(result) + "\x1b[0m\r\n");
                    app.renderTabs();
                    app.updateToolbar();
                    return;
                }
                await createSession(app, tab, result.container, generation, snapshot);
                return;
            }
            var container = await resolveStandaloneContainer(app);
            if (generation !== tab.generation || tab.disposed || app.disposed) return;
            if (currentContext(app)) {
                connect(app, tab);
                return;
            }
            if (!container) {
                tab.state = "unavailable";
                tab.term.write("\r\n\x1b[31m" + t("terminal-no-vm", "No workspace VM") + "\x1b[0m\r\n");
                tab.term.write("\x1b[33m" + t("terminal-hint-start-vm", "Send a message in chat to start your workspace VM, then reopen the terminal.") + "\x1b[0m\r\n");
                app.renderTabs();
                app.updateToolbar();
                return;
            }
            await createSession(app, tab, container, generation, null);
        } catch (e) {
            if (generation !== tab.generation || tab.disposed || app.disposed) return;
            tab.state = "error";
            tab.term.write("\r\n\x1b[31m" + (snapshot
                ? contextFailureMessage({ context: snapshot, state: "lookup_error" })
                : t("terminal-error-resolve-vm", "Could not resolve your VM. Please try again.")) + "\x1b[0m\r\n");
            logError(e, "terminal.connect");
            app.renderTabs();
            app.updateToolbar();
        }
    }
    function handleDeepLink(event) {
        var detail = event && event.detail;
        if (!detail || detail.appId !== "terminal") return;
        var app = window.GBTerminalTabs;
        if (!app || !Array.isArray(app.tabs)) return;
        var next = contextFromParams(detail.params || {});
        if (!next || sameContext(app.terminalContext, next)) return;
        app.terminalContext = next;
        app.container = null;
        app.tabs.forEach(function (tab) {
            if (tab && !tab.disposed) {
                tab.attempts = 0;
                tab.intentional = false;
                connect(app, tab);
            }
        });
    }
    if (window.document && typeof window.document.addEventListener === "function") {
        window.document.addEventListener("gb:deep-link", handleDeepLink);
    }
    window.GBTerminalContext = {
        fromParams: contextFromParams,
        current: currentContext,
        key: contextKey,
        same: sameContext,
        resolve: resolveContext,
        message: contextFailureMessage,
        normalizeEnv: normalizeEnv
    };
    window.GBTerminalSession = {
        connect: connect,
        resolveContext: resolveContext,
        contextFromParams: contextFromParams
    };
})(window);
