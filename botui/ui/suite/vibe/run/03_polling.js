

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
        var active = typeof activeProjectRunGenerating === "function"
            ? activeProjectRunGenerating()
            : !!(state.run && ["running", "pending"].indexOf(String(state.run.state || "").toLowerCase()) !== -1);
        overlay.style.display = active ? "flex" : "none";
        overlay.classList.toggle("hidden", !active);
        overlay.setAttribute("aria-hidden", active ? "false" : "true");
    }

    var announcedStalePreview = {};

    function syncRunPreviewStatus(run) {
        if (!run || ["completed", "failed", "cancelled"].indexOf(String(run.state)) === -1) return;
        var path = sandboxStatusPath(run.preview_url || run.url);
        if (!path) return;
        var key = String(run.run_id || state.runId || path);
        if (announcedStalePreview[key]) return;
        announcedStalePreview[key] = 1;
        var requestedRunId = String(run.run_id || state.runId || "");
        var requestedProject = String(run.project_id || activeProjectId() || "");
        api(path).then(function (data) {
            if (String(state.runId || "") !== requestedRunId) return;
            if (requestedProject && String(activeProjectId() || "") !== requestedProject) return;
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
        return [
            e && e.run_id || "",
            e && e.event_type,
            e && e.tool_name,
            e && e.timestamp,
            e && e.step,
            e && e.error
        ].join("|");
    }

    function normalizeEvents(list) {
        var positions = {};
        var out = [];
        (Array.isArray(list) ? list : []).forEach(function (event, index) {
            if (!event || typeof event !== "object") return;
            var key = eventKey(event, index);
            if (Object.prototype.hasOwnProperty.call(positions, key)) {
                out[positions[key]] = event;
                return;
            }
            positions[key] = out.length;
            out.push(event);
        });
        var ordered = out.map(function (event, order) {
            return { event: event, order: order };
        });
        ordered.sort(function (a, b) {
            var ta = Date.parse(a.event.timestamp || "");
            var tb = Date.parse(b.event.timestamp || "");
            if (!isNaN(ta) && !isNaN(tb) && ta !== tb) return ta - tb;
            var sa = a.event.metadata && Number(a.event.metadata.pipeline_stage_sequence);
            var sb = b.event.metadata && Number(b.event.metadata.pipeline_stage_sequence);
            if (!isNaN(sa) && !isNaN(sb) && sa !== sb) return sa - sb;
            return a.order - b.order;
        });
        return ordered.map(function (entry) { return entry.event; });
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

    function mergeStageState(stageId, status, sequence, error, name, order) {
        if (!stageId) return;
        var normalized = normalizeStageStatus(status);
        if (!normalized) return;
        var existing = state.stageStates[stageId] || {};
        var existingSeq = typeof existing.sequence === "number" ? existing.sequence : -1;
        var incomingOrder = typeof order === "number" && !isNaN(order) ? order : undefined;
        var existingOrder = typeof existing.order === "number" && !isNaN(existing.order) ? existing.order : undefined;
        if (incomingOrder !== undefined && existingOrder !== undefined && incomingOrder < existingOrder) return;
        if (typeof sequence === "number" && sequence < existingSeq && !isTerminalStageStatus(normalized)) return;
        if (isTerminalStageStatus(existing.status) && !isTerminalStageStatus(normalized)) return;
        if (isTerminalStageStatus(existing.status) && isTerminalStageStatus(normalized) &&
            existing.status !== normalized &&
            !(incomingOrder !== undefined && existingOrder !== undefined && incomingOrder > existingOrder)) return;
        var nextError = error || existing.error || "";
        var nextName = name || existing.name || stageId;
        var nextSequence = typeof sequence === "number" ? sequence : existingSeq < 0 ? 0 : existingSeq;
        if (existing.status === normalized && existing.error === nextError &&
            existing.sequence === nextSequence && existing.name === nextName &&
            existing.order === incomingOrder) return;
        state.stageStates[stageId] = {
            status: normalized,
            sequence: nextSequence,
            error: nextError,
            name: nextName,
            order: incomingOrder !== undefined ? incomingOrder : existingOrder
        };
        state.stageDone[stageId] = normalized === "completed";
        if (normalized === "running") state.stageActive = stageId;
        else if (state.stageActive === stageId) state.stageActive = null;
    }

    function parseLiveStageEvent(eventData) {
        if (!eventData) return null;
        var step = String(eventData.step || "");
        var eventType = String(eventData.event_type || "");
        var structuredId = eventData.stage_id ? String(eventData.stage_id) : "";
        var hasStepPrefix = step.indexOf("pipeline:") === 0;
        if (!hasStepPrefix && eventType !== "pipeline_stage" && !structuredId) return null;
        var stageId = structuredId;
        if (!stageId && hasStepPrefix) stageId = step.substring("pipeline:".length);
        if (stageId.indexOf(":") !== -1) stageId = stageId.split(":")[0];
        var message = String(eventData.message || "");
        var status = eventData.stage_status ? normalizeStageStatus(eventData.stage_status) : "";
        var error = eventData.stage_error != null ? String(eventData.stage_error) : "";
        var name = eventData.stage_name ? String(eventData.stage_name) : "";
        var tokens = message.split("·").map(function (part) { return part.trim(); })
            .filter(function (part) { return part !== ""; });
        if (!status) {
            var match = tokens.find(function (part) {
                var candidate = normalizeStageStatus(part);
                return candidate === "running" || isTerminalStageStatus(candidate);
            });
            if (match) status = normalizeStageStatus(match);
        }
        if (!name && tokens.length > 2 && tokens[0] === stageId) name = tokens[2];
        if (!error && status && status !== "completed" && status !== "running") {
            var budgetIndex = tokens.findIndex(function (part) { return /budget left/i.test(part); });
            if (budgetIndex !== -1 && tokens.length > budgetIndex + 1) {
                error = tokens.slice(budgetIndex + 1).join(" · ");
            } else {
                var statusIndex = -1;
                tokens.forEach(function (part, index) {
                    if (normalizeStageStatus(part) === status) statusIndex = index;
                });
                if (status === "skipped" && statusIndex !== -1 && tokens.length > statusIndex + 1) {
                    error = tokens.slice(statusIndex + 1).join(" · ");
                }
            }
        }
        return {
            stageId: stageId,
            status: status,
            sequence: eventData.stage_sequence != null
                ? Number(eventData.stage_sequence)
                : (typeof eventData.sequence === "number" ? eventData.sequence : eventData.current_step),
            error: error,
            name: name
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

    function eventDisplaySignature(e, index) {
        var stage = eventStageInfo(e);
        return [
            eventKey(e, index),
            e && e.event_type || "",
            e && e.tool_name || "",
            e && e.success === false ? "0" : "1",
            e && e.error || "",
            e && e.timestamp || "",
            stage && stage.stageId
                ? [stage.stageId, stage.status || "", stage.name || "", stage.error || ""].join("~")
                : ""
        ].join("|");
    }

    function eventsDisplaySignature(list) {
        return (Array.isArray(list) ? list : []).map(eventDisplaySignature).join("||");
    }

    function eventWasSkipped(e) {
        var meta = (e && e.metadata) || {};
        return meta.outcome === "skipped" || meta.skipped === "true" || meta.skipped === true;
    }

    // Telemetry may be a bounded or delayed window. It proves a lower bound,
    // never a replacement for a larger count from the same run snapshot.
    function mergeObservedRunCount(run, key, observed) {
        if (!run || typeof observed !== "number" || !isFinite(observed) || observed <= 0) return;
        var current = run[key];
        run[key] = typeof current === "number" && isFinite(current) && current >= 0
            ? Math.max(current, observed) : observed;
    }

    var runSubcounts = ["failed_tool_call_count", "skipped_tool_call_count", "retried_tool_call_count"];

    function runCountsSignature(run) {
        return ["tool_call_count"].concat(runSubcounts).map(function (key) {
            return String(run && run[key]);
        }).join("|");
    }

    function applyEventsToState(list) {
        var activeRun = state.runId ? String(state.runId) : "";
        var normalized = normalizeEvents(list).filter(function (event) {
            if (!event) return false;
            if (activeRun) {
                var eventRun = event.run_id != null ? String(event.run_id) : "";
                // Older fixture events use the generic id "run". Drop events
                // with another id or no id so a previous run (or an unscoped
                // replay) can never change the active totals.
                if (eventRun !== activeRun && eventRun !== "run") return false;
            }
            return true;
        });
        state.events = normalized;
        var toolEvents = [];
        var completed = [];
        var failed = 0;
        var skippedCalls = 0;
        var retried = 0;
        var seenResultCalls = {};
        normalized.forEach(function (event) {
            if (!event) return;
            var info = eventStageInfo(event);
            if (info && info.stageId) {
                var eventOrder = Date.parse(event.timestamp || "");
                mergeStageState(info.stageId, info.status, info.sequence, info.error, info.name,
                    isNaN(eventOrder) ? undefined : eventOrder);
                return;
            }
            if (event.tool_name === "llm/chat") return;
            var type = String(event.event_type || "");
            var callId = event.metadata && event.metadata.call_id
                ? String(event.metadata.call_id) : "";
            if (callId && (type === "tool_call_completed" || type === "tool_call_failed" ||
                type === "tool_call_skipped")) {
                if (Object.prototype.hasOwnProperty.call(seenResultCalls, callId)) return;
                seenResultCalls[callId] = true;
            }
            var skipped = eventWasSkipped(event) || type === "tool_call_skipped";
            if (type === "tool_call_completed" || type === "tool_call_failed" || type === "tool_call_skipped") {
                if (skipped) {
                    skippedCalls += 1;
                } else {
                    completed.push(event);
                    if (type === "tool_call_failed" || event.success === false) failed += 1;
                    // The API counts retried calls, not individual retry attempts.
                    if (event.metadata && Number(event.metadata.retries) > 0) retried += 1;
                }
                toolEvents.push(event);
            } else if (type === "tool_call_started") {
                toolEvents.push(event);
            }
        });
        if (state.run) {
            mergeObservedRunCount(state.run, "tool_call_count", completed.length);
            mergeObservedRunCount(state.run, "failed_tool_call_count", failed);
            mergeObservedRunCount(state.run, "skipped_tool_call_count", skippedCalls);
            mergeObservedRunCount(state.run, "retried_tool_call_count", retried);
            if (completed.length > 0) {
                var last = completed[completed.length - 1];
                if (last) {
                    state.run.last_tool_name = last.tool_name || state.run.last_tool_name;
                    state.run.last_tool_success = last.event_type === "tool_call_completed" && last.success !== false;
                    state.run.last_tool_error = last.error || null;
                    state.run.last_result_summary = (last.metadata && last.metadata.result_summary) || null;
                }
            }
            var lastEvent = toolEvents[toolEvents.length - 1];
            if (state.run.state === "running") {
                if (lastEvent && lastEvent.event_type === "tool_call_started") {
                    state.currentOperation = lastEvent.tool_name || "";
                    state.runWaitCondition = "";
                } else if (lastEvent) {
                    state.currentOperation = "";
                    state.runWaitCondition = String(state.run.waiting_condition || "");
                }
                if (state.run.current_operation) {
                    state.currentOperation = state.run.current_operation;
                    state.runWaitCondition = "";
                } else if (state.run.waiting_condition) {
                    state.runWaitCondition = state.run.waiting_condition;
                    state.currentOperation = "";
                }
            } else if (["completed", "failed", "cancelled"].indexOf(String(state.run.state)) !== -1) {
                state.currentOperation = "";
                state.runWaitCondition = "";
            }
        }
        recomputePipelineProgress();
    }

    var eventsRequestSeq = 0;

    function refreshRunEvents(requestedRunId, requestedRevision, refreshCard) {
        var sequence = ++eventsRequestSeq;
        var expectedProject = String((state.run && state.run.project_id) || activeProjectId() || "");
        api("/api/vibe/events/" + requestedRunId).then(function (ev) {
            if (sequence !== eventsRequestSeq) return;
            if (state.runId !== requestedRunId || state.viewRevision !== requestedRevision) return;
            var currentProject = String(activeProjectId() || "");
            if (expectedProject && currentProject && currentProject !== expectedProject) return;
            if (state.run && state.run.project_id && currentProject &&
                String(state.run.project_id) !== currentProject) return;
            var list = null;
            if (ev && Array.isArray(ev.events)) list = ev.events;
            else if (Array.isArray(ev)) list = ev;
            if (!list) return;
            var beforeSignature = eventsDisplaySignature(state.events);
            var beforeCounts = runCountsSignature(state.run);
            applyEventsToState(list);
            var afterSignature = eventsDisplaySignature(state.events);
            if (beforeSignature !== afterSignature || refreshCard) {
                if (beforeSignature !== afterSignature) renderSources(requestedRunId, requestedRevision);
                renderEventLog();
            }
            if (state.run && beforeCounts !== runCountsSignature(state.run)) {
                renderRunCard();
                loadRuns();
            } else if (refreshCard) {
                renderRunCard();
            } else {
                recomputePipelineProgress();
                renderRunCard();
            }
        }).catch(function () {
            // Polling the next tick retries; keep the last known snapshot.
        });
    }

    var pollRunSeq = 0;

    function snapshotTimestamp(run) {
        var value = Date.parse((run && run.updated_at) || "");
        return isNaN(value) ? NaN : value;
    }

    function isOlderSnapshot(incoming, current) {
        if (!incoming || !current) return false;
        if (String(incoming.run_id || "") !== String(current.run_id || "")) return false;
        var incomingTs = snapshotTimestamp(incoming);
        var currentTs = snapshotTimestamp(current);
        if (!isNaN(incomingTs) && !isNaN(currentTs) && incomingTs < currentTs) return true;
        var incomingState = String(incoming.state || "").toLowerCase();
        var currentState = String(current.state || "").toLowerCase();
        var terminalStates = ["completed", "failed", "cancelled"];
        var incomingTerminal = terminalStates.indexOf(incomingState) !== -1;
        var currentTerminal = terminalStates.indexOf(currentState) !== -1;
        if (currentTerminal && !incomingTerminal) return true;
        if (currentTerminal && incomingTerminal && incomingState !== currentState) return true;
        var incomingCount = Number(incoming.tool_call_count);
        var currentCount = Number(current.tool_call_count);
        if (isFinite(incomingCount) && isFinite(currentCount) &&
            incomingCount < currentCount) {
            return true;
        }
        return false;
    }

    function markPollStale(requestedRunId, requestedRevision, requestedProject, sequence) {
        if (sequence !== pollRunSeq) return;
        if (state.runId !== requestedRunId || state.viewRevision !== requestedRevision) return;
        if (String(activeProjectId() || "") !== requestedProject) return;
        state.pollStale = true;
        state.pollStaleFor = requestedRunId;
        if (!state.run) {
            var card = q("vibeRunCard");
            if (card) card.classList.add("visible");
            setText("vibeRunId", "RUN " + shortRunId(requestedRunId));
            setText("vibeRunState", vibeT("vibe-run-count-stale", "Status stale — retrying"));
            setText("vibeRunOutcome", "\u26A0 " + vibeT("vibe-run-count-stale", "Status stale — retrying"));
            setText("vibeRunToolCalls", vibeT("vibe-run-tool-calls-unknown", "tool calls —"));
        }
        renderRunCard();
        syncExecOverlay();
    }

    function pollResponseMissing(data) {
        if (!data || data.network_error === true) return false;
        var status = Number(data.http_status) || 0;
        if (status === 404 || status === 410) return true;
        var error = String(data.error || data.message || "").toLowerCase();
        return data.success === false && /(run not found|not found|expired)/.test(error);
    }

    function clearMissingRunSelection(requestedRunId, requestedRevision, requestedProject, sequence) {
        if (sequence !== pollRunSeq) return;
        if (state.runId !== requestedRunId || state.viewRevision !== requestedRevision) return;
        if (String(activeProjectId() || "") !== requestedProject) return;
        stopPolling();
        stopTicker();
        delete state.cancelRequests[requestedRunId];
        if (typeof forgetArchivedRun === "function") forgetArchivedRun(requestedRunId);
        state.viewRevision += 1;
        resetView();
        uiMsg("\u26A0 " + vibeT("vibe-run-not-found",
            "Run not found or expired — cleared selection."));
        if (typeof reconcileRunVisuals === "function") reconcileRunVisuals();
    }

    function pollResponseFailed(data) {
        /* api() normalizes transport and HTTP failures to {success:false}
         * instead of rejecting, so stale detection must inspect the body as
         * well as the catch path. */
        return !data || data.success === false || data.network_error === true || !data.run_id;
    }

    function pollRun() {
        var requestedRunId = String(state.runId || "");
        var requestedRevision = state.viewRevision;
        var requestedProject = String(activeProjectId() || "");
        if (!requestedRunId) return;
        var sequence = ++pollRunSeq;
        api("/api/vibe/run/" + requestedRunId).then(function (data) {
            if (sequence !== pollRunSeq) return;
            if (pollResponseMissing(data)) {
                clearMissingRunSelection(requestedRunId, requestedRevision, requestedProject, sequence);
                return;
            }
            if (pollResponseFailed(data)) {
                markPollStale(requestedRunId, requestedRevision, requestedProject, sequence);
                return;
            }
            if (String(data.run_id) !== requestedRunId) {
                markPollStale(requestedRunId, requestedRevision, requestedProject, sequence);
                return;
            }
            if (state.runId !== requestedRunId || state.viewRevision !== requestedRevision ||
                String(activeProjectId() || "") !== requestedProject) {
                if (window.VibeRunArchive && typeof window.VibeRunArchive.record === "function") {
                    window.VibeRunArchive.record(data);
                }
                return;
            }
            if (isOlderSnapshot(data, state.run)) {
                if (state.pollStale) {
                    state.pollStale = false;
                    state.pollStaleFor = "";
                    renderRunCard();
                }
                return;
            }
            var responseProject = String(data.project_id || "");
            var activeProject = String(activeProjectId() || "");
            if (responseProject && requestedProject && responseProject !== requestedProject) return;
            if (responseProject && activeProject && responseProject !== activeProject) return;
            state.pollStale = false;
            state.pollStaleFor = "";
            var previousCounts = runCountsSignature(state.run);
            // A same-run poll can lag behind already observed result events even
            // when its overall executed count has caught up. Keep those proven
            // subcounts without carrying evidence from another selected run.
            if (state.run && String(state.run.run_id || "") === requestedRunId) {
                runSubcounts.forEach(function (key) {
                    mergeObservedRunCount(data, key, state.run[key]);
                });
            }
            var changed = !state.run || String(data.state) !== String(state.run.state) ||
                runCountsSignature(data) !== previousCounts ||
                String(data.last_tool_name || "") !== String((state.run && state.run.last_tool_name) || "") ||
                String(data.error || "") !== String((state.run && state.run.error) || "") ||
                String(data.current_operation || "") !== String((state.run && state.run.current_operation) || "") ||
                String(data.waiting_condition || "") !== String((state.run && state.run.waiting_condition) || "");
            state.run = data;
            if (typeof document !== "undefined" && typeof document.dispatchEvent === "function" &&
                typeof CustomEvent !== "undefined") {
                document.dispatchEvent(new CustomEvent("gb:vibe-run-context", { detail: data }));
            }
            if (typeof observeRunForCancellation === "function") observeRunForCancellation(data);
            var runState = String(data.state || "").toLowerCase();
            var terminal = ["completed", "failed", "cancelled"].indexOf(runState) !== -1;
            if (terminal) {
                state.currentOperation = "";
                state.runWaitCondition = "";
                stopPolling();
            } else if (data.current_operation) {
                state.currentOperation = data.current_operation;
                state.runWaitCondition = "";
            } else if (data.waiting_condition) {
                state.currentOperation = "";
                state.runWaitCondition = data.waiting_condition;
            }
            renderRunCard();
            syncExecOverlay();
            if (typeof reconcileRunVisuals === "function") reconcileRunVisuals();
            syncRunPreviewStatus(data);
            if (changed) {
                loadRuns();
                if (typeof loadSessions === "function") loadSessions();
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
                    var failureReason = data.error ? String(data.error) : "";
                    if (data.last_useful_check &&
                        failureReason.indexOf(String(data.last_useful_check)) === -1) {
                        failureReason += (failureReason ? " · " : "") +
                            vibeT("vibe-run-last-check", "Last check") + ": " + data.last_useful_check;
                    }
                    if (failureReason) {
                        uiMsg("⛔ " + vibeT("vibe-run-failed-chat", "Run failed: { $reason }",
                            { reason: failureReason }));
                    } else {
                        uiMsg("⛔ Run " + data.state + ".");
                    }
                    stopPolling();
                }
            }
            api("/api/vibe/metrics/" + requestedRunId).then(function (m) {
                if (sequence !== pollRunSeq) return;
                if (state.runId !== requestedRunId || state.viewRevision !== requestedRevision) return;
                if (m && m.success && m.metrics) {
                    state.metrics = m.metrics;
                }
            });
            loadPipeline(requestedRunId, requestedRevision);
            refreshRunEvents(requestedRunId, requestedRevision, terminal);
            if (state.runId && String(data.state) === "running") {
                var seen = q("vibeLastMilestone");
                if (seen && seen.textContent && isStaleMilestone(requestedRunId, seen.textContent)) {
                    seen.dataset.suppressed = "1";
                }
            }
        }).catch(function () {
            if (sequence !== pollRunSeq) return;
            markPollStale(requestedRunId, requestedRevision, requestedProject, sequence);
        });
    }

    function renderEventLog() {
        var box = q("vibeRunnerLogList");
        if (!box) return;
        var events = normalizeEvents(state.events).slice(-40);
        var signature = eventsDisplaySignature(events);
        if (box.dataset.eventsSignature === signature) return;
        box.dataset.eventsSignature = signature;
        if (!events.length) {
            box.innerHTML = '<div class="vibe-rd-empty">' +
                vibeRunEsc(vibeT("vibe-run-empty", "Run events appear here — use the Chat button to talk to the agent.")) + '</div>';
            return;
        }
        var atBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 24;
        var previousScroll = box.scrollTop;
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
                var stageLabel = typeof stageStatusLabel === "function"
                    ? stageStatusLabel(st) : (st === "no_tests" ? vibeT("vibe-run-no-tests", "No tests ran") : st || "running");
                label = "stage " + (stageInfo.name || stageInfo.stageId) + " · " + stageLabel;
                if (stageInfo.error) label += " — " + String(stageInfo.error).substring(0, 120);
            } else if (e.tool_name === "llm/chat") {
                icon = "🧠";
                label = "model call";
            } else if (label === "tool_call_started") { icon = "⚙️"; label = "running " + (e.tool_name || "tool"); }
            else if (label === "tool_call_completed") {
                icon = eventWasSkipped(e) ? "↷" : (e.success === false ? "⚠️" : "✅");
                label = (eventWasSkipped(e) ? "skipped " : (e.success === false ? "failed " : "done ")) + (e.tool_name || "tool");
            }
            else if (label === "tool_call_failed") {
                icon = eventWasSkipped(e) ? "↷" : "⚠️";
                label = (eventWasSkipped(e) ? "skipped " : "failed ") + (e.tool_name || "tool");
            }
            else if (label === "tool_call_skipped") { icon = "↷"; label = "skipped " + (e.tool_name || "tool"); }
            else if (label === "run_started") { icon = "▶️"; label = "run started"; }
            else if (label === "run_completed") { icon = "🏁"; label = "run completed"; }
            else if (label === "run_failed") { icon = "❌"; label = "run failed"; }
            else if (label === "approval_requested") { icon = "⏸"; label = "approval requested"; }
            else if (label === "approval_granted") { icon = "🔓"; label = "approved"; }
            else if (label === "approval_denied") { icon = "🚫"; label = "denied"; }
            if (e.metadata && Number(e.metadata.retries) > 0 && !(stageInfo && stageInfo.stageId)) {
                label += " · " + vibeT("vibe-run-retried-calls", "retried") + " " + e.metadata.retries;
            }
            if (e.error && !(stageInfo && stageInfo.stageId)) label += " — " + String(e.error).substring(0, 120);
            line.innerHTML = '<span class="vibe-runner-log-ts">' + vibeRunEsc(when) + '</span> ' +
                '<span>' + icon + '</span> <span>' + vibeRunEsc(label) + '</span>';
            box.appendChild(line);
        });
        if (atBottom) box.scrollTop = box.scrollHeight;
        else box.scrollTop = previousScroll;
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
