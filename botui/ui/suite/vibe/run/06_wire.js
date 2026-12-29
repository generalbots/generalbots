

    var runDockRoot = null;
    var runDockObserver = null;
    var runDockDocumentWired = false;
    var runDockListeners = [];

    function listenRunDock(target, type, handler) {
        if (!target) return;
        target.addEventListener(type, handler);
        runDockListeners.push({ target: target, type: type, handler: handler });
    }

    function releaseRunDockListeners() {
        runDockListeners.forEach(function (entry) {
            entry.target.removeEventListener(entry.type, entry.handler);
        });
        runDockListeners = [];
    }

    function runDockIsClosing(root) {
        if (!root || !root.isConnected) return true;
        var win = root.closest(".window-element-glass, .window-element");
        return !!(win && win.classList.contains("closing"));
    }

    function activeRunDockRoot() {
        var roots = Array.prototype.slice.call(document.querySelectorAll("#vibeRunDock"));
        for (var i = roots.length - 1; i >= 0; i--) {
            if (!runDockIsClosing(roots[i])) return roots[i];
        }
        return null;
    }

    function mountRunDock(root) {
        if (!root) return;
        if (runDockRoot === root && root.dataset.runDockMounted === "1") {
            refreshRunDockView();
            return;
        }
        if (runDockRoot && runDockRoot !== root) releaseRunDock();
        if (root.dataset.runDockMounted === "1") return;
        root.dataset.runDockMounted = "1";
        runDockRoot = root;
        bindRunDock(root);
        refreshRunDockView();
        loadRuns();
        loadSessions();
        loadTeams();
        if (window.VibeRunReview && typeof window.VibeRunReview.mount === "function") {
            window.VibeRunReview.mount(root);
        }
        if (window.VibeRunContext && typeof window.VibeRunContext.refresh === "function") {
            window.VibeRunContext.refresh();
        }
    }

    function refreshRunDockView() {
        if (state.run) {
            renderRunCard();
            renderEventLog();
            syncExecOverlay();
            if (state.run.state === "running" || state.run.state === "pending" ||
                state.run.state === "awaiting_approval") {
                startPolling();
                startTicker();
            } else {
                freezeElapsed();
            }
        } else {
            renderEventLog();
            renderTodoBoard();
        }
        if (typeof reconcileRunVisuals === "function") reconcileRunVisuals();
    }

    function releaseRunDock() {
        stopPolling();
        stopTicker();
        if (state.teamTimer) {
            clearInterval(state.teamTimer);
            state.teamTimer = null;
        }
        if (typeof cancelRunHistoryLoad === "function") cancelRunHistoryLoad();
        releaseRunDockListeners();
        if (window.VibeRunReview && typeof window.VibeRunReview.unmount === "function") {
            window.VibeRunReview.unmount();
        }
        if (runDockRoot) {
            delete runDockRoot.dataset.runDockMounted;
        }
        runDockRoot = null;
    }

    function unmountRunDock() {
        releaseRunDock();
    }

    function bindRunDock(root) {
        var toggle = root.querySelector("#vibeRunDockToggle");
        if (toggle) {
            listenRunDock(toggle, "click", function () {
                var dock = root.querySelector("#vibeRunDock");
                if (!dock) return;
                var collapsed = dock.classList.toggle("collapsed");
                var dockArrow = root.querySelector("#vibeRunDockArrow");
                if (dockArrow) {
                    dockArrow.innerHTML = window.GBIcons
                        ? window.GBIcons.html(collapsed ? "chevronRight" : "chevronDown", 13) : "";
                }
            });
        }
        root.querySelectorAll("[data-rd-collapse]").forEach(function (h) {
            if (h.dataset.collapseBound === "1") return;
            h.dataset.collapseBound = "1";
            function act(event) {
                if (event.type === "keydown" && event.key !== "Enter" && event.key !== " ") return;
                event.preventDefault();
                var wrapId = h.getAttribute("data-rd-collapse");
                var wrap = wrapId ? root.querySelector("#" + wrapId) : null;
                if (!wrap) return;
                var open = wrap.style.display !== "none";
                wrap.style.display = open ? "none" : "";
                h.setAttribute("aria-expanded", open ? "false" : "true");
                var arrow = h.querySelector(".vibe-rd-arrow");
                if (arrow) {
                    arrow.innerHTML = window.GBIcons
                        ? window.GBIcons.html(open ? "chevronRight" : "chevronDown", 13) : "";
                }
            }
            listenRunDock(h, "click", act);
            listenRunDock(h, "keydown", act);
        });
        var previewBtn = root.querySelector("#vibePreviewBtn");
        if (previewBtn) listenRunDock(previewBtn, "click", previewProject);
        var runStopBtn = root.querySelector("#vibeRunStopBtn");
        if (runStopBtn) {
            listenRunDock(runStopBtn, "click", function () {
                if (typeof stopActiveRun === "function") stopActiveRun();
            });
        }
    }

    function wireDocument() {
        if (runDockDocumentWired) return;
        runDockDocumentWired = true;
        document.addEventListener("gb:vibe-run", function (e) {
            if (e.detail && e.detail.run_id) runFocus(e.detail.run_id);
        });
        document.addEventListener("gb:vibe-project", function () {
            if (runDockRoot && runDockRoot === activeRunDockRoot()) loadRuns();
        });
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
        document.addEventListener("gb-window-close", function (event) {
            var id = event && event.detail && event.detail.id;
            if (id === "vibe-run" || id === "vibe") unmountRunDock();
        });
    }

    function observeRunDock() {
        if (runDockObserver || typeof MutationObserver !== "function") return;
        function check() {
            var root = activeRunDockRoot();
            if (root && root !== runDockRoot) mountRunDock(root);
        }
        runDockObserver = new MutationObserver(function () {
            check();
        });
        runDockObserver.observe(document.body, { childList: true, subtree: true });
        check();
    }

    function wire() {
        wireDocument();
        observeRunDock();
    }

    function init() {
        wire();
    }

    var CANCEL_REQUEST_TIMEOUT_MS = 15000;
    var CANCEL_CONFIRM_TIMEOUT_MS = 30000;
    var cancelRequestSeq = 0;

    function cancelTimer(fn, ms) {
        var timer = setTimeout(fn, ms);
        if (timer && typeof timer.unref === "function") timer.unref();
        return timer;
    }

    function selectedProjectKey() {
        return String((typeof activeProjectId === "function" ? activeProjectId() : "") || "");
    }

    function runMatchesSelection(info) {
        if (!info || String(state.runId || "") !== String(info.runId)) return false;
        var project = selectedProjectKey();
        if (info.projectId && project && String(info.projectId) !== project) return false;
        if (state.run && state.run.project_id && project && String(state.run.project_id) !== project) return false;
        return true;
    }

    function closeCancelInfo(info, phase, error) {
        if (!info || info.closed) return;
        info.closed = true;
        info.phase = phase;
        if (error) info.error = error;
        if (info.timer) {
            clearTimeout(info.timer);
            info.timer = null;
        }
        if (info.confirmTimer) {
            clearTimeout(info.confirmTimer);
            info.confirmTimer = null;
        }
    }

    function refreshCancelUi(info) {
        if (typeof syncRunStopControls === "function") syncRunStopControls();
        if (info && runMatchesSelection(info) && typeof renderRunCard === "function") renderRunCard();
    }

    function markCancelError(info, message) {
        if (!info || info.closed) return;
        closeCancelInfo(info, "error", message || vibeT("vibe-run-stop-failed", "Could not stop the run"));
        var selected = runMatchesSelection(info);
        refreshCancelUi(null);
        if (!selected) return;
        updateRibbonStatus(vibeT("vibe-run-stop-failed", "Could not stop the run"), "error");
        var suffix = message ? ": " + message : "";
        uiMsg("\u26A0\uFE0F " + vibeT("vibe-run-stop-failed", "Could not stop the run") + suffix);
    }

    function observeRunForCancellation(run) {
        if (!run || !run.run_id) return;
        var runId = String(run.run_id);
        var info = state.cancelRequests[runId];
        if (!info) {
            if (typeof syncRunStopControls === "function") syncRunStopControls();
            return;
        }
        if (info.projectId && run.project_id && String(run.project_id) !== String(info.projectId)) return;
        var runState = String(run.state || "").toLowerCase();
        if (isTerminalRunState(runState)) {
            if (!info.closed) closeCancelInfo(info, "confirmed");
            delete state.cancelRequests[runId];
            if (typeof syncRunStopControls === "function") syncRunStopControls();
            return;
        }
        if (!info.closed && info.phase === "pending" && runMatchesSelection(info)) {
            if (typeof syncRunStopControls === "function") syncRunStopControls();
        }
    }

    function armConfirmTimeout(info) {
        if (info.confirmTimer) clearTimeout(info.confirmTimer);
        info.confirmTimer = cancelTimer(function () {
            if (state.cancelRequests[info.runId] !== info || info.closed) return;
            markCancelError(info, vibeT("vibe-run-stop-confirm-timeout",
                "Cancellation was requested, but the run is still active"));
        }, CANCEL_CONFIRM_TIMEOUT_MS);
    }

    function localRunApi(path, opts) {
        if (typeof api === "function") return api(path, opts);
        return Promise.resolve({ success: false, error: "api_unavailable" });
    }

    function runStop() {
        var runId = state.runId ? String(state.runId) : "";
        if (!runId) {
            updateRibbonStatus(vibeT("vibe-run-no-run-stop", "No run to stop"), "hint");
            return Promise.resolve({ success: false, error: "no_active_run" });
        }
        var existing = cancelInfo(runId);
        if (existing && !existing.closed && existing.phase === "pending") {
            return existing.responsePromise || Promise.resolve({ success: false, pending: true, runId: runId });
        }
        var runState = state.run ? String(state.run.state || "").toLowerCase() : "";
        var selectedProject = selectedProjectKey();
        var projectId = String((state.run && state.run.project_id) || selectedProject || "");
        if (state.run && selectedProject && projectId && selectedProject !== projectId) {
            updateRibbonStatus(vibeT("vibe-run-stop-failed", "Could not stop the run"), "error");
            return Promise.resolve({ success: false, error: "project_mismatch" });
        }
        /* When the run was reopened or created by the wizard, the selected ID
         * can be known before the first GET has populated state.run. Send the
         * cancellation and let the server report already_terminal truthfully. */
        if (state.run && !isActiveRunState(runState)) {
            updateRibbonStatus(vibeT("vibe-run-already-finished", "Run already finished"), "hint");
            return Promise.resolve({ success: false, error: "already_terminal", state: runState });
        }
        state.paused = false;
        var info = {
            runId: runId,
            projectId: projectId,
            phase: "pending",
            startedAt: Date.now(),
            token: ++cancelRequestSeq,
            closed: false,
            responsePromise: null,
            timer: null,
            confirmTimer: null
        };
        state.cancelRequests[runId] = info;
        refreshCancelUi(info);
        updateRibbonStatus("\u23F3 " + vibeT("vibe-run-stopping", "Stopping…"), "running");

        var request = localRunApi("/api/vibe/run/" + encodeURIComponent(runId) + "/cancel", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ reason: "Stopped by user", project_id: projectId || null })
        });
        var timedOut = false;
        var timeoutPromise = new Promise(function (resolve) {
            info.timer = cancelTimer(function () {
                timedOut = true;
                resolve({ __timed_out: true });
            }, CANCEL_REQUEST_TIMEOUT_MS);
        });
        info.responsePromise = Promise.race([request, timeoutPromise]).then(function (data) {
            if (info.timer) {
                clearTimeout(info.timer);
                info.timer = null;
            }
            if (state.cancelRequests[runId] !== info || info.closed) {
                return { success: false, stale: true };
            }
            if (timedOut || (data && data.__timed_out)) {
                var timeoutMessage = vibeT("vibe-run-stop-timeout",
                    "Stop request timed out — the run is still active");
                markCancelError(info, timeoutMessage);
                return { success: false, error: timeoutMessage, timeout: true };
            }
            if (data && data.http_status >= 400) {
                var httpError = data.error || ("HTTP " + data.http_status);
                markCancelError(info, httpError);
                return { success: false, error: httpError, http_status: data.http_status };
            }
            if (!data || data.success !== true) {
                var errorText = (data && (data.error || data.message)) ||
                    vibeT("vibe-run-stop-failed", "Could not stop the run");
                markCancelError(info, errorText);
                return { success: false, error: errorText };
            }
            armConfirmTimeout(info);
            refreshCancelUi(info);
            if (runMatchesSelection(info) && typeof pollRun === "function") pollRun();
            return { success: true, pending: true, runId: runId };
        }).catch(function (error) {
            if (info.timer) {
                clearTimeout(info.timer);
                info.timer = null;
            }
            var message = (error && error.message) ||
                vibeT("vibe-run-stop-failed", "Could not stop the run");
            markCancelError(info, message);
            return { success: false, error: message };
        });
        return info.responsePromise;
    }

    function hasActiveRun() {
        return !!(state.runId && state.run && isActiveRunState(state.run.state));
    }

    function transportStatus() {
        if (!state.runId || !state.run) return "IDLE";
        if (isCancelPending(state.runId)) return vibeT("vibe-run-stopping", "Stopping…").toUpperCase();
        var status = String(state.run.state || "").toUpperCase();
        return status === "PENDING" ? "ACTIVE" : status;
    }

    function pauseRun() {
        if (!hasActiveRun()) {
            updateRibbonStatus(vibeT("vibe-run-no-run-stop", "No run to stop"), "hint");
            return Promise.resolve({ ok: false, error: "no_active_run" });
        }
        state.paused = false;
        updateRibbonStatus(vibeT("vibe-run-pause-unavailable",
            "Pause is not supported — use Stop agent"), "hint");
        return Promise.resolve({ ok: false, error: "pause_unavailable" });
    }

    init();

    var _origPollRun = typeof pollRun === "function" ? pollRun : function () {};
    pollRun = function () {
        _origPollRun();
        updateRibbonStatus(isCancelPending(state.runId)
            ? vibeT("vibe-run-stopping", "Stopping…").toUpperCase()
            : transportStatus());
    };

    var _playFallback = typeof playRun === "function" ? playRun : pauseRun;
    var _retryFallback = typeof retryRun === "function" ? retryRun : _playFallback;
    var _deployFallback = typeof deployRun === "function" ? deployRun : pauseRun;
    window.VibeRun = {
        start: typeof start === "function" ? start : function () {
            return Promise.resolve({ ok: false, error: "start_unavailable" });
        },
        focus: typeof runFocus === "function" ? runFocus : function () {},
        onProgress: typeof onProgress === "function" ? onProgress : function () {},
        preview: typeof previewProject === "function" ? previewProject : function () {},
        play: _playFallback,
        retry: _retryFallback,
        deploy: _deployFallback,
        pause: pauseRun,
        stop: runStop,
        current: function () {
            if (!state.runId && !state.run) return null;
            if (state.run) return state.run;
            return { run_id: String(state.runId) };
        },
        currentRunId: function () {
            return state.runId ? String(state.runId) : "";
        }
    };
    window.VibeTransport = {
        play: window.VibeRun.play,
        retry: window.VibeRun.retry,
        deploy: window.VibeRun.deploy,
        pause: pauseRun,
        stop: runStop,
        cancel: runStop,
        hasActiveRun: hasActiveRun,
        isStopping: function () { return isCancelPending(state.runId); },
        cancelState: cancelInfo
    };
    if (typeof syncRunStopControls === "function") syncRunStopControls();
