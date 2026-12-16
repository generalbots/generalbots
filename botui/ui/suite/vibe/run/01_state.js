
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
        pollTimer: null,
        tickTimer: null,
        teamTimer: null,
        viewRevision: 0,
        useCase: "software_development",
        loadedPipeline: false,
        paused: false,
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
        state.pipelineMode = "";
        state.pipelineKey = "";
        state.progress = 0;
        state.phase = "planning";
        state.stageDone = {};
        state.stageStates = {};
        state.stageActive = null;
        state.currentOperation = "";
        state.runWaitCondition = "";
        state.paused = false;
        var card = q("vibeRunCard");
        if (card) card.classList.remove("visible");
        var log = q("vibeRunnerLogList");
        if (log) {
            var runEmpty = window.gbT
                ? window.gbT("vibe-run-empty", "Run events appear here — use the Chat button to talk to the agent.")
                : "Run events appear here — use the Chat button to talk to the agent.";
            log.innerHTML = '<div class="vibe-rd-empty">' + runEmpty + '</div>';
        }
        var sources = q("vibeSourcesSection");
        if (sources) sources.style.display = "none";
        setText("vibeRunId", "—");
        setText("vibeRunOutcome", "");
        var dock = q("vibeRunDockState");
        if (dock) {
            dock.textContent = window.gbT ? window.gbT("vibe-run-state-idle", "IDLE") : "IDLE";
            dock.className = "vibe-chip state-pending";
        }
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
        return true;
    }

    document.addEventListener("gb:vibe-project", function (event) {
        var detail = (event && event.detail) || {};
        var previous = detail.previousId ? String(detail.previousId) : "";
        var next = detail.id == null ? "" : String(detail.id);
        if (!previous || previous === next) return;
        state.viewRevision += 1;
        snapshotOutput(previous);
        if (!restoreOutput(next)) resetView();
    });

    window.VibeRunArchive = {
        snapshot: snapshotOutput,
        record: archiveRunRecord,
        restore: restoreOutput,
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
        var el = q("vibeRibbonStatus");
        if (!el) return;
        el.textContent = text || "";
        el.className = "vibe-ribbon-status" + (kind ? " " + kind : "");
        var runBtn = q("vibeRunBtn");
        var pauseBtn = q("vibePauseBtn");
        var stopBtn = q("vibeStopBtn");
        if (runBtn) runBtn.classList.toggle("active", state.runId && state.run && ["running", "pending"].indexOf(String(state.run.state)) !== -1 && !state.paused);
        if (pauseBtn) pauseBtn.classList.toggle("active", state.paused || (state.run && String(state.run.state) === "awaiting_approval"));
        if (stopBtn) stopBtn.classList.toggle("active", state.runId && state.run && ["running", "awaiting_approval", "pending"].indexOf(String(state.run.state)) !== -1);
    }

    function q(id) {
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
            return r.json().catch(function () {
                return { success: false, error: "HTTP " + r.status };
            });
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
