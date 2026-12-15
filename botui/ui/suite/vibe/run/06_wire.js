

    function wire() {
        var toggle = q("vibeRunDockToggle");
        if (toggle) {
            toggle.addEventListener("click", function () {
                var dock = q("vibeRunDock");
                var collapsed = dock.classList.toggle("collapsed");
                var dockArrow = q("vibeRunDockArrow");
                if (dockArrow) {
                    dockArrow.innerHTML = window.GBIcons
                        ? window.GBIcons.html(collapsed ? "chevronRight" : "chevronDown", 13) : "";
                }
            });
        }
        document.querySelectorAll("[data-rd-collapse]").forEach(function (h) {
            h.addEventListener("click", function () {
                var wrap = q(h.getAttribute("data-rd-collapse"));
                if (!wrap) return;
                var open = wrap.style.display !== "none";
                wrap.style.display = open ? "none" : "";
                var arrow = h.querySelector(".vibe-rd-arrow");
                if (arrow) {
                    arrow.innerHTML = window.GBIcons
                        ? window.GBIcons.html(open ? "chevronRight" : "chevronDown", 13) : "";
                }
            });
        });
        var previewBtn = q("vibePreviewBtn");
        if (previewBtn) previewBtn.addEventListener("click", previewProject);
        document.addEventListener("gb:vibe-run", function (e) {
            if (e.detail && e.detail.run_id) runFocus(e.detail.run_id);
        });
        if (!document.documentElement.dataset.vibeRunDoneWired) {
            document.documentElement.dataset.vibeRunDoneWired = "true";
            document.addEventListener("click", function (event) {
                var link = event.target && typeof event.target.closest === "function"
                    ? event.target.closest("a[data-vibe-open-app], a[data-vibe-open-prod]")
                    : null;
                if (!link) return;
                event.preventDefault();
                var pid = link.getAttribute("data-vibe-open-app") || link.getAttribute("data-vibe-open-prod");
                if (!pid) return;
                if (link.hasAttribute("data-vibe-open-app")) {
                    if (window.VibeShell && window.VibeShell.toolbar &&
                        typeof window.VibeShell.toolbar.openProjectApp === "function") {
                        window.VibeShell.toolbar.openProjectApp(pid);
                    }
                } else {
                    openProdTab(link.getAttribute("data-vibe-open-prod-name") || "", pid, state.runId);
                }
            });
        }
        loadRuns();
        loadSessions();
        loadTeams();
    }

    function init() {
        if (document.readyState === "loading") {
            document.addEventListener("DOMContentLoaded", wire);
        } else {
            wire();
        }
    }


    function transportStatus() {
        if (!state.runId || !state.run) return "IDLE";
        if (state.cancelPending) return "STOPPING";
        if (state.paused) return "PAUSED";
        var s = String(state.run.state || "").toUpperCase();
        return s === "PENDING" ? "ACTIVE" : s;
    }

    function play() {
        if (state.paused) {
            state.paused = false;
            uiMsg("▶ Run resumed.");
            updateRibbonStatus("RESUMED", "ok");
            pollRun();
            return;
        }
        if (state.runId && hasActiveRun()) {
            updateRibbonStatus("RUNNING", "running");
            if (window.VibeWindows) window.VibeWindows.openRunDock();
            return;
        }
        var projectName = typeof currentProject !== "undefined" && currentProject ? String(currentProject) : "";
        var text = projectName
            ? "Run and verify the selected project " + projectName
            : "Run and verify the selected project";
        start(text, { auto_approve: true }).then(function () {
            updateRibbonStatus("RUNNING", "running");
            if (window.VibeWindows && typeof window.VibeWindows.openRunDock === "function") {
                window.VibeWindows.openRunDock();
            }
            var pid = typeof currentProjectId !== "undefined" ? currentProjectId : null;
            if (pid && window.VibeShell && window.VibeShell.toolbar &&
                typeof window.VibeShell.toolbar.openProjectApp === "function") {
                window.VibeShell.toolbar.openProjectApp(pid);
            }
        }).catch(function () {
            updateRibbonStatus("START FAILED", "error");
        });
    }

    function pause() {
        if (!state.runId || !state.run) {
            updateRibbonStatus("NO RUN TO PAUSE", "hint");
            return;
        }
        /* There is no runner pause acknowledgement endpoint yet. Keep the
           local transport honest: a click cannot turn a running job into a
           paused job, and Play must not resume a flag the server never saw. */
        uiMsg("⏸ Pause is unavailable until the runner exposes confirmation; the run is still active.");
        updateRibbonStatus("PAUSE NOT CONFIRMED", "hint");
    }

    function deploy() {
        if (state.runId && hasActiveRun()) {
            uiMsg("⏳ A run is already active — stop it before deploying.");
            updateRibbonStatus("RUN IN PROGRESS", "hint");
            return;
        }
        var projectName = typeof currentProject !== "undefined" && currentProject ? String(currentProject) : "";
        var text = projectName
            ? "Deploy the project " + projectName + " to production"
            : "Deploy the selected project to production";
        uiMsg("🚀 Deploying " + projectName + " to production…");
        start(text, { pipeline_mode: "deploy", auto_approve: true }).then(function () {
            updateRibbonStatus("DEPLOYING", "running");
            if (window.VibeWindows && typeof window.VibeWindows.openRunDock === "function") {
                window.VibeWindows.openRunDock();
            }
        }).catch(function () {
            updateRibbonStatus("DEPLOY FAILED", "error");
        });
    }

    function hasActiveRun() {
        if (!state.runId || !state.run) return false;
        return ["pending", "running"].indexOf(String(state.run.state)) !== -1;
    }

    function runStop() {
        if (!state.runId) {
            updateRibbonStatus("NO RUN TO STOP", "hint");
            return;
        }
        if (state.cancelPending) {
            updateRibbonStatus("STOPPING — WAITING FOR RUNNER", "hint");
            return;
        }
        state.paused = false;
        var requestedRunId = String(state.runId);
        state.cancelPending = true;
        updateRibbonStatus("STOPPING — CONFIRMING", "stop");
        api("/api/vibe/run/" + state.runId + "/cancel", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ reason: "Stopped by user" }),
        }).then(function (data) {
            var acknowledged = data && (
                data.success === true ||
                data.status === "success" ||
                data.status === "cancelled" ||
                data.status === "canceled" ||
                String(data.state || "").toLowerCase() === "cancelled" ||
                String(data.state || "").toLowerCase() === "canceled"
            );
            if (String(state.runId) !== requestedRunId) return;
            if (!acknowledged) {
                state.cancelPending = false;
                uiMsg("⚠️ The runner did not confirm the stop request. The run remains active; retry Stop.");
                updateRibbonStatus("STOP NOT CONFIRMED", "error");
                return;
            }
            uiMsg("⏳ Stop request accepted — waiting for the runner to report cancellation.");
            updateRibbonStatus("STOP REQUESTED — CONFIRMING", "stop");
            pollRun();
        }).catch(function () {
            if (String(state.runId) !== requestedRunId) return;
            state.cancelPending = false;
            uiMsg("⚠️ Stop request failed or timed out. The run remains active; retry Stop.");
            updateRibbonStatus("STOP NOT CONFIRMED", "error");
        });
        runClosePreview();
    }

    init();

    var _origPollRun = pollRun;
    pollRun = function () {
        _origPollRun();
        updateRibbonStatus(state.paused ? "PAUSED" : transportStatus(), state.paused ? "paused" : undefined);
    };

    window.VibeRun = {
        start: start,
        focus: runFocus,
        onProgress: onProgress,
        preview: previewProject,
        play: play,
        deploy: deploy,
        pause: pause,
        stop: runStop,
    };
    window.VibeTransport = {
        play: play,
        deploy: deploy,
        pause: pause,
        stop: runStop,
        hasActiveRun: hasActiveRun,
    };
