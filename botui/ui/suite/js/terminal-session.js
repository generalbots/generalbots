"use strict";
/* Desktop terminal connection lifecycle (#3491), split from the tab/search UI. */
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

    function accessToken() {
        try {
            if (typeof window.getGBAccessToken === "function") {
                var token = window.getGBAccessToken();
                if (token) return token;
            }
        } catch (e) {
            logError(e, "terminal.token");
        }
        return localStorage.getItem("gb-access-token") ||
            sessionStorage.getItem("gb-access-token") ||
            localStorage.getItem("gb_token") ||
            sessionStorage.getItem("gb_token") || "";
    }

    function capabilityMessage() {
        var cfg = window.productConfig;
        if (cfg && cfg.terminal_available === false) {
            return t("terminal-unavailable-agent-vm", "Terminal requires the agent VM, which is not available in this build.");
        }
        return "";
    }

    function errorMessage(data, status) {
        var code = (data && (data.error || data.code)) || "";
        var detail = data && (data.message || data.error);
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
        var token = accessToken();
        if (token) headers.Authorization = "Bearer " + token;
        return headers;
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

    async function resolveContainer(app) {
        if (app.container) return app.container;
        var agentVm = await resolveAgentVm();
        app.container = agentVm || (await resolveUserVm());
        return app.container;
    }

    async function createSession(app, tab, container, generation) {
        tab.term.write("\x1b[36m" + t("terminal-connecting-to", "Connecting to VM {vm}…", { vm: container }) + "\x1b[0m\r\n");
        var response = await fetch("/api/terminal/create", {
            method: "POST",
            headers: authHeaders(true),
            body: JSON.stringify({ container: container })
        });
        var text = await response.text();
        var data = {};
        try { data = text ? JSON.parse(text) : {}; } catch (e) { data = { error: text }; }
        if (generation !== tab.generation) return;
        if (!response.ok || !data || !data.id) {
            tab.state = "error";
            tab.term.write("\r\n\x1b[31m" + t("terminal-session-failed", "Terminal session failed — {error}", {
                error: errorMessage(data, response.status)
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
            if (generation !== tab.generation) return;
            tab.state = "connected";
            tab.attempts = 0;
            tab.term.options.disableStdin = false;
            tab.term.write("\x1b[32m" + t("terminal-connected-to", "Connected to VM terminal ({vm})", { vm: container }) + "\x1b[0m\r\n\r\n");
            app.renderTabs();
            app.updateToolbar();
            if (tab === app.activeTab()) tab.term.focus();
        };
        ws.onmessage = function (event) {
            if (generation !== tab.generation) return;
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
            if (generation !== tab.generation) return;
            tab.term.write("\x1b[31m" + t("terminal-connection-error", "Connection error.") + "\x1b[0m\r\n");
        };
        ws.onclose = function () {
            if (generation !== tab.generation || tab.intentional) return;
            if (tab.attempts < 5) {
                tab.attempts += 1;
                tab.state = "connecting";
                tab.term.write("\x1b[33m" + t("terminal-reconnecting", "Connection closed. Reconnecting…") + "\x1b[0m\r\n");
                app.renderTabs();
                app.updateToolbar();
                tab.reconnectTimer = setTimeout(function () {
                    if (generation === tab.generation) createSession(app, tab, container, generation);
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
        tab.generation += 1;
        var generation = tab.generation;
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
        try {
            var container = await resolveContainer(app);
            if (generation !== tab.generation) return;
            if (!container) {
                tab.state = "unavailable";
                tab.term.write("\r\n\x1b[31m" + t("terminal-no-vm", "No workspace VM") + "\x1b[0m\r\n");
                tab.term.write("\x1b[33m" + t("terminal-hint-start-vm", "Send a message in chat to start your workspace VM, then reopen the terminal.") + "\x1b[0m\r\n");
                app.renderTabs();
                app.updateToolbar();
                return;
            }
            await createSession(app, tab, container, generation);
        } catch (e) {
            if (generation !== tab.generation) return;
            tab.state = "error";
            tab.term.write("\r\n\x1b[31m" + t("terminal-error-resolve-vm", "Could not resolve your VM. Please try again.") + "\x1b[0m\r\n");
            logError(e, "terminal.connect");
            app.renderTabs();
            app.updateToolbar();
        }
    }

    window.GBTerminalSession = { connect: connect };
})(window);
