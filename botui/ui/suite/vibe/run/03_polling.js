

    function startPolling() {
        if (window.GBAppLifecycle) GBAppLifecycle.begin("vibe");
        stopPolling();
        state.pollTimer = (window.GBAppLifecycle ? GBAppLifecycle.interval("vibe", loadAll, 1500) : setInterval(loadAll, 1500));
    }

    function stopPolling() {
        if (state.pollTimer) {
            clearInterval(state.pollTimer);
            state.pollTimer = null;
        }
    }

    function loadAll() {
        if (!state.runId) return;
        pollRun();
    }

    function syncExecOverlay() {
        var overlay = q("vibeExecOverlay");
        if (!overlay) return;
        var active = state.run && ["running", "pending"].indexOf(String(state.run.state)) !== -1;
        overlay.style.display = active ? "flex" : "none";
        overlay.classList.toggle("hidden", !active);
    }

    var announcedStalePreview = {};

    function syncRunPreviewStatus(run) {
        if (!run || ["completed", "failed", "cancelled"].indexOf(String(run.state)) === -1) return;
        var path = sandboxStatusPath(run.preview_url || run.url);
        if (!path) return;
        var key = String(run.run_id || state.runId || path);
        if (announcedStalePreview[key]) return;
        announcedStalePreview[key] = 1;
        api(path).then(function (data) {
            var reason = vibeStaleReason(data);
            if (!reason) return;
            var label = vibeStaleLabel(reason);
            setText("vibeRunOutcome", "\u26A0 " + label);
            uiMsg("\u26A0 " + label);
        }).catch(function (error) {
            window.gbLogError ? gbLogError(error, "syncRunPreviewStatus") : console.error("syncRunPreviewStatus", error);
        });
    }

    function eventKey(e, index) {
        if (e && e.event_id) return String(e.event_id);
        return [e && e.event_type, e && e.tool_name, e && e.timestamp, e && e.step, index].join("|");
    }

    function normalizeEvents(list) {
        var seen = {};
        var out = [];
        (Array.isArray(list) ? list : []).forEach(function (event, index) {
            if (!event || typeof event !== "object") return;
            var key = eventKey(event, index);
            if (seen[key]) return;
            seen[key] = true;
            out.push(event);
        });
        out.sort(function (a, b) {
            var ta = Date.parse(a.timestamp || "");
            var tb = Date.parse(b.timestamp || "");
            if (!isNaN(ta) && !isNaN(tb) && ta !== tb) return ta - tb;
            var sa = a.metadata && Number(a.metadata.pipeline_stage_sequence);
            var sb = b.metadata && Number(b.metadata.pipeline_stage_sequence);
            if (!isNaN(sa) && !isNaN(sb) && sa !== sb) return sa - sb;
            return 0;
        });
        return out;
    }

    function normalizeStageStatus(status) {
        var s = String(status || "").toLowerCase();
        if (s === "done" || s === "ok" || s === "success" || s === "completed") return "completed";
        if (s === "active" || s === "in_progress" || s === "running") return "running";
        if (s === "error" || s === "failed" || s === "fail") return "failed";
        if (s === "timed_out" || s === "timedout" || s === "timeout") return "timed_out";
        if (s === "skipped" || s === "skip") return "skipped";
        return s;
    }

    function isTerminalStageStatus(status) {
        return ["completed", "failed", "timed_out", "skipped", "no_tests"].indexOf(status) !== -1;
    }

    function mergeStageState(stageId, status, sequence, error, name) {
        if (!stageId) return;
        var normalized = normalizeStageStatus(status);
        if (!normalized) return;
        var existing = state.stageStates[stageId] || {};
        var existingSeq = typeof existing.sequence === "number" ? existing.sequence : -1;
        if (typeof sequence === "number" && sequence < existingSeq && !isTerminalStageStatus(normalized)) return;
        if (isTerminalStageStatus(existing.status) && !isTerminalStageStatus(normalized)) return;
        if (existing.status === normalized && existing.error === (error || "") &&
            existing.sequence === sequence) return;
        state.stageStates[stageId] = {
            status: normalized,
            sequence: typeof sequence === "number" ? sequence : existingSeq < 0 ? 0 : existingSeq,
            error: error || existing.error || "",
            name: name || existing.name || stageId
        };
        state.stageDone[stageId] = normalized === "completed";
        if (normalized === "running") state.stageActive = stageId;
        else if (state.stageActive === stageId) state.stageActive = null;
    }

    function parseLiveStageEvent(eventData) {
        if (!eventData) return null;
        var step = String(eventData.step || "");
        if (step.indexOf("pipeline:") !== 0) return null;
        var stageId = step.substring("pipeline:".length);
        if (stageId.indexOf(":") !== -1) stageId = stageId.split(":")[0];
        var message = String(eventData.message || "");
        var status = eventData.stage_status || "";
        var error = "";
        if (!status) {
            var tokens = message.split("·").map(function (part) { return part.trim(); });
            var match = tokens.find(function (part) {
                var candidate = normalizeStageStatus(part);
                return candidate === "running" || isTerminalStageStatus(candidate);
            });
            if (match) status = normalizeStageStatus(match);
            var errorIndex = tokens.findIndex(function (part) { return normalizeStageStatus(part) === "failed" || normalizeStageStatus(part) === "timed_out"; });
            if (errorIndex !== -1 && tokens.length > errorIndex + 3) error = tokens.slice(errorIndex + 3).join(" · ");
            if (status === "no_tests" && tokens.length > 7) error = tokens.slice(7).join(" · ");
        }
        return {
            stageId: eventData.stage_id || stageId,
            status: status,
            sequence: typeof eventData.sequence === "number" ? eventData.sequence : eventData.current_step,
            error: error,
            name: eventData.stage_name || ""
        };
    }

    function eventStageInfo(event) {
        if (!event) return null;
        var metadata = event.metadata || {};
        var stageId = metadata.pipeline_stage_id || "";
        if (!stageId && event.tool_name && String(event.tool_name).indexOf("pipeline/") === 0) {
            stageId = String(event.tool_name).substring("pipeline/".length);
        }
        if (!stageId) {
            var parsed = parseLiveStageEvent(event);
            if (parsed) return parsed;
            return null;
        }
        return {
            stageId: stageId,
            status: metadata.pipeline_stage_status || (event.event_type === "tool_call_completed" ? "completed" : "failed"),
            sequence: metadata.pipeline_stage_sequence != null ? Number(metadata.pipeline_stage_sequence) : undefined,
            error: metadata.pipeline_stage_error || event.error || "",
            name: metadata.pipeline_stage_name || ""
        };
    }

    function applyEventsToState(list) {
        var normalized = normalizeEvents(list);
        state.events = normalized;
        var toolEvents = [];
        normalized.forEach(function (event) {
            if (!event) return;
            var info = eventStageInfo(event);
            if (info && info.stageId) {
                mergeStageState(info.stageId, info.status, info.sequence, info.error, info.name);
                return;
            }
            if (event.tool_name === "llm/chat") return;
            var type = String(event.event_type || "");
            if (type === "tool_call_completed" || type === "tool_call_failed" || type === "tool_call_started") {
                toolEvents.push(event);
            }
        });
        var completed = toolEvents.filter(function (event) {
            return event.event_type === "tool_call_completed" || event.event_type === "tool_call_failed";
        });
        if (state.run) {
            if (completed.length > 0 || (state.run.tool_call_count === undefined && normalized.length)) {
                state.run.tool_call_count = completed.length;
                var last = toolEvents[toolEvents.length - 1];
                if (last) {
                    state.run.last_tool_name = last.tool_name || state.run.last_tool_name;
                }
            } else if (completed.length === 0 && typeof state.run.tool_call_count !== "number") {
                state.run.tool_call_count = 0;
            }
            var lastEvent = toolEvents[toolEvents.length - 1];
            if (lastEvent && lastEvent.event_type === "tool_call_started" && String(state.run.state) === "running") {
                state.currentOperation = lastEvent.tool_name || "";
                state.runWaitCondition = "";
            } else if (lastEvent && String(state.run.state) === "running") {
                state.currentOperation = "";
            }
        }
    }

    function pollRun() {
        var requestedRunId = String(state.runId || "");
        var requestedRevision = state.viewRevision;
        if (!requestedRunId) return;
        api("/api/vibe/run/" + requestedRunId).then(function (data) {
            if (!data || !data.run_id) return;
            if (String(data.run_id) !== requestedRunId) return;
            if (state.runId !== requestedRunId || state.viewRevision !== requestedRevision) {
                if (window.VibeRunArchive && typeof window.VibeRunArchive.record === "function") {
                    window.VibeRunArchive.record(data);
                }
                return;
            }
            var previousCount = state.run ? state.run.tool_call_count : undefined;
            var changed = !state.run || String(data.state) !== String(state.run.state) ||
                String(data.tool_call_count) !== String(previousCount) ||
                String(data.last_tool_name || "") !== String((state.run && state.run.last_tool_name) || "");
            state.run = data;
            if (!data.project_id || !activeProjectId() || String(data.project_id) === String(activeProjectId())) {
                renderRunCard();
            } else {
                // A response for another project must never overwrite the
                // selected project's card or counts.
                return;
            }
            syncExecOverlay();
            syncRunPreviewStatus(data);
            if (changed) {
                loadRuns();
                var staleReason = vibeStaleReason(data);
                if (staleReason) {
                    uiMsg("\u26A0 " + vibeStaleLabel(staleReason));
                    stopPolling();
                } else if (data.state === "completed") {
                    stopPolling();
                    var runProjectId = data.project_id;
                    var isDeploy = String(data.pipeline_mode || "").indexOf("deploy") !== -1;
                    if (runProjectId || data.project_name) {
                        showDoneDeeplink(data, isDeploy, requestedRunId);
                    }
                    if (isDeploy) {
                        if (runProjectId) {
                            openProdTab(data.project_name || "", runProjectId, requestedRunId);
                        }
                    } else {
                        announceRunFinished(data);
                    }
                } else if (data.state === "failed" || data.state === "cancelled") {
                    uiMsg("⛔ Run " + data.state + ".");
                    stopPolling();
                }
            }
            api("/api/vibe/metrics/" + requestedRunId).then(function (m) {
                if (state.runId !== requestedRunId || state.viewRevision !== requestedRevision) return;
                if (m && m.success && m.metrics) {
                    state.metrics = m.metrics;
                }
            });
            loadPipeline(requestedRunId, requestedRevision);
            api("/api/vibe/events/" + requestedRunId).then(function (ev) {
                if (state.runId !== requestedRunId || state.viewRevision !== requestedRevision) return;
                var list = null;
                if (ev && Array.isArray(ev.events)) list = ev.events;
                else if (Array.isArray(ev)) list = ev;
                if (!list) return;
                var beforeSignature = state.events.map(function (item) { return eventKey(item); }).join("|");
                var beforeCount = state.run ? state.run.tool_call_count : undefined;
                applyEventsToState(list);
                var afterSignature = state.events.map(function (item) { return eventKey(item); }).join("|");
                if (beforeSignature !== afterSignature) {
                    renderSources(requestedRunId, requestedRevision);
                    renderEventLog();
                }
                if (state.run && String(beforeCount) !== String(state.run.tool_call_count)) {
                    renderRunCard();
                    loadRuns();
                } else {
                    renderPipelineStrip();
                }
            }).catch(function () {
                // Polling the next tick retries; keep the last known snapshot.
            });
            if (state.runId && String(data.state) === "running") {
                var seen = q("vibeLastMilestone");
                if (seen && seen.textContent && isStaleMilestone(requestedRunId, seen.textContent)) {
                    seen.dataset.suppressed = "1";
                }
            }
        });
    }

    function renderEventLog() {
        var box = q("vibeRunnerLogList");
        if (!box) return;
        var events = normalizeEvents(state.events).slice(-40);
        if (!events.length) return;
        var signature = events.map(function (e, i) { return eventKey(e, i); }).join("|");
        if (box.dataset.eventsSignature === signature) return;
        box.dataset.eventsSignature = signature;
        var atBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 24;
        box.innerHTML = "";
        events.forEach(function (e) {
            var line = document.createElement("div");
            line.className = "vibe-runner-log-line";
            line.setAttribute("data-ev-id", e.event_id || "");
            var when = "";
            try { when = gbFormatTime(new Date(e.timestamp)); } catch (ignore) { when = ""; }
            var icon = "•";
            var label = String(e.event_type || "");
            var stageInfo = eventStageInfo(e);
            if (stageInfo && stageInfo.stageId) {
                var st = normalizeStageStatus(stageInfo.status);
                icon = st === "completed" ? "✅" : st === "failed" || st === "timed_out" ? "❌" : st === "skipped" || st === "no_tests" ? "↷" : "⚙️";
                var stageLabel = st === "no_tests" ? vibeT("vibe-run-no-tests", "No tests ran") : st || "running";
                label = "stage " + (stageInfo.name || stageInfo.stageId) + " · " + stageLabel;
                if (stageInfo.error) label += " — " + String(stageInfo.error).substring(0, 120);
            } else if (e.tool_name === "llm/chat") {
                icon = "🧠";
                label = "model call";
            } else if (label === "tool_call_started") { icon = "⚙️"; label = "running " + (e.tool_name || "tool"); }
            else if (label === "tool_call_completed") { icon = e.success === false ? "⚠️" : "✅"; label = (e.success === false ? "failed " : "done ") + (e.tool_name || "tool"); }
            else if (label === "tool_call_failed") { icon = "⚠️"; label = "failed " + (e.tool_name || "tool"); }
            else if (label === "run_started") { icon = "▶️"; label = "run started"; }
            else if (label === "run_completed") { icon = "🏁"; label = "run completed"; }
            else if (label === "run_failed") { icon = "❌"; label = "run failed"; }
            else if (label === "approval_requested") { icon = "⏸"; label = "approval requested"; }
            else if (label === "approval_granted") { icon = "🔓"; label = "approved"; }
            else if (label === "approval_denied") { icon = "🚫"; label = "denied"; }
            if (e.error && !(stageInfo && stageInfo.stageId)) label += " — " + String(e.error).substring(0, 120);
            line.innerHTML = '<span class="vibe-runner-log-ts">' + vibeRunEsc(when) + '</span> ' +
                '<span>' + icon + '</span> <span>' + vibeRunEsc(label) + '</span>';
            box.appendChild(line);
        });
        if (atBottom) box.scrollTop = box.scrollHeight;
    }

    function startTicker() {
        if (state.tickTimer) clearInterval(state.tickTimer);
        var tick = function () {
            if (!state.run || !state.run.created_at) return;
            var runState = String(state.run.state || "").toLowerCase();
            if (["completed", "failed", "cancelled"].indexOf(runState) !== -1) {
                freezeElapsed();
                return;
            }
            var start = new Date(state.run.created_at).getTime();
            if (isNaN(start)) return;
            var s = Math.max(0, Math.floor((Date.now() - start) / 1000));
            setText("vibeRunElapsed", s + "s");
        };
        state.tickTimer = window.GBAppLifecycle
            ? GBAppLifecycle.interval("vibe", tick, 1000)
            : setInterval(tick, 1000);
    }

    function stopTicker() {
        if (state.tickTimer) {
            clearInterval(state.tickTimer);
            state.tickTimer = null;
        }
    }

    function freezeElapsed() {
        stopTicker();
        if (!state.run || !state.run.created_at) return;
        var start = new Date(state.run.created_at).getTime();
        var end = state.run.completed_at ? new Date(state.run.completed_at).getTime() : NaN;
        if (isNaN(start)) return;
        if (isNaN(end)) end = Date.now();
        setText("vibeRunElapsed", Math.max(0, Math.floor((end - start) / 1000)) + "s");
    }
