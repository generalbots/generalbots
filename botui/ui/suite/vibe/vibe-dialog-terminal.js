(function () {
    "use strict";

    var D = window.VibeDialogs;
    var term = null;
    var fitAddon = null;
    var ws = null;
    var sessionId = null;
    var tornDown = false;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        text = text == null ? "" : String(text);
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function selectedProjectId() {
        return (typeof window.currentProjectId !== "undefined" && window.currentProjectId) ||
            (function () {
                try { return sessionStorage.getItem("gb-vibe-project-id") || ""; } catch (e) { return ""; }
            })() ||
            "";
    }

    function writeTerm(text) {
        if (term) {
            try { term.write(text); } catch (ignore) { window.gbLogError ? gbLogError(ignore, "writeTerm") : console.error("writeTerm", ignore); }
        }
    }

    function disposeTerminal() {
        tornDown = true;
        if (ws) {
            try { ws.close(); } catch (ignore) { window.gbLogError ? gbLogError(ignore, "disposeTerminal") : console.error("disposeTerminal", ignore); }
            ws = null;
        }
        var oldTerm = term;
        term = null;
        fitAddon = null;
        if (oldTerm) {
            try { oldTerm.dispose(); } catch (ignore) { window.gbLogError ? gbLogError(ignore, "disposeTerminal") : console.error("disposeTerminal", ignore); }
        }
    }

    function buildTerm(container) {
        disposeTerminal();
        tornDown = false;
        if (!window.Terminal) {
            container.innerHTML = '<div class="vibe-empty">xterm.js not loaded.</div>';
            return;
        }
        term = new window.Terminal({
            theme: {
                background: "#0b0e17",
                foreground: "#e2e8f0",
                cursor: "#4a6cf7",
                selectionBackground: "rgba(74, 108, 247, 0.4)",
                black: "#1e1e1e", red: "#ef4444", green: "#22c55e",
                yellow: "#eab308", blue: "#3b82f6", magenta: "#a855f7",
                cyan: "#06b6d4", white: "#f8fafc",
                brightBlack: "#64748b", brightRed: "#f87171",
                brightGreen: "#4ade80", brightYellow: "#facc15",
                brightBlue: "#60a5fa", brightMagenta: "#c084fc",
                brightCyan: "#22d3ee", brightWhite: "#ffffff",
            },
            fontFamily: '"Fira Code", Consolas, monospace',
            fontSize: 12,
            cursorBlink: true,
            scrollback: 10000,
        });
        if (window.FitAddon) {
            fitAddon = new window.FitAddon.FitAddon();
            term.loadAddon(fitAddon);
        }
        term.open(container);
        setTimeout(fit, 120);

        term.onData(function (data) {
            if (ws && ws.readyState === WebSocket.OPEN) ws.send(data);
        });
        term.onResize(function (dim) {
            if (ws && ws.readyState === WebSocket.OPEN) {
                ws.send("resize " + dim.cols + " " + dim.rows);
            }
        });
        connect();
    }

    function fit() {
        if (fitAddon) {
            try { fitAddon.fit(); } catch (ignore) { window.gbLogError ? gbLogError(ignore, "fit") : console.error("fit", ignore); }
        }
    }

    function resolveTarget() {
        var pid = selectedProjectId() || null;
        if (!pid) return Promise.resolve({ container: null, error: "No project selected — open a project first." });
        return D.api("/api/vibe/projects/" + encodeURIComponent(pid) + "/vms")
            .then(function (data) {
                if (selectedProjectId() !== String(pid)) return { container: null, stale: true };
                if (data && data.success === false) throw new Error(data.error || "VM lookup failed");
                var vms = (data && (data.vms || (data.success && data.data && data.data.vms))) || [];
                var dev = (Array.isArray(vms) ? vms : []).find(function (v) {
                    return String(v.env || "").trim().toLowerCase() === "development" &&
                        (v.project_id == null || String(v.project_id) === String(pid));
                });
                var params = { env: "development", status: (dev && dev.status) || "unknown" };
                if (dev && String(dev.status || "").toLowerCase() === "running" && dev.container_name) {
                    return { container: String(dev.container_name).trim() };
                }
                if (dev && String(dev.status || "").toLowerCase() === "failed") {
                    return { container: null, error: t("terminal-context-vm-failed",
                        "The {env} VM for this project failed to start. Use Run to retry it, then reopen the terminal.", params) };
                }
                if (dev && String(dev.status || "").toLowerCase() === "stopped") {
                    return { container: null, error: t("terminal-context-vm-stopped",
                        "The {env} VM for this project is stopped. Use Run to start it, then reopen the terminal.", params) };
                }
                var status = dev && String(dev.status || "").toLowerCase();
                if (status === "missing") {
                    return { container: null, error: t("terminal-context-no-vm",
                        "No {env} VM exists for this project. Use Run to start it, then reopen the terminal.", params) };
                }
                if (status === "unavailable") {
                    return { container: null, error: t("terminal-context-vm-unavailable",
                        "The {env} VM provider is unavailable. Use Run to recover it, then reopen the terminal.", params) };
                }
                if (status === "busy") {
                    return { container: null, error: t("terminal-context-vm-busy",
                        "A VM operation for this project is already in progress. Try again when it finishes.", params) };
                }
                if (dev) {
                    return { container: null, error: t("terminal-context-vm-not-running",
                        "The {env} VM for this project is not running ({status}). Use Run to start it, then reopen the terminal.", params) };
                }
                return { container: null, error: t("terminal-context-no-vm",
                    "No {env} VM exists for this project. Use Run to start it, then reopen the terminal.", params) };
            })
            .catch(function (error) {
                throw new Error("Could not resolve the project: " + (error && error.message ? error.message : error));
            });
    }

    function connect() {
        if (!term || tornDown) return;
        sessionId = "vibe-" + Date.now() + "-" + Math.random().toString(36).slice(2, 10);

        resolveTarget().then(function (target) {
            if (tornDown) return;
            if (target && target.stale) {
                connect();
                return null;
            }
            var createBody = {};
            if (target && target.container) {
                createBody.container = target.container;
            } else {
                writeTerm("\r\n\x1b[31m" + (target && target.error ? target.error : "No project VM available — start it first.") + "\x1b[0m\r\n");
                return null;
            }
            return D.api("/api/terminal/create", {
                method: "POST",
                body: createBody,
            });
        }).then(function (data) {
            if (!data) return;  
            if (!data.id) {
                throw new Error((data && data.error) || "The terminal backend did not create a session");
            }
            sessionId = data.id;
            var proto = location.protocol === "https:" ? "wss:" : "ws:";
            /* #3622 — `/api/terminal/ws` is a same-origin capability route: the
             * unguessable per-session `capability` is the credential and the
             * HttpOnly session cookie authenticates the handshake. A browser
             * socket sends cookies automatically, so the JWT never goes in the
             * URL. */
            var url = proto + "//" + location.host + "/api/terminal/ws?id=" +
                encodeURIComponent(sessionId) +
                "&capability=" + encodeURIComponent(data.capability || "");
            ws = new WebSocket(url);
            ws.onopen = function () {
                if (!term) return;
                writeTerm("\r\n\x1b[32mconnected — project WSL/Incus workspace\x1b[0m\r\n");
                if (term) term.focus();
            };
            ws.onmessage = function (ev) {
                if (!term) return;
                try {
                    var msg = JSON.parse(ev.data);
                    if (msg.type === "connected") {
                        writeTerm("\r\n\x1b[90m" + (msg.message || "") + "\x1b[0m\r\n");
                    } else if (msg.type === "system") {
                        writeTerm("\x1b[90m" + msg.message + "\x1b[0m");
                    } else if (msg.type === "error") {
                        writeTerm("\x1b[31m" + msg.message + "\x1b[0m\r\n");
                    } else if (msg.data != null) {
                        writeTerm(msg.data);
                    }
                } catch (e) {
                    writeTerm(ev.data);
                }
            };
            ws.onclose = function () {
                writeTerm("\r\n\x1b[33mdisconnected\x1b[0m\r\n");
            };
            ws.onerror = function () {
                writeTerm("\r\n\x1b[31mconnection error — retrying…\x1b[0m\r\n");
                setTimeout(function () {
                    if (!tornDown) connect();
                }, 3000);
            };
        }).catch(function (error) {
            writeTerm("\r\n\x1b[31mterminal unavailable: " + (error && error.message ? error.message : error) + "\x1b[0m\r\n");
        });
    }

    D.register("terminal", {
        build: function (body) {
            var wrap = D.el("div", "vibe-term-wrap");
            wrap.id = "vibeTermHost";
            body.appendChild(wrap);
            buildTerm(wrap);
            var resizeTimer = null;
            window.addEventListener("resize", function () {
                clearTimeout(resizeTimer);
                resizeTimer = setTimeout(fit, 150);
            });
        },
        teardown: function () {
            disposeTerminal();
        },
    });
})();
