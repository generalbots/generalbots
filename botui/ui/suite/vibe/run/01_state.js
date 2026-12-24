
"use strict";


    var state = {
        runId: null,
        run: null,
        metrics: null,
        events: [],
        pipeline: null,
        pipelineMode: "",
        pipelineKey: "",
        progress: 0,
        phase: "planning",
        stageDone: {},
        stageStates: {},
        stageActive: null,
        currentOperation: "",
        runWaitCondition: "",
        pollStale: false,
        pollStaleFor: "",
        pollTimer: null,
        tickTimer: null,
        teamTimer: null,
        viewRevision: 0,
        useCase: "software_development",
        loadedPipeline: false,
        paused: false,
        cancelRequests: {},
    };

    var announcedFinished = {};

    var seenRunStates = {};

    /* #3472 — a slow run keeps its output under its own project. Switching the
       navigator snapshots the visible run, and restoring a project brings back
       its last output (and resumes polling when that run is still active). */
    var projectOutputs = {};

    function activeProjectId() {
        if (typeof currentProjectId !== "undefined" && currentProjectId) return String(currentProjectId);
        if (window.currentProjectId) return String(window.currentProjectId);
        try {
            return String(sessionStorage.getItem("gb-vibe-project-id") ||
                localStorage.getItem("gb-vibe-project-id") || "");
        } catch (e) {
            return "";
        }
    }

    function runBelongsToActiveProject(run, projectId) {
        if (!run) return false;
        var active = String(projectId != null ? projectId : activeProjectId() || "");
        return !active || !run.project_id || String(run.project_id) === active;
    }

    function activeProjectRunGenerating() {
        return !!(state.runId && state.run && runBelongsToActiveProject(state.run) &&
            ["running", "pending"].indexOf(String(state.run.state || "").toLowerCase()) !== -1);
    }

    function reconcileRunVisuals() {
        if (typeof syncExecOverlay === "function") syncExecOverlay();
        if (typeof syncRunStopControls === "function") syncRunStopControls();
        if (typeof renderVibeStatus === "function") renderVibeStatus();
        var bar = document.getElementById("vibeShellToolbar");
        if (bar && typeof bar.__refreshCommandState === "function") bar.__refreshCommandState();
    }

    function snapshotOutput(projectId) {
        var key = String(projectId || activeProjectId() || "");
        if (!key || !state.runId) return;
        projectOutputs[key] = {
            runId: state.runId,
            run: state.run,
            metrics: state.metrics,
            events: state.events.slice(),
            pipeline: state.pipeline,
            pipelineMode: state.pipelineMode,
            pipelineKey: state.pipelineKey,
            progress: state.progress,
            phase: state.phase,
            stageDone: Object.assign({}, state.stageDone),
            stageStates: Object.assign({}, state.stageStates),
            stageActive: state.stageActive,
            currentOperation: state.currentOperation,
            runWaitCondition: state.runWaitCondition,
            paused: state.paused,
        };
    }

    function archiveRunRecord(run) {
        if (!run || !run.run_id || !run.project_id) return;
        var key = String(run.project_id);
        var saved = projectOutputs[key] || { runId: String(run.run_id), events: [], stageDone: {}, paused: false };
        saved.archivedRuns = saved.archivedRuns || {};
        saved.archivedRuns[String(run.run_id)] = run;
        if (!saved.runId || saved.runId === String(run.run_id)) {
            saved.runId = String(run.run_id);
            saved.run = run;
        }
        projectOutputs[key] = saved;
    }

    function resetView() {
        stopPolling();
        state.runId = null;
        state.run = null;
        state.metrics = null;
        state.events = [];
        state.loadedPipeline = false;
        state.pipeline = null;
        state.pipelineMode = "";
        state.pipelineKey = "";
        state.progress = 0;
        state.phase = "planning";
        state.stageDone = {};
        state.stageStates = {};
        state.stageActive = null;
        state.currentOperation = "";
        state.runWaitCondition = "";
        state.pollStale = false;
        state.pollStaleFor = "";
        state.paused = false;
        if (typeof clearVibeAgentStatus === "function") clearVibeAgentStatus(activeProjectId());
        clearRunCardDisplay();
        if (typeof renderEventLog === "function") {
            renderEventLog();
        } else {
            var log = q("vibeRunnerLogList");
            if (log) {
                var runEmpty = window.gbT
                    ? window.gbT("vibe-run-empty", "Run events appear here — use the Chat button to talk to the agent.")
                    : "Run events appear here — use the Chat button to talk to the agent.";
                log.innerHTML = '<div class="vibe-rd-empty">' + runEmpty + '</div>';
            }
        }
        if (typeof renderTodoBoard === "function") renderTodoBoard();
        setText("vibeRunId", "—");
        var dock = q("vibeRunDockState");
        if (dock) {
            dock.textContent = window.gbT ? window.gbT("vibe-run-state-idle", "IDLE") : "IDLE";
            dock.className = "vibe-chip state-pending";
        }
        if (typeof syncRunStopControls === "function") syncRunStopControls();
        reconcileRunVisuals();
    }

    function restoreOutput(projectId) {
        var saved = projectOutputs[String(projectId || "")];
        if (!saved) {
            resetView();
            return false;
        }
        stopPolling();
        state.runId = saved.runId;
        state.run = saved.run;
        if (!state.run || !runBelongsToActiveProject(state.run, projectId)) {
            resetView();
            return false;
        }
        state.metrics = saved.metrics;
        state.events = saved.events.slice();
        state.pipeline = saved.pipeline;
        state.pipelineMode = saved.pipelineMode || "";
        state.pipelineKey = saved.pipelineKey || "";
        state.loadedPipeline = !!saved.pipeline;
        state.progress = saved.progress;
        state.phase = saved.phase;
        state.stageDone = Object.assign({}, saved.stageDone);
        state.stageStates = Object.assign({}, saved.stageStates || {});
        state.stageActive = saved.stageActive;
        state.currentOperation = saved.currentOperation || "";
        state.runWaitCondition = saved.runWaitCondition || "";
        state.paused = saved.paused;
        renderRunCard();
        renderEventLog();
        if (state.run && ["running", "pending", "awaiting_approval"].indexOf(String(state.run.state)) !== -1) {
            startPolling();
        }
        reconcileRunVisuals();
        return true;
    }

    document.addEventListener("gb:vibe-project", function (event) {
        var detail = (event && event.detail) || {};
        var previous = detail.previousId != null ? String(detail.previousId) : "";
        var next = detail.id != null ? String(detail.id) : activeProjectId();
        if (!next && state.run) {
            state.viewRevision += 1;
            resetView();
            return;
        }
        var sameSelection = !previous || previous === next;
        if (!sameSelection) {
            state.viewRevision += 1;
            snapshotOutput(previous);
            if (!restoreOutput(next)) resetView();
            return;
        }
        if (state.run && next && !runBelongsToActiveProject(state.run, next)) {
            state.viewRevision += 1;
            if (!restoreOutput(next)) resetView();
            return;
        }
        if (state.run && next) {
            renderRunCard();
            renderEventLog();
        }
        reconcileRunVisuals();
    });

    function forgetArchivedRun(runId) {
        var id = String(runId || "");
        if (!id) return;
        Object.keys(projectOutputs).forEach(function (key) {
            var entry = projectOutputs[key];
            if (!entry) return;
            if (entry.archivedRuns && entry.archivedRuns[id]) delete entry.archivedRuns[id];
            if (String(entry.runId || "") === id) delete projectOutputs[key];
        });
    }

    window.VibeRunArchive = {
        snapshot: snapshotOutput,
        record: archiveRunRecord,
        restore: restoreOutput,
        forget: forgetArchivedRun,
        activeProject: activeProjectId
    };

    function announceRunFinished(run) {
        if (!run || !run.run_id) return;
        if (announcedFinished[String(run.run_id)]) return;
        announcedFinished[String(run.run_id)] = 1;
        document.dispatchEvent(new CustomEvent("gb:vibe-run-finished", {
            detail: {
                project: run.project_id || null,
                name: run.project_name || "",
                run_id: run.run_id,
            },
        }));
    }

    function updateRibbonStatus(text, kind) {
        if (typeof setVibeAgentStatus === "function") {
            setVibeAgentStatus(text, kind);
        } else {
            var el = q("vibeRibbonStatus");
            if (el) {
                el.textContent = text || "";
                el.className = "vibe-ribbon-status" + (kind ? " " + kind : "");
            }
        }
        var runBtn = q("vibeRunBtn");
        var pauseBtn = q("vibePauseBtn");
        if (runBtn) runBtn.classList.toggle("active", state.runId && state.run && ["running", "pending"].indexOf(String(state.run.state)) !== -1 && !state.paused);
        if (pauseBtn) pauseBtn.classList.toggle("active", state.paused || (state.run && String(state.run.state) === "awaiting_approval"));
        syncRunStopControls();
    }

    function isActiveRunState(runState) {
        return ["pending", "running", "awaiting_approval"].indexOf(String(runState || "").toLowerCase()) !== -1;
    }
    function isTerminalRunState(runState) {
        return ["completed", "failed", "cancelled"].indexOf(String(runState || "").toLowerCase()) !== -1;
    }
    function cancelInfo(runId) {
        return runId ? state.cancelRequests[String(runId)] || null : null;
    }
    function isCancelPending(runId) {
        var info = cancelInfo(runId);
        return !!(info && !info.closed && info.phase === "pending");
    }
    function setStopButtonState(btn, pending, active, visible) {
        if (!btn) return;
        btn.hidden = !visible;
        btn.disabled = pending || !active;
        if (btn.classList) {
            btn.classList.toggle("is-pending", pending);
            btn.classList.toggle("active", active);
        }
        if (typeof btn.setAttribute === "function") btn.setAttribute("aria-busy", pending ? "true" : "false");
        var label = typeof btn.querySelector === "function"
            ? (btn.querySelector(".vibe-shell-tb-label") || btn.querySelector("[data-stop-label]"))
            : null;
        var text = pending ? vibeT("vibe-run-stopping", "Stopping…") : vibeT("vibe-run-stop-agent", "Stop agent");
        if (label) label.textContent = text;
        else if (btn.id === "vibeBusyStopAgent") btn.textContent = text;
        btn.title = text;
    }
    function syncRunStopControls() {
        var runId = state.runId ? String(state.runId) : "";
        var runState = state.run ? String(state.run.state || "").toLowerCase() : "";
        var info = runId ? cancelInfo(runId) : null;
        var pending = !!(info && !info.closed && info.phase === "pending");
        /* A run is selected before its first poll resolves. Keep Stop reachable
         * during that hand-off (especially for wizard-created runs and history
         * reopens); the server remains authoritative if it is already terminal. */
        var active = !!(runId && (!state.run || isActiveRunState(runState)));
        var visible = active || pending;
        setStopButtonState(q("vibeStopBtn"), pending, active, visible);
        setStopButtonState(q("vibeRunStopBtn"), pending, active, visible);
        setStopButtonState(q("vibeBusyStopAgent"), pending, active, visible && !!q("vibeBusyOverlay"));
    }

    function q(id) {
        if (typeof runDockRoot !== "undefined" && runDockRoot && runDockRoot.isConnected) {
            var scoped = runDockRoot.querySelector("#" + id);
            if (scoped) return scoped;
        }
        return document.getElementById(id);
    }

    function vibeRunEsc(s) {
        var d = document.createElement("div");
        d.textContent = s == null ? "" : String(s);
        return d.innerHTML;
    }

    var VIBE_RESTART_MARKER = "interrupted by server restart";
    var VIBE_RESTART_CODE = "interrupted_by_restart";
    var VIBE_EXPIRED_CODE = "expired";

    function vibeT(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function vibeStaleReason(record) {
        if (!record) return null;
        var raw = [record.error, record.status, record.reason, record.preview_status]
            .filter(function (value) { return value != null && String(value) !== ""; })
            .join(" ")
            .toLowerCase();
        if (raw.indexOf(VIBE_RESTART_MARKER) !== -1 ||
            raw.indexOf(VIBE_RESTART_CODE) !== -1 ||
            /interrupted[\s_-]*by[\s_-]*restart/.test(raw)) {
            return VIBE_RESTART_CODE;
        }
        if (/\bexpired\b/.test(raw)) return VIBE_EXPIRED_CODE;
        return null;
    }

    function sandboxStatusPath(url) {
        var match = String(url || "").match(/\/sandbox\/ui\/([0-9a-fA-F]{64})/);
        return match ? "/api/sandbox/status/" + match[1] : null;
    }

    function vibeStaleLabel(reason) {
        if (reason === "interrupted_by_restart") {
            return vibeT("chat-status-stopped", "Stopped") + " \u2014 " +
                vibeT("cli-restart-done", "BotServer restarted");
        }
        if (reason === "expired") {
            return vibeT("monitoring-alerts-expired", "Expired");
        }
        return null;
    }

    function vibeStaleChip(reason) {
        if (reason === "interrupted_by_restart") {
            return vibeT("chat-status-stopped", "Stopped").toUpperCase();
        }
        if (reason === "expired") {
            return vibeT("monitoring-alerts-expired", "Expired").toUpperCase();
        }
        return null;
    }

    function money(cents) {
        return "$" + (cents / 100).toFixed(2);
    }

    function shortRunId(id) {
        return id ? "#" + String(id).substring(0, 4) : "—";
    }

    function setText(id, text) {
        var el = q(id);
        if (el) el.textContent = text;
    }

    function clearRunCardDisplay() {
        setText("vibeRunId", "—");
        setText("vibeRunIntent", "—");
        setText("vibeRunToolCalls", vibeT("vibe-run-tool-calls-unknown", "tool calls —"));
        setText("vibeRunOutcome", "");
        setText("vibeRunState", vibeT("vibe-run-state-idle", "IDLE"));
        var stateEl = q("vibeRunState");
        if (stateEl) stateEl.className = "vibe-chip state-pending";
        setText("vibeRunPhase", "—");
        setText("vibeRunElapsed", "0s");
        setText("vibeRunCurrentOperation", "");
        setText("vibeRunLastResult", "");
        var fill = q("vibeRunProgress");
        if (fill) fill.style.width = "0%";
        var card = q("vibeRunCard");
        if (card) card.classList.remove("visible");
        var sources = q("vibeSourcesSection");
        if (sources) sources.style.display = "none";
        var log = q("vibeRunnerLogList");
        if (log && log.dataset) log.dataset.eventsSignature = "";
    }

    function chipState(state) {
        var s = String(state || "pending").toLowerCase();
        var map = {
            pending: "state-pending",
            running: "state-running",
            awaiting_approval: "state-awaiting_approval",
            completed: "state-completed",
            failed: "state-failed",
            cancelled: "state-cancelled",
        };
        return map[s] || "state-pending";
    }

    function phaseForStep(step) {
        var s = String(step || "").toLowerCase();
        if (s.indexOf("pipeline:") === 0) return null;
        if (s.indexOf("team:member:") === 0) return null;
        if (s === "plan" || s === "planning" || s === "analyze") return "planning";
        if (s === "act" || s === "acting" || s === "execute" || s === "executing") return "acting";
        if (s === "verify" || s === "verifying" || s === "test" || s === "testing") return "verifying";
        if (s === "reflect" || s === "reflecting" || s === "review" || s === "reviewing") return "reflecting";
        if (s === "awaiting_approval" || s === "approval") return "waiting approval";
        if (s.indexOf("build") === 0) return "building";
        if (s.indexOf("deploy") === 0) return "deploying";
        return null;
    }

    function defaultPhase(runState) {
        var s = String(runState || "").toLowerCase();
        switch (s) {
            case "pending": return "planning";
            case "running": return "acting";
            case "awaiting_approval": return "waiting approval";
            case "completed": return "verified";
            case "failed": return "failed";
            case "cancelled": return "cancelled";
            default: return "planning";
        }
    }

    function stageKindTool(kind) {
        var k = String(kind || "").toLowerCase();
        if (k.indexOf("classify") === 0) return "classify_intent";
        if (k.indexOf("compile") === 0) return "compile_plan";
        if (k.indexOf("execute") === 0) return "execute_plan";
        return null;
    }

    function api(path, opts) {
        return vibeAuthFetch(path, opts).then(function (r) {
            var status = r && typeof r.status === "number" ? r.status : 0;
            var ok = !r || typeof r.ok !== "boolean" ? (status === 0 || (status >= 200 && status < 300)) : r.ok;
            function normalize(data) {
                if (!data || typeof data !== "object") return data;
                if (status && data.http_status == null) data.http_status = status;
                if (!ok && data.success !== false) {
                    data.success = false;
                    if (!data.error) data.error = "HTTP " + status;
                }
                return data;
            }
            if (!r || typeof r.json !== "function") return normalize({ success: false, error: "invalid response", http_status: status });
            return r.json().catch(function () {
                return { success: false, error: "HTTP " + status, http_status: status };
            }).then(normalize);
        }).catch(function (error) {
            return { success: false, error: (error && error.message) || "network error", network_error: true, http_status: 0 };
        });
    }

    function uiMsg(text) {
        if (typeof vibeSafeMsg === "function") {
            vibeSafeMsg("system", text);
        } else if (typeof vibeAddMsg === "function") {
            vibeAddMsg("system", text);
        }
    }

    function rememberMilestone(runId, label) {
        try { sessionStorage.setItem("vibe-milestone-" + runId, label); } catch (ignore) { window.gbLogError ? gbLogError(ignore, "rememberMilestone") : console.error("rememberMilestone", ignore); }
    }

    function isStaleMilestone(runId, label) {
        try { return sessionStorage.getItem("vibe-milestone-" + runId) === label; } catch (ignore) { return false; }
    }
