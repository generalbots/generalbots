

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

    function pollRun() {
        var requestedRunId = String(state.runId || "");
        var requestedRevision = state.viewRevision;
        if (!requestedRunId) return;
        api("/api/vibe/run/" + requestedRunId).then(function (data) {
            if (!data || !data.run_id) return;
            if (state.runId !== requestedRunId || state.viewRevision !== requestedRevision) {
                if (window.VibeRunArchive && typeof window.VibeRunArchive.record === "function") {
                    window.VibeRunArchive.record(data);
                }
                return;
            }
            var changed = !state.run || String(data.state) !== String(state.run.state);
            state.run = data;
            if (["completed", "failed", "cancelled", "canceled"].indexOf(String(data.state).toLowerCase()) !== -1) {
                state.cancelPending = false;
            }
            renderRunCard();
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
            if (!state.loadedPipeline) loadPipeline(requestedRunId, requestedRevision);
            if (data.state === "running") {
                api("/api/vibe/events/" + requestedRunId).then(function (ev) {
                    if (state.runId !== requestedRunId || state.viewRevision !== requestedRevision) return;
                    var list = null;
                    if (ev && Array.isArray(ev.events)) list = ev.events;
                    else if (Array.isArray(ev)) list = ev;
                    if (!list) return;
                    var changed = list.length !== state.events.length;
                    state.events = list;
                    renderSources(requestedRunId, requestedRevision);
                    if (changed) renderEventLog();
                });
            }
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
        var events = state.events.slice(-40);
        if (!events.length) return;
        var existing = box.querySelectorAll("[data-ev-id]").length;
        if (existing === events.length) return;  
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
            if (label === "tool_call_started") { icon = "⚙️"; label = "running " + (e.tool_name || "tool"); }
            else if (label === "tool_call_completed") { icon = e.success === false ? "⚠️" : "✅"; label = (e.success === false ? "failed " : "done ") + (e.tool_name || "tool"); }
            else if (label === "tool_call_failed") { icon = "⚠️"; label = "failed " + (e.tool_name || "tool"); }
            else if (label === "run_started") { icon = "▶️"; label = "run started"; }
            else if (label === "run_completed") { icon = "🏁"; label = "run completed"; }
            else if (label === "run_failed") { icon = "❌"; label = "run failed"; }
            else if (label === "approval_requested") { icon = "⏸"; label = "approval requested"; }
            else if (label === "approval_granted") { icon = "🔓"; label = "approved"; }
            else if (label === "approval_denied") { icon = "🚫"; label = "denied"; }
            if (e.error) label += " — " + String(e.error).substring(0, 120);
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
