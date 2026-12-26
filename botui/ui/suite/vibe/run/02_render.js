

    function currentCancelInfo() {
        return typeof cancelInfo === "function" ? cancelInfo(state.runId) : null;
    }

    function pendingCancel() {
        var info = currentCancelInfo();
        return !!(info && !info.closed && info.phase === "pending" &&
            isActiveRunState(state.run && state.run.state));
    }

    function syncRunDock() {
        var dock = q("vibeRunDockState");
        if (!dock || !state.run) return;
        var stale = vibeStaleChip(vibeStaleReason(state.run));
        var label = pendingCancel()
            ? vibeT("vibe-run-stopping", "Stopping…").toUpperCase()
            : (stale || ({
                pending: "QUEUED",
                running: "ACTIVE",
                awaiting_approval: "WAITING APPROVAL",
                completed: "COMPLETED",
                failed: "FAILED",
                cancelled: "CANCELLED",
            }[String(state.run.state)] || "IDLE"));
        dock.textContent = label;
        dock.className = "vibe-chip " + (pendingCancel() ? "state-pending" : chipState(state.run.state));
    }

    function isPollStale(run) {
        if (!state.pollStale) return false;
        if (!state.pollStaleFor) return true;
        return String(state.pollStaleFor) === String((run && run.run_id) || state.runId || "");
    }

    function toolCallCountLabel(run) {
        var hasCount = run && typeof run.tool_call_count === "number" &&
            !isNaN(run.tool_call_count) && run.tool_call_count >= 0;
        var runState = String((run && run.state) || "").toLowerCase();
        var terminal = ["completed", "failed", "cancelled"].indexOf(runState) !== -1;
        if (hasCount && isPollStale(run) && !terminal) {
            return vibeT("vibe-run-tool-calls-stale", "tool calls stale");
        }
        var label = hasCount ? run.tool_call_count + " " + vibeT("vibe-run-tool-calls", "tool calls")
            : vibeT("vibe-run-tool-calls-unknown", "tool calls —");
        if (!run) return label;
        if (run.failed_tool_call_count > 0) {
            label += " \u00B7 " + run.failed_tool_call_count + " " + vibeT("vibe-run-failed-calls", "failed");
        }
        if (run.skipped_tool_call_count > 0) {
            label += " \u00B7 " + run.skipped_tool_call_count + " " + vibeT("vibe-run-skipped-calls", "skipped");
        }
        if (run.retried_tool_call_count > 0) {
            label += " \u00B7 " + run.retried_tool_call_count + " " + vibeT("vibe-run-retried-calls", "retried");
        }
        return label;
    }

    function waitingConditionLabel(condition) {
        var raw = String(condition || "");
        if (raw === "Waiting for model response") {
            return vibeT("vibe-run-waiting-model", "Waiting for model response");
        }
        if (raw === "Waiting for approval") {
            return vibeT("vibe-run-waiting-approval", "Waiting for approval");
        }
        if (raw === "Queued — waiting to start") {
            return vibeT("vibe-run-queued", "Queued — waiting to start");
        }
        return raw;
    }

    function stageEntry(stage) {
        var entry = state.stageStates[stage.id] || {};
        var legacyDone = !!state.stageDone[stage.id] || !!state.stageDone[stageKindTool(stage.kind) || ""];
        var status = entry.status || (legacyDone ? "completed" : (state.stageActive === stage.id ? "running" : "pending"));
        return {
            status: status,
            error: entry.error || "",
            sequence: typeof entry.sequence === "number" ? entry.sequence : 0,
            label: stage.name || stage.id,
            id: stage.id
        };
    }

    function stageStatusLabel(status) {
        var s = String(status || "pending");
        if (s === "no_tests") return vibeT("vibe-run-no-tests", "No tests ran");
        var fallbacks = {
            pending: "pending",
            running: "running",
            completed: "completed",
            failed: "failed",
            timed_out: "timed out",
            skipped: "skipped"
        };
        var key = "vibe-run-stage-" + s.replace(/_/g, "-");
        return vibeT(key, fallbacks[s] || s.replace(/_/g, " "));
    }

    function recomputePipelineProgress() {
        if (!state.pipeline || !Array.isArray(state.pipeline.stages) || !state.pipeline.stages.length) return;
        var stages = state.pipeline.stages;
        var completed = stages.filter(function (stage) {
            var status = stageEntry(stage).status;
            return status === "completed" || status === "no_tests";
        }).length;
        var overall = Math.floor((completed * 100) / stages.length);
        if (state.run && String(state.run.state) === "completed") overall = 100;
        else overall = Math.min(overall, 99);
        state.progress = overall;
    }

    function failedStageReason() {
        if (!state.pipeline || !Array.isArray(state.pipeline.stages)) return "";
        for (var i = 0; i < state.pipeline.stages.length; i++) {
            var entry = stageEntry(state.pipeline.stages[i]);
            if ((entry.status === "failed" || entry.status === "timed_out") && entry.error) return entry.error;
        }
        return "";
    }

    function phaseFromRun(run) {
        var s = String((run && run.state) || "").toLowerCase();
        if (s === "pending") return "queued";
        if (s === "awaiting_approval") return "waiting approval";
        if (s === "completed") return "finished";
        if (s === "failed") return "failed";
        if (s === "cancelled") return "cancelled";
        if (s === "running") {
            var count = run && typeof run.tool_call_count === "number" ? run.tool_call_count : -1;
            if ((run && run.last_tool_name) || count > 0) return "acting";
            if (state.phase && state.phase !== "planning" && state.phase !== "queued") return state.phase;
            return "planning";
        }
        return state.phase || "unknown";
    }

    function isToolEvent(e) {
        if (!e) return false;
        if (e.metadata && e.metadata.pipeline_stage_id) return false;
        if (e.tool_name === "llm/chat") return false;
        if (e.tool_name && String(e.tool_name).indexOf("pipeline/") === 0) return false;
        var type = String(e.event_type || "");
        return type === "tool_call_completed" || type === "tool_call_failed" ||
            type === "tool_call_started";
    }

    function lastExecutedEvent() {
        var list = Array.isArray(state.events) ? state.events : [];
        for (var i = list.length - 1; i >= 0; i--) {
            var e = list[i];
            if (!isToolEvent(e)) continue;
            var type = String(e.event_type || "");
            if (type === "tool_call_completed" || type === "tool_call_failed") return e;
        }
        return null;
    }

    function lastStartedEvent() {
        var list = Array.isArray(state.events) ? state.events : [];
        for (var i = list.length - 1; i >= 0; i--) {
            var e = list[i];
            if (!isToolEvent(e)) continue;
            if (String(e.event_type || "") === "tool_call_started") return e;
            if (String(e.event_type || "") === "tool_call_completed" ||
                String(e.event_type || "") === "tool_call_failed") return null;
        }
        return null;
    }

    function eventSkipped(e) {
        var meta = (e && e.metadata) || {};
        return meta.outcome === "skipped" || meta.skipped === "true" || meta.skipped === true;
    }

    function renderRunCard() {
        if (!state.run) return;
        var card = q("vibeRunCard");
        if (card) card.classList.add("visible");
        setText("vibeRunId", "RUN " + shortRunId(state.runId));
        setText("vibeRunIntent", state.run.intent || "—");
        setText("vibeRunToolCalls", toolCallCountLabel(state.run));
        setText("vibeRunOutcome", "");
        var staleReason = vibeStaleReason(state.run);
        var staleChip = vibeStaleChip(staleReason);
        var cancelPending = pendingCancel();
        var info = currentCancelInfo();
        if (staleReason) {
            state.phase = staleReason === "expired" ? "expired" : "stopped";
        } else if (["completed", "failed", "cancelled"].indexOf(String(state.run.state)) !== -1) {
            state.phase = phaseFromRun(state.run);
        } else {
            state.phase = phaseFromRun(state.run);
        }
        var stateEl = q("vibeRunState");
        if (stateEl) {
            stateEl.textContent = cancelPending
                ? vibeT("vibe-run-stopping", "Stopping…")
                : (staleChip || state.run.state);
            stateEl.className = "vibe-chip " + (cancelPending ? "state-pending" : chipState(state.run.state));
        }
        var runState = String(state.run.state || "");
        var isTerminal = ["completed", "failed", "cancelled"].indexOf(runState) !== -1;
        if (isTerminal) {
            freezeElapsed();
            recomputePipelineProgress();
            var outcomeIcon = state.run.state === "completed" ? "\u2705 "
                : state.run.state === "failed" ? "\u274C " : "\u23F9 ";
            updateRibbonStatus(outcomeIcon + (staleChip || runState.toUpperCase()) +
                " \u00B7 " + toolCallCountLabel(state.run),
                state.run.state === "completed" ? "ok" : "error");
        } else if (cancelPending) {
            recomputePipelineProgress();
            updateRibbonStatus("\u23F3 " + vibeT("vibe-run-stopping", "Stopping…"), "running");
        } else {
            recomputePipelineProgress();
            var pct = Math.max(2, Math.min(100, Math.round(state.progress)));
            var bits = [String(state.phase || "unknown").toUpperCase()];
            if (state.progress > 0) bits.push(pct + "%");
            bits.push(toolCallCountLabel(state.run));
            updateRibbonStatus(bits.join(" \u00B7 "), "running");
        }
        syncRunDock();
        var phaseEl = q("vibeRunPhase");
        if (phaseEl) {
            phaseEl.textContent = String(state.phase || "unknown").toUpperCase();
        }
        var fill = q("vibeRunProgress");
        if (fill) fill.style.width = Math.max(2, Math.min(100, state.progress)) + "%";
        if (staleReason) {
            setText("vibeRunOutcome", "\u26A0 " + vibeStaleLabel(staleReason));
        } else if (cancelPending) {
            setText("vibeRunOutcome", vibeT("vibe-run-stopping", "Stopping…"));
        } else if (info && !info.closed && info.phase === "error" && info.error && isActiveRunState(state.run.state)) {
            setText("vibeRunOutcome", "\u26A0 " + info.error);
        } else if (isPollStale(state.run) && !isTerminal) {
            setText("vibeRunOutcome", "\u26A0 " + vibeT("vibe-run-count-stale", "Status stale — retrying"));
        } else if (state.run.error) {
            var outcomeError = "❌ " + state.run.error;
            if (state.run.last_useful_check &&
                String(state.run.error).indexOf(state.run.last_useful_check) === -1) {
                outcomeError += " · " + vibeT("vibe-run-last-check", "Last check") + ": " +
                    state.run.last_useful_check;
            }
            setText("vibeRunOutcome", outcomeError);
        } else if (state.run.state === "failed") {
            var stageReason = failedStageReason();
            setText("vibeRunOutcome", "❌ " + (stageReason || stageStatusLabel("failed")));
            if (state.run.last_useful_check) {
                setText("vibeRunLastResult", "🔎 " + vibeT("vibe-run-last-check", "Last check") + ": " +
                    state.run.last_useful_check);
            }
        } else if (state.run.state === "completed") {
            setText("vibeRunOutcome", "✅ " + stageStatusLabel("completed"));
        }
        var last = lastExecutedEvent();
        var started = lastStartedEvent();
        var operation = "";
        if (cancelPending) operation = vibeT("vibe-run-stopping", "Stopping…");
        else if (!isTerminal && !staleReason) {
            var waiting = state.run.waiting_condition || "";
            if (!waiting && !state.run.current_operation && !state.currentOperation &&
                started && String(started.event_type) === "tool_call_started") {
                waiting = "";
            }
            if (state.run.current_operation) operation = "▶ " + state.run.current_operation;
            else if (state.currentOperation) operation = "▶ " + state.currentOperation;
            else if (runState === "running" && started && String(started.event_type) === "tool_call_started") {
                operation = "▶ " + (started.tool_name || "tool");
            } else if (waiting && !(runState === "running" && started && String(started.event_type) === "tool_call_started")) {
                operation = waitingConditionLabel(waiting);
            } else if (runState === "pending") {
                operation = vibeT("vibe-run-queued", "Queued — waiting to start");
            } else if (runState === "awaiting_approval") {
                operation = vibeT("vibe-run-waiting-approval", "Waiting for approval");
            } else if (runState === "running") {
                operation = waitingConditionLabel(state.runWaitCondition || "Waiting for model response");
            }
        }
        setText("vibeRunCurrentOperation", operation);
        var resultText = "";
        var resultName = "";
        var resultOk = true;
        var resultError = "";
        var resultSummary = "";
        if (last) {
            resultName = last.tool_name || "tool";
            if (eventSkipped(last)) {
                resultOk = false;
                resultError = vibeT("vibe-run-skipped-calls", "skipped");
            } else {
                resultOk = last.event_type === "tool_call_completed" && last.success !== false;
                resultError = last.error || "";
                resultSummary = (last.metadata && last.metadata.result_summary) || "";
            }
        } else if (state.run.last_tool_name) {
            resultName = state.run.last_tool_name;
            resultOk = state.run.last_tool_success !== false;
            resultError = state.run.last_tool_error || "";
            resultSummary = state.run.last_result_summary || "";
        }
        if (resultName) {
            resultText = (resultOk ? "✓ " : "⚠ ") + resultName;
            if (!resultOk && resultError) resultText += " — " + String(resultError).substring(0, 120);
            else if (resultOk && resultSummary) resultText += " — " + String(resultSummary).substring(0, 100);
            if (last && last.metadata && Number(last.metadata.retries) > 0) {
                resultText += " · " + vibeT("vibe-run-retried-calls", "retried") + " " + last.metadata.retries;
            }
        }
        setText("vibeRunLastResult", resultText);
        renderPipelineStrip();
        renderTodoBoard();
    }

    function eventTodoState(event) {
        if (!event) return "";
        if (event.tool_name === "llm/chat") return "";
        if (event.metadata && (event.metadata.pipeline_stage_id ||
            event.metadata.pipeline_stage_status)) return "";
        if (event.tool_name && String(event.tool_name).indexOf("pipeline/") === 0) return "";
        if (eventWasSkipped(event)) return "skipped";
        var type = String((event && event.event_type) || "");
        if (type === "tool_call_failed" || type === "approval_denied") return "failed";
        if (type === "tool_call_completed") return event.success === false ? "failed" : "done";
        if (type === "tool_call_skipped") return "skipped";
        if (type === "tool_call_started") return "active";
        if (type === "approval_requested") return "waiting";
        if (type === "approval_granted") return "done";
        return "";
    }

    function renderTodoBoard() {
        var list = q("vibeTodoList");
        if (!list) return;
        var items = [];
        if (state.pipeline && Array.isArray(state.pipeline.stages)) {
            items = state.pipeline.stages.map(function (stage) {
                var entry = stageEntry(stage);
                return {
                    label: entry.label + (entry.error ? " — " + entry.error : ""),
                    state: entry.status === "completed" ? "done"
                        : entry.status === "running" ? "active"
                        : entry.status === "failed" || entry.status === "timed_out" ? "failed"
                        : entry.status === "skipped" || entry.status === "no_tests" ? "skipped"
                        : entry.status === "awaiting_approval" || entry.status === "waiting" ? "waiting" : "pending"
                };
            });
        }
        if (!items.length && state.events.length) {
            items = state.events.filter(function (event) {
                return eventTodoState(event) !== "";
            }).slice(-8).map(function (event) {
                return {
                    label: event.tool_name || event.event_type || event.step || "agent task",
                    state: eventTodoState(event)
                };
            });
        }
        if (!items.length) {
            list.innerHTML = '<div class="vibe-rd-empty">' + vibeT("vibe-run-todo-empty", "No tasks yet — start a run to see its plan stages.") + '</div>';
            return;
        }
        list.innerHTML = items.map(function (item) {
            var icon = item.state === "done" ? "✓" : item.state === "active" ? "▶"
                : item.state === "failed" ? "✕" : item.state === "skipped" ? "↷"
                : item.state === "waiting" ? "⏸" : "○";
            return '<div class="vibe-todo-item ' + vibeRunEsc(item.state) + '"><span class="vibe-todo-icon">' + icon + '</span><span>' + vibeRunEsc(item.label) + '</span></div>';
        }).join("");
    }

    var pipelineLoadSeq = 0;

    function pipelineModeForRun() {
        var cfg = (state.run && (state.run.config || state.run)) || {};
        var mode = String((cfg.pipeline_mode != null ? cfg.pipeline_mode : "") ||
            (state.run && state.run.pipeline_mode != null ? state.run.pipeline_mode : "") || "");
        return mode.toLowerCase().indexOf("deploy") !== -1 ? "deploy" : "";
    }

    function loadPipeline(runId, viewRevision) {
        if (!runId || !state.run) return;
        var mode = pipelineModeForRun();
        var projectId = String((state.run && state.run.project_id) || activeProjectId() || "");
        var useCase = String((state.run && state.run.use_case) || state.useCase || "software_development");
        var key = String(runId) + "|" + projectId + "|" + useCase + "|" + mode;
        if (state.loadedPipeline && state.pipelineKey === key && state.pipeline) return;
        state.loadedPipeline = true;
        state.pipelineKey = key;
        state.pipelineMode = mode;
        var seq = ++pipelineLoadSeq;
        var url = "/api/vibe/pipeline/" + encodeURIComponent(useCase) + (mode === "deploy" ? "?mode=deploy" : "");
        api(url).then(function (data) {
            if (seq !== pipelineLoadSeq) return;
            if (String(state.runId) !== String(runId) || state.viewRevision !== viewRevision) return;
            if (String((state.run && state.run.project_id) || activeProjectId() || "") !== projectId) return;
            if (String((state.run && state.run.use_case) || state.useCase || "software_development") !== useCase) return;
            if (pipelineModeForRun() !== mode) return;
            if (data && data.success && data.pipeline && Array.isArray(data.pipeline.stages)) {
                var pipelineId = String(data.pipeline.pipeline_id || "");
                if (mode === "deploy" && pipelineId.indexOf("deploy/") !== 0) return;
                if (mode !== "deploy" && pipelineId.indexOf("deploy/") === 0) return;
                state.pipeline = data.pipeline;
                state.loadedPipeline = true;
                state.pipelineKey = key;
                renderPipelineStrip();
                recomputePipelineProgress();
                renderRunCard();
            } else {
                state.loadedPipeline = false;
                state.pipelineKey = "";
            }
        }).catch(function () {
            if (seq !== pipelineLoadSeq) return;
            state.loadedPipeline = false;
            state.pipelineKey = "";
        });
    }

    function renderPipelineStrip() {
        if (!state.pipeline) return;
        var sec = q("vibePipelineSection");
        if (sec) sec.style.display = "block";
        var strip = q("vibePipelineStrip");
        if (!strip) return;
        var stages = Array.isArray(state.pipeline.stages) ? state.pipeline.stages : [];
        strip.innerHTML = stages.map(function (st) {
            var entry = stageEntry(st);
            var cls = entry.status === "no_tests" ? "skipped" : entry.status;
            var outcome = stageStatusLabel(entry.status);
            var statusLabel = outcome ? " · " + outcome : "";
            return '<span class="vibe-stage-chip ' + vibeRunEsc(cls) + '" data-stage-id="' + vibeRunEsc(st.id) +
                '" data-stage-status="' + vibeRunEsc(entry.status) + '" title="' + vibeRunEsc(entry.label + statusLabel + (entry.error ? " — " + entry.error : "")) + '">' +
                vibeRunEsc(st.name || st.id) + (entry.status === "failed" || entry.status === "timed_out" || cls === "skipped"
                    ? ' <span class="vibe-stage-outcome">' + vibeRunEsc(outcome) + "</span>" : "") + "</span>";
        }).join("");
    }


    function renderSources(runId, viewRevision) {
        var requestedRunId = runId || state.runId;
        api("/api/vibe/run/" + requestedRunId + "/grounding").then(function (data) {
            if (runId && (state.runId !== runId || state.viewRevision !== viewRevision)) return;
            var items = [];
            if (data && data.success && Array.isArray(data.sources) && data.sources.length) {
                items = data.sources;
            } else {
                items = fallbackSources();
            }
            if (!items.length) return;
            q("vibeSourcesSection").style.display = "block";
            var list = q("vibeSourcesList");
            if (!list) return;
            list.innerHTML = items.map(function (s) {
                var label = typeof s === "string" ? s : (s.label || s.name || s.source || s.type || "source");
                var detail = typeof s === "object" && s !== null ? (s.detail || s.url || s.path || "") : "";
                return '<div class="vibe-src-item"><span aria-hidden="true"><svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21.44 11.05l-9.19 9.19a6 6 0 0 1-8.49-8.49l9.19-9.19a4 4 0 0 1 5.66 5.66l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48"/></svg></span><span>' + vibeRunEsc(label) + (detail ? " · " + vibeRunEsc(detail) : "") + "</span></div>";
            }).join("");
        });
    }

    function fallbackSources() {
        var items = [];
        var named = state.events.filter(function (e) { return e && e.tool_name; })
            .map(function (e) { return e.tool_name; });
        Array.from(new Set(named)).slice(0, 6).forEach(function (t) {
            items.push({ label: "tool: " + t });
        });
        if (state.run && state.run.intent) {
            items.push({ label: "intent", detail: state.run.intent.substring(0, 80) });
        }
        return items;
    }
