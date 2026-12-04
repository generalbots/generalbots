(function () {
    "use strict";

    var LAST_SEQ_PREFIX = "gb.run.last_seq.";
    var RT = (window.RunTimeline = window.RunTimeline || {});
    var S = (RT._state = {
        runs: Object.create(null),
        seenSeq: Object.create(null),
        activeRunId: null,
        restoring: false,
        pendingTakeover: Object.create(null),
        timer: null,
        logBuffer: [],
        flushScheduled: false,
    });

    function sessionKey() {
        var id = (window.ChatState && window.ChatState.currentSessionId) || "global";
        return String(id);
    }

    function reportTakeover(runId, state, surface) {
        var ws = window.ChatState && window.ChatState.ws;
        if (!ws || ws.readyState !== WebSocket.OPEN) return;
        ws.send(JSON.stringify({
            type: "run_takeover",
            bot_id: window.ChatState.currentBotId,
            user_id: window.ChatState.currentUserId,
            session_id: sessionKey(),
            run_id: runId,
            state: state,
            surface: surface || "terminal",
            timestamp: new Date().toISOString(),
        }));
    }

    function reportTakeoverState(state, surface) {
        if (!S.activeRunId) return;
        applyTakeover(S.activeRunId, state, surface || "terminal");
        reportTakeover(S.activeRunId, state, surface || "terminal");
    }

    document.addEventListener("keydown", function (event) {
        if (event.key !== "Escape" || !S.activeRunId) return;
        var target = event.target;
        if (target) {
            var tag = String(target.tagName || "").toLowerCase();
            if (tag === "input" || tag === "textarea" || tag === "select" || target.isContentEditable) return;
        }
        if (function () {
            var overlay = document.querySelector("dialog[open], .settings-mcp-preview-overlay");
            return Boolean(overlay);
        }()) return;
        var ws = window.ChatState && window.ChatState.ws;
        if (ws && ws.readyState === WebSocket.OPEN) {
            ws.send(JSON.stringify({ type: "run_cancel", session_id: sessionKey() }));
        }
    });

    function applyTakeover(runId, state, surface) {
        var entry = S.runs[runId];
        if (!entry || !entry.takeoverBar) return;
        if (state === "handed_back") {
            entry.takeoverBar.hidden = true;
            entry.takeoverBar.setAttribute("data-mode", "");
            if (entry.takeover) { entry.takeover.textContent = gbT("chat-take-over", "Take over"); }
            return;
        }
        entry.takeoverBar.hidden = false;
        entry.takeoverBar.setAttribute("data-mode", "active");
        if (entry.takeover) { entry.takeover.textContent = gbT("chat-you-control", "You control"); }
        var hint = entry.takeoverBar.querySelector(".run-takeover-hint");
        if (hint) {
            hint.textContent = (surface === "browser" ? "You control the browser. " : "You control the terminal. ") +
                "Hand input back when done — ESC interrupts the run.";
        }
    }

    function lastSeqKey() {
        return LAST_SEQ_PREFIX + sessionKey();
    }

    function readLastSeq() {
        try {
            return parseInt(localStorage.getItem(lastSeqKey()) || "0", 10) || 0;
        } catch (e) {
            return 0;
        }
    }

    function writeLastSeq(seq) {
        if (!seq) return;
        try {
            localStorage.setItem(lastSeqKey(), String(seq));
        } catch (e) {   }
    }

    function messagesRoot() {
        return document.getElementById("messages");
    }

    function elapsedLabel(startedAt) {
        var seconds = Math.max(0, (Date.now() - startedAt) / 1000);
        if (seconds < 60) return seconds.toFixed(1) + "s";
        var minutes = Math.floor(seconds / 60);
        return minutes + "m " + Math.round(seconds % 60) + "s";
    }

    function createCard(runId, data) {
        var root = messagesRoot();
        if (!root) return null;

        var card = document.createElement("section");
        card.className = "run-card running";
        card.setAttribute("data-run-id", runId);
        card.setAttribute("aria-label", gbT("chat-run-progress", "Run progress"));

        var head = document.createElement("header");
        head.className = "run-card-head";

        var dot = document.createElement("span");
        dot.className = "run-dot";
        dot.setAttribute("aria-hidden", "true");

        var title = document.createElement("span");
        title.className = "run-title";
        title.textContent = (data && data.title) || "Working…";

        var elapsed = document.createElement("span");
        elapsed.className = "run-elapsed";
        elapsed.textContent = "0.0s";

        var toggle = document.createElement("button");
        toggle.type = "button";
        toggle.className = "run-toggle";
        toggle.textContent = (typeof gbT === "function") ? gbT("chat-collapse", "Collapse") : "Collapse";
        toggle.setAttribute("aria-expanded", "true");

        var stop = document.createElement("button");
        stop.type = "button";
        stop.className = "run-stop";
        stop.textContent = gbT("chat-stop-button", "Stop");

        var takeover = document.createElement("button");
        takeover.type = "button";
        takeover.className = "run-toggle";
        takeover.textContent = gbT("chat-take-over", "Take over");
        takeover.hidden = true;

        head.appendChild(dot);
        head.appendChild(title);
        head.appendChild(elapsed);
        head.appendChild(toggle);
        head.appendChild(takeover);
        head.appendChild(stop);

        var body = document.createElement("div");
        body.className = "run-body";

        var summary = document.createElement("div");
        summary.className = "run-summary";
        summary.setAttribute("role", "status");
        summary.setAttribute("aria-live", "polite");
        summary.textContent = gbT("chat-starting", "Starting…");

        var takeoverBar = document.createElement("div");
        takeoverBar.className = "run-takeover";
        takeoverBar.hidden = true;

        var takeoverHint = document.createElement("span");
        takeoverHint.className = "run-takeover-hint";
        takeoverHint.textContent = gbT("chat-you-control-the-session-hand-input-back-when-don", "You control the session. Hand input back when done — ESC interrupts the run.");
        takeoverBar.appendChild(takeoverHint);

        var openTerminal = document.createElement("button");
        openTerminal.type = "button";
        openTerminal.className = "run-toggle";
        openTerminal.textContent = gbT("chat-terminal-window", "Terminal window");
        openTerminal.addEventListener("click", function () {
            if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
                window.WindowManager.openDeepLink("terminal", {});
            } else {
                window.open("/suite/desktop.html?app=terminal", "_blank", "noopener");
            }
        });
        takeoverBar.appendChild(openTerminal);

        var openBrowser = document.createElement("button");
        openBrowser.type = "button";
        openBrowser.className = "run-toggle";
        openBrowser.textContent = gbT("chat-browser-panel", "Browser panel");
        openBrowser.addEventListener("click", function () {
            if (window.GBBrowserUse) window.GBBrowserUse.show();
        });
        takeoverBar.appendChild(openBrowser);

        var handBack = document.createElement("button");
        handBack.type = "button";
        handBack.className = "run-toggle";
        handBack.textContent = gbT("chat-hand-back", "Hand back");
        handBack.addEventListener("click", function () {
            applyTakeover(runId, "handed_back", "terminal");
            reportTakeover(runId, "handed_back", "terminal");
        });
        takeoverBar.appendChild(handBack);

        takeover.addEventListener("click", function () {
            var surface = entry.surface || "terminal";
            applyTakeover(runId, "taken_over", surface);
            reportTakeover(runId, "taken_over", surface);
            if (surface === "browser") {
                if (window.GBBrowserUse) window.GBBrowserUse.show();
            } else if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
                window.WindowManager.openDeepLink("terminal", {});
            } else {
                window.open("/suite/desktop.html?app=terminal", "_blank", "noopener");
            }
        });

        var rows = document.createElement("div");
        rows.className = "run-rows";

        var log = document.createElement("pre");
        log.className = "run-log";
        log.setAttribute("role", "log");
        log.setAttribute("aria-live", "polite");
        log.hidden = true;

        body.appendChild(summary);
        body.appendChild(takeoverBar);
        body.appendChild(rows);
        body.appendChild(log);
        card.appendChild(head);
        card.appendChild(body);
        root.appendChild(card);

        var entry = {
            id: runId,
            card: card,
            title: title,
            elapsed: elapsed,
            summary: summary,
            rows: rows,
            log: log,
            toggle: toggle,
            stop: stop,
            takeover: takeover,
            takeoverBar: takeoverBar,
            steps: Object.create(null),
            tools: Object.create(null),
            startedAt: (data && Number(data.startedAt)) || Date.now(),
            terminal: false,
            logLines: 0,
            collapsed: false,
            restored: S.restoring,
        };

        toggle.addEventListener("click", function () {
            entry.collapsed = !entry.collapsed;
            card.classList.toggle("collapsed", entry.collapsed);
            var expandLabel = (typeof gbT === "function") ? gbT("chat-expand", "Expand") : "Expand";
            var collapseLabel = (typeof gbT === "function") ? gbT("chat-collapse", "Collapse") : "Collapse";
            toggle.textContent = entry.collapsed ? expandLabel : collapseLabel;
            toggle.setAttribute("aria-expanded", entry.collapsed ? "false" : "true");
        });

        stop.addEventListener("click", function () {
            var ws = window.ChatState && window.ChatState.ws;
            if (ws && ws.readyState === WebSocket.OPEN) {
                ws.send(JSON.stringify({
                    type: "run_cancel",
                    session_id: sessionKey(),
                }));
            }
            stop.disabled = true;
            stop.textContent = gbT("chat-stopping", "Stopping…");
        });

        S.runs[runId] = entry;
        S.activeRunId = runId;
        var pending = S.pendingTakeover[runId];
        if (pending) {
            applyTakeover(runId, pending.state, pending.surface);
            delete S.pendingTakeover[runId];
        }
        startTimer();
        try {
            window.dispatchEvent(new CustomEvent("gb-run-card-mounted", {
                detail: { run_id: runId, startedAt: entry.startedAt },
            }));
        } catch (e) {   }
        return entry;
    }

    function startTimer() {
        if (S.timer) return;
        S.timer = setInterval(function () {
            var any = false;
            Object.keys(S.runs).forEach(function (id) {
                var entry = S.runs[id];
                if (entry.terminal) return;
                any = true;
                entry.elapsed.textContent = elapsedLabel(entry.startedAt);
                entry.rows.querySelectorAll('.run-row[data-status="running"][data-started-at]').forEach(function (stepRow) {
                    var startedAt = Number(stepRow.getAttribute("data-started-at"));
                    if (!startedAt) return;
                    var seconds = Math.max(0, (Date.now() - startedAt) / 1000);
                    var text = elapsedLabel(startedAt);
                    if (seconds >= 15) text = "still working · " + text;
                    var meta = stepRow.querySelector(".run-row-meta");
                    if (meta) meta.textContent = text;
                });
            });
            if (!any && S.timer) {
                clearInterval(S.timer);
                S.timer = null;
            }
        }, 250);
    }

    RT._createCard = createCard;
    RT._applyTakeover = applyTakeover;
    RT._readLastSeq = readLastSeq;
    RT._writeLastSeq = writeLastSeq;
    RT._elapsedLabel = elapsedLabel;
    RT._sessionKey = sessionKey;
    RT.reportTakeoverState = reportTakeoverState;
})();
