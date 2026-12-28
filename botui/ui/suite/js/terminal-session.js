"use strict";
/* Desktop terminal connection lifecycle (#3491), split from the tab/search UI.
 * #4465 — project-scoped terminals resolve one exact project + environment.
 * #4461 — transport open is not shell-ready: readiness/exit/errors are
 * structured state frames; old sessions are released; retries stay bounded. */
(function (window) {
    if (window.GBTerminalSession) return;
    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) { text = text.split("{" + name + "}").join(String(params[name])); });
        return text;
    }
    function logError(err, where) {
        if (window.gbLogError) window.gbLogError(err, where);
        else console.error(where, err);
    }
    function canonicalEnv(value) { var env = String(value == null ? "" : value).trim().toLowerCase(); return env === "dev" ? "development" : env === "prod" ? "production" : env; }
    function normalizeEnv(value) { return canonicalEnv(value) || "development"; }
    function parseQuery() {
        var out = {};
        var search = "";
        try { search = window.location && window.location.search ? String(window.location.search) : ""; } catch (e) { return out; }
        if (!search) return out;
        search.replace(/^\?/, "").split("&").forEach(function (pair) {
            if (!pair) return;
            var index = pair.indexOf("=");
            var key = index === -1 ? pair : pair.slice(0, index), value = index === -1 ? "" : pair.slice(index + 1);
            try { key = decodeURIComponent(key.replace(/\+/g, " ")); value = decodeURIComponent(value.replace(/\+/g, " ")); } catch (e) { return; }
            if (key) out[key] = value;
        });
        return out;
    }
    function contextFromParams(params) {
        params = params || {};
        var query = parseQuery();
        var rawProject = params.project != null ? params.project : params.projectId != null ? params.projectId : params.project_id != null ? params.project_id : query.project != null ? query.project : query.projectId != null ? query.projectId : query.project_id;
        var project = rawProject == null ? "" : String(rawProject).trim();
        if (!project) return null;
        var rawEnv = params.environment != null ? params.environment : params.env != null ? params.env : query.environment != null ? query.environment : query.env;
        return { project: project, env: normalizeEnv(rawEnv) };
    }
    function contextKey(context) { return context && context.project ? String(context.project) + "\u0000" + normalizeEnv(context.env) : ""; }
    function sameContext(a, b) { return contextKey(a) === contextKey(b); }
    function currentContext(app) {
        var live = contextFromParams(window.__gbAppParams__ || {});
        if (!app || !Object.prototype.hasOwnProperty.call(app, "terminalContext")) return live;
        var bound = app.terminalContext || null;
        return bound && live && !sameContext(live, bound) ? live : bound;
    }
    function resultFor(context, state, container, vm) { return { context: context, state: state, container: container || null, vm: vm || null, ok: state === "running" && !!container }; }
    function matchesContext(vm, context) {
        if (!vm || canonicalEnv(vm.env) !== context.env) return false;
        // A scoped terminal must never fall back to an unscoped/global VM.
        return vm.project_id != null && String(vm.project_id) === String(context.project);
    }
    function isRunningVm(vm) { return String((vm && vm.status) || "").toLowerCase() === "running" && !!(vm.container_name && String(vm.container_name).trim()); }
    function contextFailureMessage(result) {
        var context = (result && result.context) || {};
        var params = { env: context.env || "development", status: (result && result.vm && result.vm.status) || "unknown" };
        switch (result && result.state) {
            case "failed": return t("terminal-context-vm-failed", "The {env} VM for this project failed to start. Use Run to retry it, then reopen the terminal.", params);
            case "stopped": return t("terminal-context-vm-stopped", "The {env} VM for this project is stopped. Use Run to start it, then reopen the terminal.", params);
            case "missing": return t("terminal-context-no-vm", "No {env} VM exists for this project. Use Run to start it, then reopen the terminal.", params);
            case "unavailable": return t("terminal-context-vm-unavailable", "The {env} VM provider is unavailable. Use Run to recover it, then reopen the terminal.", params);
            case "busy": return t("terminal-context-vm-busy", "A VM operation for this project is already in progress. Try again when it finishes.", params);
            case "not_running": return t("terminal-context-vm-not-running", "The {env} VM for this project is not running ({status}). Use Run to start it, then reopen the terminal.", params);
            case "forbidden": return t("terminal-context-forbidden", "You do not have access to this project's {env} VM.", params);
            default: return t("terminal-context-lookup-failed", "Could not verify this project's {env} VM. Use Run to start it, or try again.", params);
        }
    }
    function capabilityMessage() {
        var cfg = window.productConfig;
        if (window.GBTerminalAuth && typeof window.GBTerminalAuth.runtimeMessage === "function") return window.GBTerminalAuth.runtimeMessage();
        if (cfg && cfg.terminal_available === false) return t("terminal-unavailable-agent-vm", "Terminal requires the agent VM, which is not available in this build.");
        if (cfg && (cfg.agent_backend_unavailable || (cfg.agent_runtime_state && cfg.agent_runtime_state !== "ready" && cfg.agent_runtime_state !== "unsupported"))) {
            return t("terminal-runtime-unavailable", "Agent runtime unavailable: {reason}", { reason: cfg.agent_backend_unavailable || t("terminal-runtime-unavailable-generic", "Install Incus (DEPENDENCIES.sh) and reopen the terminal.") });
        }
        return "";
    }
    function errorMessage(data, status, context) {
        var code = (data && (data.error || data.code)) || "";
        var detail = data && (data.message || data.error);
        var contextStates = { vm_not_found: "missing", no_workspace_vm: "missing", vm_stopped: "stopped", vm_failed: "failed", vm_unavailable: "unavailable", vm_busy: "busy" };
        if (context && contextStates[code]) return contextFailureMessage({ context: context, state: contextStates[code], vm: { status: code.replace(/^vm_/, "") } });
        var map = {
            agent_runtime_unavailable: ["terminal-runtime-unavailable", "Agent runtime unavailable: {reason}"],
            agent_vm_unavailable: ["terminal-unavailable-agent-vm", "Terminal requires the agent VM, which is not available in this build."],
            no_workspace_vm: ["terminal-hint-no-workspace-vm", "No workspace VM is available for your account."],
            vm_not_found: ["terminal-hint-start-vm", "Send a message in chat to start your workspace VM, then reopen the terminal."],
            vm_stopped: ["terminal-hint-start-vm", "Send a message in chat to start your workspace VM, then reopen the terminal."],
            vm_busy: ["terminal-vm-busy", "A VM operation is already in progress. Try again when it finishes."],
            incus_unavailable: ["terminal-unavailable-incus", "Terminal needs Incus, but it is not available on this machine."],
            terminal_forbidden: ["terminal-unavailable-forbidden", "The terminal cannot access the workspace VM. Check the Incus permissions."],
            csrf_validation_failed: ["terminal-error-csrf", "Session security token expired. Reload the page and try again."],
            not_found: ["terminal-unavailable-build", "Terminal is not available in this build."]
        };
        if (map[code]) {
            var params = code === "agent_runtime_unavailable" ? { reason: detail || t("terminal-runtime-unavailable-generic", "Install Incus (DEPENDENCIES.sh) and reopen the terminal.") } : undefined;
            return t(map[code][0], map[code][1], params);
        }
        if (status === 401) return t("terminal-error-auth-required", "Sign in again to use the terminal.");
        if (status === 404) return t("terminal-unavailable-build", "Terminal is not available in this build.");
        return detail || t("terminal-error-http", "Request failed ({status})", { status: status });
    }
    function failureMessage(message) {
        message = message || {};
        var code = String(message.code || message.reason || message.error || "");
        var exitCode = typeof message.exit_code === "number" ? String(message.exit_code) : "?";
        if (code === "attach_failed") return t("terminal-shell-attach-failed", "Could not attach to the VM shell (exit code {code}). Use Run to start the VM, then choose Reconnect.", { code: exitCode });
        if (code === "process_exited" || code === "signal") return t("terminal-shell-exited", "The terminal shell exited (code {code}). Choose Reconnect to start a new shell.", { code: exitCode });
        if (code === "terminated") return t("terminal-disconnected-hint", "Disconnected. Input is disabled; choose Reconnect to start a new shell.");
        if (code === "vm_busy") return t("terminal-vm-busy", "A VM operation is already in progress. Try again when it finishes.");
        if (code === "vm_unavailable" || code === "vm_stopping") return t("terminal-vm-unavailable", "The workspace VM is unavailable. Use Run to start it, then choose Reconnect.");
        if (code === "vm_not_found" || code === "vm_stopped" || code === "no_workspace_vm") return t("terminal-hint-start-vm", "Send a message in chat to start your workspace VM, then reopen the terminal.");
        if (code === "terminal_forbidden") return t("terminal-unavailable-forbidden", "The terminal cannot access the workspace VM. Check the Incus permissions.");
        if (message.message || message.error) return t("terminal-error-line", "Error: {message}", { message: message.message || message.error });
        return t("terminal-connection-error", "Connection error.");
    }
    function authHeaders(json) {
        if (window.GBTerminalAuth && typeof window.GBTerminalAuth.headers === "function") return window.GBTerminalAuth.headers(!!json);
        var headers = json ? { "Content-Type": "application/json" } : {};
        if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") headers = window.GBSecurity.buildAuthHeaders(headers);
        var csrf = "";
        try {
            if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === "function") csrf = window.GBSecurity.getCsrfToken() || "";
            if (!csrf && typeof document !== "undefined") {
                var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
                if (match) csrf = decodeURIComponent(match[1]);
            }
        } catch (e) { csrf = ""; }
        if (csrf && !headers["X-CSRF-Token"]) headers["X-CSRF-Token"] = csrf;
        return headers;
    }
    function postTerminalCreate(body) {
        if (window.GBTerminalAuth && typeof window.GBTerminalAuth.postJson === "function") return window.GBTerminalAuth.postJson("/api/terminal/create", body);
        var send = typeof window.fetch === "function" ? window.fetch.bind(window) : fetch;
        var request = function () { return send("/api/terminal/create", { method: "POST", headers: authHeaders(true), credentials: "same-origin", body: JSON.stringify(body) }); };
        return request().then(function (response) {
            if (!response || response.status !== 403) return response;
            var clone = typeof response.clone === "function" ? response.clone() : response;
            return clone.json().catch(function () { return {}; }).then(function (data) {
                if (!data || data.error !== "csrf_validation_failed") return response;
                return send("/api/auth", { method: "GET", credentials: "same-origin", cache: "no-store" }).catch(function () { return null; }).then(request);
            });
        });
    }
    function isLive(generation, tab, app) { return generation === tab.generation && !tab.disposed && !app.disposed; }
    function releaseSessionId(id) {
        if (!id || typeof fetch !== "function") return;
        try {
            fetch("/api/terminal/kill", { method: "POST", headers: authHeaders(true), credentials: "same-origin", keepalive: true, body: JSON.stringify({ id: id }) }).catch(function (e) { logError(e, "terminal.release"); });
        } catch (e) { logError(e, "terminal.release"); }
    }
    function releaseTabSession(tab) {
        if (!tab) return;
        var id = tab.sessionId;
        tab.sessionId = null;
        if (id) releaseSessionId(id);
    }
    function endTab(tab, app, state, color, line) {
        tab.state = state; tab.intentional = true; tab.term.options.disableStdin = true; tab.preReady = [];
        releaseTabSession(tab);
        if (line) tab.term.write(color + line + "\x1b[0m\r\n");
        app.renderTabs(); app.updateToolbar();
    }
    function failTab(tab, app, state, line) {
        if (tab.failureShown) return;
        tab.failureShown = true;
        endTab(tab, app, state, "\x1b[31m", line);
    }
    function queueOutput(tab, app, text) {
        if (text == null) return;
        if (tab.state === "connected") { app.writeOutput(tab, text); return; }
        if (!Array.isArray(tab.preReady)) tab.preReady = [];
        tab.preReady.push(String(text));
        if (tab.preReady.length > 64) tab.preReady.shift();
    }
    async function resolveContext(context, options) {
        options = options || {};
        var isCurrent = typeof options.isCurrent === "function" ? options.isCurrent : function () { return true; };
        if (!context || !context.project) return resultFor(context, "missing", null, null);
        if (!isCurrent()) return resultFor(context, "stale", null, null);
        var response;
        try {
            var fetcher = typeof options.fetch === "function" ? options.fetch : (typeof window.fetch === "function" ? window.fetch.bind(window) : null);
            if (!fetcher) throw new Error("fetch unavailable");
            response = await fetcher("/api/vibe/projects/" + encodeURIComponent(context.project) + "/vms", {
                headers: authHeaders(false), credentials: "same-origin"
            });
        } catch (e) {
            logError(e, "terminal.resolveContext.fetch");
            return isCurrent() ? resultFor(context, "lookup_error", null, null) : resultFor(context, "stale", null, null);
        }
        if (!isCurrent()) return resultFor(context, "stale", null, null);
        var status = response && typeof response.status === "number" ? response.status : 200;
        var ok = !(response && (response.ok === false || status >= 400));
        var data = null;
        try { if (response && typeof response.json === "function") data = await response.json(); }
        catch (e) { data = null; }
        if (!isCurrent()) return resultFor(context, "stale", null, null);
        if (!ok) return status === 401 || status === 403 ? resultFor(context, "forbidden", null, null) : resultFor(context, "lookup_error", null, null);
        if (!data || typeof data !== "object" || data.success === false) return resultFor(context, "lookup_error", null, null);
        var vms = data.vms || (data.data && data.data.vms) || [];
        if (!Array.isArray(vms)) return resultFor(context, "lookup_error", null, null);
        var matching = vms.filter(function (vm) { return matchesContext(vm, context); });
        var running = matching.find(isRunningVm);
        if (running) return resultFor(context, "running", String(running.container_name).trim(), running);
        if (!matching.length) return resultFor(context, "missing", null, null);
        var failed = matching.find(function (vm) { return String(vm.status || "").toLowerCase() === "failed"; });
        if (failed) return resultFor(context, "failed", null, failed);
        var stopped = matching.find(function (vm) { return String(vm.status || "").toLowerCase() === "stopped"; });
        if (stopped) return resultFor(context, "stopped", null, stopped);
        var missing = matching.find(function (vm) { return String(vm.status || "").toLowerCase() === "missing"; });
        if (missing) return resultFor(context, "missing", null, missing);
        var unavailable = matching.find(function (vm) { return String(vm.status || "").toLowerCase() === "unavailable"; });
        if (unavailable) return resultFor(context, "unavailable", null, unavailable);
        var busy = matching.find(function (vm) { return String(vm.status || "").toLowerCase() === "busy"; });
        if (busy) return resultFor(context, "busy", null, busy);
        return resultFor(context, "not_running", null, matching[0]);
    }
    async function resolveUserVm() {
        async function api(url) { var response = await fetch(url, { headers: authHeaders(false) }); return response.ok ? response.json() : null; }
        var projects = await api("/api/vibe/projects");
        var list = (projects && projects.projects) || [];
        var vms = [];
        for (var i = 0; i < list.length && i < 20; i++) {
            if (!list[i] || !list[i].id) continue;
            var data = await api("/api/vibe/projects/" + encodeURIComponent(list[i].id) + "/vms");
            ((data && data.vms) || []).forEach(function (vm) { if (vm && vm.container_name) vms.push(vm); });
        }
        var running = vms.filter(function (vm) { return String(vm.status || "").toLowerCase() === "running"; });
        if (!running.length) return null;
        return (running.find(function (vm) { return String(vm.env || "").indexOf("development") !== -1; }) || running[0]).container_name;
    }
    async function resolveAgentVm() {
        var response = await fetch("/api/agent/vm/status", { headers: authHeaders(false) });
        if (!response.ok) return null;
        var data = await response.json();
        return data && data.has_vm && data.vm_name ? data.vm_name : null;
    }
    async function resolveStandaloneContainer() {
        var agentVm = await resolveAgentVm();
        return agentVm || (await resolveUserVm());
    }
    async function createSession(app, tab, container, generation, context) {
        if (!isLive(generation, tab, app)) return;
        if (context && !sameContext(currentContext(app), context)) {
            if (generation === tab.generation) return connect(app, tab);
            return;
        }
        tab.state = "connecting";
        tab.term.options.disableStdin = true;
        tab.term.write("\x1b[36m" + t("terminal-connecting-to", "Connecting to VM {vm}…", { vm: container }) + "\x1b[0m\r\n");
        var response = await postTerminalCreate({ container: container });
        var text = await response.text();
        var data = {};
        try { data = text ? JSON.parse(text) : {}; } catch (e) { data = { error: text }; }
        if (!isLive(generation, tab, app)) { if (data && data.id) releaseSessionId(data.id); return; }
        if (context && !sameContext(currentContext(app), context)) {
            if (data && data.id) releaseSessionId(data.id);
            return connect(app, tab);
        }
        if (!response.ok || !data || !data.id) {
            failTab(tab, app, "error", t("terminal-session-failed", "Terminal session failed — {error}", { error: errorMessage(data, response.status, context) }));
            return;
        }
        tab.sessionId = data.id;
        tab.containerName = container;
        tab.failureShown = false;
        tab.connectedShown = false;
        tab.preReady = [];
        var protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
        var url = protocol + "//" + window.location.host + "/api/terminal/ws?id=" +
            encodeURIComponent(data.id) + "&capability=" + encodeURIComponent(data.capability || "");
        var ws = new WebSocket(url);
        tab.ws = ws;
        ws.onopen = function () { if (!isLive(generation, tab, app)) return; };
        ws.onmessage = function (event) {
            if (!isLive(generation, tab, app)) return;
            var message;
            try { message = JSON.parse(event.data); } catch (e) { queueOutput(tab, app, event.data); return; }
            if (!message || typeof message !== "object") { queueOutput(tab, app, event.data); return; }
            if (message.type === "state" || message.type === "exit") {
                var stateName = message.type === "exit" ? "exited" : message.state;
                if (stateName === "ready") {
                    if (tab.failureShown) return;
                    // A ready shell establishes a fresh reconnect budget. Do
                    // not let earlier transient drops make a later session
                    // look permanently disconnected after only a few retries.
                    tab.attempts = 0;
                    tab.state = "connected";
                    tab.term.options.disableStdin = false;
                    if (!tab.connectedShown) {
                        tab.connectedShown = true;
                        var vm = message.container || tab.containerName || container;
                        tab.term.write("\x1b[32m" + t("terminal-connected-to", "Connected to VM terminal ({vm})", { vm: vm }) + "\x1b[0m\r\n\r\n");
                    }
                    if (tab.preReady && tab.preReady.length) {
                        tab.preReady.forEach(function (chunk) { app.writeOutput(tab, chunk); });
                        tab.preReady = [];
                    }
                    app.renderTabs();
                    app.updateToolbar();
                    if (tab === app.activeTab()) tab.term.focus();
                    return;
                }
                if (stateName === "exited") {
                    if (message.ok === true || message.exit_code === 0) {
                        tab.failureShown = true;
                        endTab(tab, app, "disconnected", "\x1b[33m", t("terminal-disconnected", "Disconnected."));
                        return;
                    }
                    var reason = message.reason || "process_exited";
                    failTab(tab, app, "error", failureMessage({
                        code: reason, reason: reason, exit_code: message.exit_code, message: message.message
                    }));
                    return;
                }
                if (stateName === "error" || stateName === "unavailable") {
                    var errCode = String(message.code || message.error || "error");
                    var unavailable = stateName === "unavailable" || errCode === "vm_unavailable" ||
                        errCode === "vm_stopping" || errCode === "vm_not_found" ||
                        errCode === "vm_stopped" || errCode === "no_workspace_vm";
                    failTab(tab, app, unavailable ? "unavailable" : "error", failureMessage(message));
                    return;
                }
            }
            if (message.type === "connected") {
                if (tab.failureShown) return;
                // A WebSocket/transport acknowledgement is not proof that the
                // shell process is alive.  Keep the tab in `connecting` until
                // the runtime emits the structured `state: ready` event.  In
                // particular, a missing VM can send `connected` and then
                // immediately fail with a structured unavailable-instance
                // event; enabling stdin here made the UI claim Connected
                // while no shell existed.
                tab.term.options.disableStdin = true;
                tab.term.write("\x1b[33m" + t("terminal-transport-connected", "Transport connected; waiting for the VM shell…") + "\x1b[0m\r\n");
                app.renderTabs();
                app.updateToolbar();
                return;
            }
            if (message.type === "system") {
                if (tab.state === "connected") tab.term.write("\x1b[90m" + message.message + "\x1b[0m");
                return;
            }
            if (message.type === "error") {
                var failureCode = String(message.code || message.error || "");
                failTab(tab, app, failureCode === "vm_unavailable" || failureCode === "vm_stopping" ? "unavailable" : "error",
                    failureMessage(message));
                return;
            }
            if (message.data != null) queueOutput(tab, app, message.data);
        };
        ws.onerror = function () {
            if (!isLive(generation, tab, app)) return;
            if (tab.state === "connected") tab.term.write("\x1b[31m" + t("terminal-connection-error", "Connection error.") + "\x1b[0m\r\n");
        };
        ws.onclose = function () {
            if (!isLive(generation, tab, app)) return;
            if (tab.ws === ws) tab.ws = null;
            if (tab.intentional || tab.failureShown || tab.state === "error" || tab.state === "unavailable" || tab.state === "disconnected") return;
            tab.term.options.disableStdin = true;
            if (tab.attempts < 5) {
                tab.attempts += 1;
                tab.state = "connecting";
                tab.term.write("\x1b[33m" + t("terminal-reconnecting", "Connection closed. Reconnecting…") + "\x1b[0m\r\n");
                app.renderTabs(); app.updateToolbar();
                tab.reconnectTimer = setTimeout(function () {
                    tab.reconnectTimer = null;
                    if (isLive(generation, tab, app) && !tab.intentional) connect(app, tab);
                }, 2000 * tab.attempts);
            } else {
                tab.failureShown = true;
                endTab(tab, app, "disconnected", "\x1b[33m", t("terminal-disconnected", "Disconnected."));
            }
        };
    }
    async function connect(app, tab) {
        if (tab.disposed || app.disposed) return;
        tab.generation += 1;
        var generation = tab.generation;
        if (tab.reconnectTimer) { clearTimeout(tab.reconnectTimer); tab.reconnectTimer = null; }
        if (tab.ws) {
            var previousSocket = tab.ws;
            tab.ws = null;
            previousSocket.onopen = previousSocket.onmessage = previousSocket.onerror = previousSocket.onclose = null;
            try { previousSocket.close(); } catch (e) { logError(e, "terminal.close-previous"); }
        }
        releaseTabSession(tab);
        tab.intentional = false; tab.failureShown = false; tab.connectedShown = false; tab.preReady = [];
        tab.containerName = ""; tab.state = "connecting"; tab.term.options.disableStdin = true;
        app.renderTabs(); app.updateToolbar();
        var unavailable = capabilityMessage();
        if (unavailable) { failTab(tab, app, "unavailable", unavailable); return; }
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
                if (result.state === "stale" || !sameContext(currentContext(app), snapshot)) return connect(app, tab);
                if (!result.ok) { failTab(tab, app, "unavailable", contextFailureMessage(result)); return; }
                await createSession(app, tab, result.container, generation, snapshot);
                return;
            }
            var container = await resolveStandaloneContainer();
            if (generation !== tab.generation || tab.disposed || app.disposed) return;
            if (currentContext(app)) return connect(app, tab);
            if (!container) {
                failTab(tab, app, "unavailable",
                    t("terminal-no-vm", "No workspace VM") + " — " +
                    t("terminal-hint-start-vm", "Send a message in chat to start your workspace VM, then reopen the terminal."));
                return;
            }
            await createSession(app, tab, container, generation, null);
        } catch (e) {
            if (generation !== tab.generation || tab.disposed || app.disposed) return;
            failTab(tab, app, "error", snapshot
                ? contextFailureMessage({ context: snapshot, state: "lookup_error" })
                : t("terminal-error-resolve-vm", "Could not resolve your VM. Please try again."));
            logError(e, "terminal.connect");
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
            if (tab && !tab.disposed) { tab.attempts = 0; tab.intentional = false; connect(app, tab); }
        });
    }
    if (window.document && typeof window.document.addEventListener === "function") window.document.addEventListener("gb:deep-link", handleDeepLink);
    window.GBTerminalContext = {
        fromParams: contextFromParams, current: currentContext, key: contextKey, same: sameContext,
        resolve: resolveContext, message: contextFailureMessage, normalizeEnv: normalizeEnv
    };
    window.GBTerminalSession = { connect: connect, release: releaseTabSession, resolveContext: resolveContext, contextFromParams: contextFromParams };
})(window);
