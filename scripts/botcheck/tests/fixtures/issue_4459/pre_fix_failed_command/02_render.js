

    function syncRunDock() {
        var dock = q("vibeRunDockState");
        if (!dock || !state.run) return;
        var stale = vibeStaleChip(vibeStaleReason(state.run));
        var label = stale || ({
            pending: "QUEUED",
            running: "ACTIVE",
            awaiting_approval: "WAITING APPROVAL",
            completed: "COMPLETED",
            failed: "FAILED",
            cancelled: "CANCELLED",
        }[String(state.run.state)] || "IDLE");
        dock.textContent = label;
        dock.className = "vibe-chip " + chipState(state.run.state);
    }

    function toolCallCountLabel(run) {
        var hasCount = run && typeof run.tool_call_count === "number" && !isNaN(run.tool_call_count);
        if (!hasCount) return vibeT("vibe-run-tool-calls-unknown", "tool calls —");
        return run.tool_call_count + " " + vibeT("vibe-run-tool-calls", "tool calls");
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

    function recomputePipelineProgress() {
        if (!state.pipeline || !Array.isArray(state.pipeline.stages) || !state.pipeline.stages.length) return;
        var stages = state.pipeline.stages;
        var completed = stages.filter(function (stage) {
            var status = stageEntry(stage).status;
            return status === "completed" || status === "no_tests";
        }).length;
        var overall = Math.floor((completed * 100) / stages.length);
        if (state.run && ["completed"].indexOf(String(state.run.state)) !== -1) overall = 100;
        if (state.run && ["running", "pending", "awaiting_approval"].indexOf(String(state.run.state)) !== -1) {
            overall = Math.min(overall, 99);
        }
        state.progress = overall;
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

    function lastExecutedEvent() {
        var list = Array.isArray(state.events) ? state.events : [];
        for (var i = list.length - 1; i >= 0; i--) {
            var e = list[i];
            if (!e) continue;
            if (e.metadata && e.metadata.pipeline_stage_id) continue;
            var type = String(e.event_type || "");
            if (type === "tool_call_completed" || type === "tool_call_failed" ||
                type === "tool_call_started") {
                if (e.tool_name === "llm/chat") continue;
                return e;
            }
        }
        return null;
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
        if (staleReason) {
            state.phase = staleReason === "expired" ? "expired" : "stopped";
        } else if (["completed", "failed", "cancelled"].indexOf(String(state.run.state)) !== -1) {
            state.phase = phaseFromRun(state.run);
        } else {
            state.phase = phaseFromRun(state.run);
        }
        var stateEl = q("vibeRunState");
        if (stateEl) {
            stateEl.textContent = staleChip || state.run.state;
            stateEl.className = "vibe-chip " + chipState(state.run.state);
        }
        if (["completed", "failed", "cancelled"].indexOf(String(state.run.state)) !== -1) {
            freezeElapsed();
            var outcomeIcon = state.run.state === "completed" ? "\u2705 "
                : state.run.state === "failed" ? "\u274C " : "\u23F9 ";
            updateRibbonStatus(outcomeIcon + (staleChip || String(state.run.state).toUpperCase()),
                state.run.state === "completed" ? "ok" : "error");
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
        } else if (state.run.error) {
            setText("vibeRunOutcome", "❌ " + state.run.error);
        } else if (state.run.state === "completed") {
            setText("vibeRunOutcome", "✅ completed");
        }
        var last = lastExecutedEvent();
        var operation = "";
        if (state.runWaitCondition) operation = state.runWaitCondition;
        else if (state.currentOperation) operation = "▶ " + state.currentOperation;
        else if (String(state.run.state) === "running" && last && String(last.event_type) === "tool_call_started") {
            operation = "▶ " + (last.tool_name || "tool");
        } else if (String(state.run.state) === "running" && state.run.last_tool_name) {
            operation = "▶ " + state.run.last_tool_name;
        } else if (String(state.run.state) === "pending") {
            operation = vibeT("vibe-run-queued", "Queued — waiting to start");
        } else if (String(state.run.state) === "awaiting_approval") {
            operation = vibeT("vibe-run-waiting-approval", "Waiting for approval");
        }
        setText("vibeRunCurrentOperation", operation);
        var resultText = "";
        if (last && (String(last.event_type) === "tool_call_completed" || String(last.event_type) === "tool_call_failed")) {
            var ok = last.event_type === "tool_call_completed" && last.success !== false;
            resultText = (ok ? "✓ " : "⚠ ") + (last.tool_name || "tool");
            if (!ok && last.error) resultText += " — " + String(last.error).substring(0, 120);
        }
        setText("vibeRunLastResult", resultText);
        renderPipelineStrip();
        renderTodoBoard();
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
                        : entry.status === "skipped" || entry.status === "no_tests" ? "skipped" : "pending"
                };
            });
        }
        if (!items.length && state.events.length) {
            items = state.events.slice(-8).map(function (event) {
                var done = event.event_type === "tool_call_completed" || event.event_type === "tool_call_failed";
                return { label: event.tool_name || event.event_type || event.step || "agent task",
                    state: done ? "done" : "active" };
            });
        }
        if (!items.length) {
            list.innerHTML = '<div class="vibe-rd-empty">' + vibeT("vibe-run-todo-empty", "No tasks yet — start a run to see its plan stages.") + '</div>';
            return;
        }
        list.innerHTML = items.map(function (item) {
            var icon = item.state === "done" ? "✓" : item.state === "active" ? "▶"
                : item.state === "failed" ? "✕" : item.state === "skipped" ? "↷" : "○";
            return '<div class="vibe-todo-item ' + vibeRunEsc(item.state) + '"><span class="vibe-todo-icon">' + icon + '</span><span>' + vibeRunEsc(item.label) + '</span></div>';
        }).join("");
    }

    var pipelineLoadSeq = 0;

    function pipelineModeForRun() {
        var cfg = (state.run && (state.run.config || state.run)) || {};
        var mode = String(cfg.pipeline_mode || state.run && state.run.pipeline_mode || state.pipelineMode || "");
        return mode.indexOf("deploy") !== -1 ? "deploy" : "";
    }

    function loadPipeline(runId, viewRevision) {
        if (!runId) return;
        var mode = pipelineModeForRun();
        var projectId = String((state.run && state.run.project_id) || activeProjectId() || "");
        var key = String(runId) + "|" + projectId + "|" + mode;
        if (state.loadedPipeline && state.pipelineKey === key && state.pipeline) return;
        state.loadedPipeline = true;
        state.pipelineKey = key;
        state.pipelineMode = mode;
        var seq = ++pipelineLoadSeq;
        var useCase = (state.run && state.run.use_case) || state.useCase;
        var url = "/api/vibe/pipeline/" + encodeURIComponent(useCase) + (mode === "deploy" ? "?mode=deploy" : "");
        api(url).then(function (data) {
            if (seq !== pipelineLoadSeq) return;
            if (String(state.runId) !== String(runId) || state.viewRevision !== viewRevision) return;
            if (String((state.run && state.run.project_id) || activeProjectId() || "") !== projectId) return;
            if (pipelineModeForRun() !== mode) return;
            if (data && data.success && data.pipeline && Array.isArray(data.pipeline.stages)) {
                if (String(data.pipeline.pipeline_id || "").indexOf("deploy/") === 0 && mode !== "deploy") {
                    state.loadedPipeline = false;
                    return;
                }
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
            var outcome = entry.status === "no_tests"
                ? vibeT("vibe-run-no-tests", "No tests ran") : entry.status.replace("_", " ");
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
