function vibeSafeStatus(status) {
    if (typeof setVibeStatus === "function") {
        setVibeStatus(status);
        return;
    }
    var dot = document.getElementById("vibeChatStatusDot");
    var badge = document.getElementById("vibeChatStatusBadge");
    if (dot) {
        dot.className =
            "as-status-dot " +
            (status === "connected" ? "green" : status === "connecting" ? "yellow" : "red");
    }
    if (badge) {
        badge.textContent =
            status === "connected"
                ? "ONLINE"
                : status === "connecting"
                ? "CONNECTING…"
                : "OFFLINE";
    }
}

function vibeSafeMsg(role, text) {
    if (typeof vibeAddMsg === "function") {
        return vibeAddMsg(role, text);
    }
    var box = document.getElementById("vibeRunnerLogList");
    if (!box) return null;
    var div = document.createElement("div");
    div.textContent = text;
    div.style.cssText =
        "align-self:center;background:rgba(132,214,105,0.12);color:var(--id-accent-text);padding:6px 12px;border-radius: var(--id-radius-sm);font-size: var(--id-text-xs);text-align:center;";
    box.appendChild(div);
    box.scrollTop = box.scrollHeight;
    return div;
}

function vibeSafeEsc(text) {
    if (typeof esc === "function") return esc(text);
    var d = document.createElement("div");
    d.textContent = text || "";
    return d.innerHTML;
}

function vibeSafeTaskNode(title, description, meta) {
    if (typeof addTaskNode === "function") addTaskNode(title, description, meta);
}

function vibeRouteEvent(eventData, raw) {
    vibeReplayStore(eventData);
    if (
        typeof window.VibeRun !== "undefined" &&
        window.VibeRun &&
        typeof window.VibeRun.onProgress === "function"
    ) {
        window.VibeRun.onProgress(eventData, raw);
    }
}

// #1448 — run progress is broadcast on an in-memory channel only, so a
// reload replays nothing. A localStorage ring buffer keeps the last events
// (10-minute freshness window) and they are replayed on the next WS connect.
var VIBE_REPLAY_KEY = "gb-vibe-ws-replay";
var VIBE_REPLAY_MAX = 60;
var VIBE_REPLAY_WINDOW_MS = 10 * 60 * 1000;

function vibeReplayStore(eventData) {
    try {
        var buf = gbStoreGet(VIBE_REPLAY_KEY, []);
        if (!Array.isArray(buf)) buf = [];
        buf.push({ at: Date.now(), event: eventData });
        if (buf.length > VIBE_REPLAY_MAX) buf = buf.slice(buf.length - VIBE_REPLAY_MAX);
        localStorage.setItem(VIBE_REPLAY_KEY, JSON.stringify(buf));
    } catch (e) { window.gbLogError ? gbLogError(e, "vibeReplayStore") : console.error("vibeReplayStore", e); }
}

function vibeReplayBuffered() {
    var buf = [];
    try {
        buf = gbStoreGet(VIBE_REPLAY_KEY, []);
    } catch (e) {
        return;
    }
    if (!Array.isArray(buf)) return;
    var cutoff = Date.now() - VIBE_REPLAY_WINDOW_MS;
    buf.forEach(function (item) {
        if (item && item.at >= cutoff && item.event) vibeRouteEvent(item.event, null);
    });
}

function connectVibeWs() {
    vibeSafeStatus("connecting");

    var botName = window.__INITIAL_BOT_NAME__ || "default";

    // A private bot answers the WS upgrade with 401 and the browser hides that
    // response, leaving only an unexplained offline badge. Probe the public
    // flag once: an anonymous visitor gets an explicit "sign in" state.
    if (!connectVibeWs.accessChecked) {
        connectVibeWs.accessChecked = true;
        fetch("/api/bot/public?bot_name=" + encodeURIComponent(botName), {
            credentials: "same-origin",
        })
            .then(function (r) { return r.ok ? r.json() : {}; })
            .then(function (info) {
                var isPublic =
                    info.is_public === true || String(info.is_public) === "true";
                var token =
                    window.GBSecurity && typeof GBSecurity.getToken === "function"
                        ? GBSecurity.getToken()
                        : null;
                if (!isPublic && !token) {
                    vibeSafeStatus("auth-required");
                    if (window.GBAlerts) {
                        GBAlerts.warning(
                            "Vibe",
                            "This bot is private — sign in to connect the assistant.",
                        );
                    }
                    console.warn(
                        "[Vibe] bot '" + botName + "' is private; WebSocket not attempted",
                    );
                    return;
                }
                connectVibeWs();
            })
            .catch(function () { connectVibeWs(); });
        return;
    }

    vibeAuthFetch("/api/auth?bot_name=" + encodeURIComponent(botName))
        .then(function (r) {
            return r.json();
        })
        .then(function (auth) {
            vibeUserId = auth.user_id;
            vibeSessionId = auth.session_id;
            vibeBotId = auth.bot_id || "default";
            vibeBotName = botName;

            var proto =
                location.protocol === "https:" ? "wss://" : "ws://";
            var url =
                proto +
                location.host +
                "/ws?session_id=" +
                vibeSessionId +
                "&user_id=" +
                vibeUserId +
                "&bot_name=" +
                vibeBotName;
            vibeWs = new WebSocket(url);

            vibeWs.onopen = function () {
                vibeSafeStatus("connected");
                // #1448 — replay recent run progress so a reload shows where
                // the run left off instead of a blank Run Dock.
                vibeReplayBuffered();
            };

            vibeWs.onmessage = function (event) {
                try {
                    var data = JSON.parse(event.data);
                    if (data.type === "connected") return;
                    if (data.event) {
                        vibeRouteEvent(data.event, data);
                        return;
                    }

                    if (data.type === "thought_process") {
                        // Agent reasoning is no longer mirrored into the Run
                        // Dock — conversations live in the Chat window only.
                        return;
                    }
                    if (data.type === "terminal_output") {
                        // Terminal output belongs to the project Terminal app,
                        // not the Run Dock runner log.
                        return;
                    }
                    if (data.type === "step_progress") {
                        // Progress now lives in the Run Dock; the removed
                        // fake agent card has no progress bar to update.
                        return;
                    }

                    if (data.message_type === 2) {
                        // #1271 — chat responses are NOT shown in the Run Dock:
                        // the runner log displays run events only and
                        // conversation happens in the Chat window. The bot
                        // reply still streams into the hidden #vibeChatMirror
                        // so internal consumers (canvas LLM architecture
                        // parsing) can read it without a chat window inside
                        // the run dock.
                        if (data.is_complete) {
                            if (vibeStreaming) {
                                if (typeof vibeFinalizeStream === "function") {
                                    vibeFinalizeStream();
                                } else {
                                    vibeStreaming = false;
                                }
                            } else if (data.content && data.content.trim()) {
                                vibeSafeMsg("bot", data.content);
                            }
                            vibeStreaming = false;
                        } else {
                            if (!vibeStreaming) {
                                vibeStreaming = true;
                                if (typeof vibeAddStreamStart === "function") {
                                    vibeAddStreamStart();
                                }
                                if (typeof vibeUpdateStream === "function") {
                                    vibeUpdateStream(data.content || "");
                                }
                            } else if (typeof vibeUpdateStream === "function") {
                                vibeUpdateStream(data.content || "");
                            }
                        }
                    }
                } catch (e) {
                    console.error("Vibe WS parse error:", e);
                }
            };

            vibeWs.onclose = function () {
                vibeSafeStatus("disconnected");
            };
            vibeWs.onerror = function () {
                vibeSafeStatus("disconnected");
            };
        })
        .catch(function () {
            /* Silent: toolbar mode has no chat client portion to show the
               "could not connect" banner in — status dot only. */
            vibeSafeStatus("disconnected");
        });
}

function vibeSendWs(content) {
    if (vibeWs && vibeWs.readyState === WebSocket.OPEN) {
        vibeWs.send(
            JSON.stringify({
                bot_id: vibeBotId,
                user_id: vibeUserId,
                session_id: vibeSessionId,
                channel: "web",
                content: content,
                message_type: 1,
                timestamp: new Date().toISOString(),
            }),
        );
    }
}

function connectTaskProgressWs(taskId) {
    var proto = location.protocol === "https:" ? "wss://" : "ws://";
    // The progress stream authenticates the subscriber (GHSA-cgrm).
    var gbToken =
        window.localStorage.getItem("gb-access-token") ||
        window.sessionStorage.getItem("gb-access-token") ||
        "";
    var gbAuth = gbToken ? "?access_token=" + encodeURIComponent(gbToken) : "";
    var url =
        proto +
        location.host +
        "/ws/task-progress" +
        (taskId ? "/" + taskId : "") +
        gbAuth;
    if (taskProgressWs) {
        try {
            taskProgressWs.close();
        } catch (ignore) { window.gbLogError ? gbLogError(ignore, "connectTaskProgressWs") : console.error("connectTaskProgressWs", ignore); }
    }
    taskProgressWs = new WebSocket(url);

    taskProgressWs.onmessage = function (event) {
        try {
            var data = JSON.parse(event.data);
            if (data.type === "connected") return;
            if (data.event) {
                vibeRouteEvent(data.event, data);
                return;
            }

            if (
                data.event_type === "agent_thought" ||
                data.step === "agent_thought"
            ) {
                var agentLabel = (data.details || "vibe_1").replace(
                    "vibe_",
                    "Vibe #",
                );
                vibeSafeMsg(
                    "system",
                    "💭 " +
                        agentLabel +
                        ": " +
                        vibeSafeEsc(data.text || data.message || ""),
                );
                return;
            }

            if (
                data.event_type === "task_node" ||
                data.step === "task_node"
            ) {
                try {
                    var nodeInfo =
                        typeof data.details === "string"
                            ? JSON.parse(data.details)
                            : data.details;
                    if (nodeInfo) {
                        vibeSafeTaskNode(
                            nodeInfo.title || data.message || "Task",
                            nodeInfo.description || "",
                            {
                                status: nodeInfo.status || "Planning",
                                estimated_files:
                                    nodeInfo.estimated_files,
                                estimated_time:
                                    nodeInfo.estimated_time,
                                estimated_tokens:
                                    nodeInfo.estimated_tokens,
                                fileList: nodeInfo.files || [],
                            },
                        );
                    }
                } catch (ignore) {
                    vibeSafeTaskNode(data.message || "Task", "", {
                        status: "Planning",
                    });
                }
                return;
            }

            if (
                data.event_type === "step_progress" ||
                data.step === "step_progress"
            ) {
                // Progress now lives in the Run Dock; the removed fake
                return;
            }

            if (
                data.event_type === "pipeline_complete" ||
                data.step === "pipeline_complete"
            ) {
                vibeSafeMsg(
                    "system",
                    "✅ Pipeline complete — all stages finished",
                );
                return;
            }

            if (data.event_type === "manifest_update") {
                return;
            }
        } catch (e) {
            console.error("Task progress parse error:", e);
        }
    };

    taskProgressWs.onerror = function () { };
    taskProgressWs.onclose = function () { };
}