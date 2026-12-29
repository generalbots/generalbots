    function historyUsageLabel(run) {
        // Session records can contain the raw run rather than the API summary.
        if (run.run_id && state.run && run.run_id === state.run.run_id) run = state.run;
        if (isPollStale(run) && !isTerminalRunState(run.state)) {
            return vibeT("vibe-run-tool-calls-stale", "tool calls stale");
        }
        return Number.isSafeInteger(run.tool_call_count) && run.tool_call_count >= 0
            ? run.tool_call_count + " " + vibeT("vibe-run-calls", "calls") + tokenUsageLabel(run)
            : vibeT("vibe-run-calls-unknown", "calls —");
    }

    function syncHistoryUsage(run) {
        if (!run.run_id) return;
        var label = historyUsageLabel(run);
        ["vibeRunsList", "vibeSessionsList"].forEach(function (id) {
            var list = q(id);
            if (!list) return;
            list.querySelectorAll("[data-run], [data-session-run]").forEach(function (row) {
                var runId = row.getAttribute("data-run") || row.getAttribute("data-session-run");
                if (runId !== run.run_id) return;
                var count = row.querySelector("[data-run-usage]");
                if (count && count.textContent !== label) count.textContent = label;
            });
        });
    }


    function loadSessions() {
        var list = q("vibeSessionsList");
        if (!list) {
            retry(loadSessions, "sessions");
            return;
        }
        api("/api/vibe/sessions").then(function (data) {
            var sessions = (data && data.success && Array.isArray(data.sessions)) ? data.sessions : [];
            if (!sessions.length) {
                list.innerHTML = '<div class="vibe-rd-empty">No sessions yet.</div>';
                return;
            }
            list.innerHTML = sessions.slice(0, 6).map(function (s) {
                var runState = s.run ? s.run.state : "idle";
                var st = "Session " + String(s.session_id).substring(0, 4);
                var countLabel = s.run ? historyUsageLabel(s.run) : "";
                return '<div class="vibe-session-item" data-session-run="' + vibeRunEsc((s.run && s.run.run_id) || "") + '">' +
                    '<span class="vibe-chip ' + chipState(runState) + '">' + vibeRunEsc(runState) + "</span>" +
                    '<span class="meta" title="' + vibeRunEsc(s.intent) + '">' + vibeRunEsc(s.intent || st) + "</span>" +
                    (countLabel ? '<span class="meta" data-run-usage style="flex:0">' + vibeRunEsc(countLabel) + "</span>" : "") +
                    '<button type="button" data-resume="' + vibeRunEsc(s.session_id) + '">Resume</button>' +
                    '<button type="button" data-fork="' + vibeRunEsc(s.session_id) + '">Fork</button>' +
                    "</div>";
            }).join("");
            list.querySelectorAll("[data-resume]").forEach(function (b) {
                b.addEventListener("click", function () {
                    resumeSession(b.getAttribute("data-resume"));
                });
            });
            list.querySelectorAll("[data-fork]").forEach(function (b) {
                b.addEventListener("click", function () {
                    forkSession(b.getAttribute("data-fork"));
                });
            });
        });
    }

    function resumeSession(sessionId) {
        uiMsg("🔄 Resuming session " + shortRunId(sessionId) + "…");
        api("/api/vibe/sessions/" + sessionId + "/resume", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: "{}",
        }).then(function (data) {
            if (data && data.success && data.run_id) {
                runFocus(data.run_id);
                uiMsg("✅ Session resumed — run " + shortRunId(data.run_id) + " active.");
            } else {
                uiMsg("⚠️ Resume failed: " + ((data && data.error) || "unknown"));
            }
        });
    }

    function forkSession(sessionId) {
        api("/api/vibe/sessions/" + sessionId + "/fork", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: "{}",
        }).then(function (data) {
            if (data && data.success) {
                uiMsg("🍴 Session forked.");
                loadSessions();
            } else {
                uiMsg("⚠️ Fork failed: " + ((data && data.error) || "unknown"));
            }
        });
    }



    var runsListSeq = 0;

    function cancelRunHistoryLoad() {
        runsListSeq += 1;
    }

    function runsListMessage(text, isError, retry) {
        var list = q("vibeRunsList");
        if (!list) return;
        list.textContent = "";
        var box = document.createElement("div");
        box.className = "vibe-rd-empty";
        if (isError) box.dataset.state = "error";
        box.setAttribute("role", "status");
        box.setAttribute("aria-live", "polite");
        var label = document.createElement("span");
        label.textContent = text;
        box.appendChild(label);
        if (retry) {
            var button = document.createElement("button");
            button.type = "button";
            button.className = "btn-secondary";
            button.textContent = vibeT("action-retry", "Retry");
            button.addEventListener("click", function () { loadRuns(); });
            box.appendChild(button);
        }
        list.appendChild(box);
    }

    function loadRuns() {
        var list = q("vibeRunsList");
        if (!list) return;
        var pid = activeProjectId();
        var sequence = ++runsListSeq;
        if (!pid) {
            runsListMessage(vibeT("vibe-run-history-select-project", "Select a project to see its run history."), false, null);
            return;
        }
        runsListMessage(vibeT("vibe-run-history-loading", "Loading runs…"), false, null);
        api("/api/vibe/runs?limit=8&project_id=" + encodeURIComponent(pid)).then(function (data) {
            if (sequence !== runsListSeq || String(activeProjectId() || "") !== String(pid)) return;
            if (!Array.isArray(data)) {
                runsListMessage(vibeT("vibe-run-history-unavailable", "Could not load run history."), true, true);
                return;
            }
            var runs = data.filter(function (r) {
                return r && (!r.project_id || String(r.project_id) === String(pid));
            });
            if (!runs.length) {
                runsListMessage(vibeT("vibe-run-history-empty", "No runs for this project yet."), false, null);
                return;
            }
            list.innerHTML = runs.map(function (r) {
                var chip = vibeStaleChip(vibeStaleReason(r)) || r.state;
                var countLabel = historyUsageLabel(r);
                var activeClass = state.runId && String(state.runId) === String(r.run_id) ? " active" : "";
                var errorText = r.error ? String(r.error) : "";
                var titleText = (r.intent || "run") + (errorText ? " — " + errorText : "");
                return '<div class="vibe-run-item' + activeClass + '" style="cursor:pointer" data-run="' + vibeRunEsc(r.run_id) + '" data-run-state="' + vibeRunEsc(r.state || "") + '" title="' + vibeRunEsc(titleText) + '">' +
                    '<span class="vibe-chip ' + chipState(r.state) + '">' + vibeRunEsc(chip) + "</span>" +
                    '<span class="meta" title="' + vibeRunEsc(titleText) + '">' + vibeRunEsc(r.intent || "run") + "</span>" +
                    (errorText ? '<span class="meta vibe-run-error" title="' + vibeRunEsc(errorText) + '">' + vibeRunEsc(errorText) + "</span>" : "") +
                    '<span class="meta" data-run-usage style="flex:0">' + vibeRunEsc(countLabel) + "</span>" +
                    "</div>";
            }).join("");
            list.querySelectorAll("[data-run]").forEach(function (el) {
                el.addEventListener("click", function () {
                    runFocus(el.getAttribute("data-run"));
                });
            });
            runs.forEach(function (r) {
                var rid = String(r.run_id);
                var st = String(r.state || "").toLowerCase();
                var prev = seenRunStates[rid];
                seenRunStates[rid] = st;
                if (st === "completed" && prev && prev !== "completed" && prev !== "failed" && prev !== "cancelled") {
                    announceRunFinished(r);
                }
            });
            if (!state.runId) {
                var active = runs.find(function (run) {
                    var runState = String(run.state || "").toLowerCase();
                    return runState === "running" || runState === "pending" || runState === "awaiting_approval";
                }) || runs[0];
                if (active && active.run_id) runFocus(active.run_id, { skipLists: true });
            }
        }).catch(function () {
            if (sequence !== runsListSeq || String(activeProjectId() || "") !== String(pid)) return;
            runsListMessage(vibeT("vibe-run-history-unavailable", "Could not load run history."), true, true);
        });
    }


    function startTeamPolling() {
        if (state.teamTimer) clearInterval(state.teamTimer);
        loadTeams();
        state.teamTimer = setInterval(loadTeams, 3000);
    }

    function loadTeams() {
        api("/api/vibe/teams").then(function (data) {
            var list = q("vibeTeamsList");
            if (!list) return;
            var teams = (data && data.success && Array.isArray(data.teams)) ? data.teams : [];
            if (!teams.length) {
                list.innerHTML = '<div class="vibe-rd-empty">No teams yet.</div>';
                return;
            }
            var anyRunning = false;
            list.innerHTML = teams.map(function (t) {
                if (t.status === "running") anyRunning = true;
                var chips = (t.members || []).map(function (m) {
                    var cls = m.state === "done" || m.state === "completed" ? "done"
                        : m.state === "failed" ? "failed"
                        : m.state === "pending" ? "" : "working";
                    var runTag = m.run_id ? " · " + shortRunId(m.run_id) : "";
                    return '<span class="vibe-member-chip ' + cls + '">' +
                        vibeRunEsc(m.name) + " · " + vibeRunEsc(m.state || "?") + runTag + "</span>";
                }).join("");
                return '<div class="vibe-team-card">' +
                    '<div class="vibe-team-head"><span>' + vibeRunEsc(t.name) + "</span>" +
                    '<span class="vibe-chip state-running" style="background:transparent;border:1px solid var(--border);color:var(--text-muted)">' + vibeRunEsc(t.status || "?") + "</span></div>" +
                    '<div class="vibe-member-chips">' + chips + "</div>" +
                    "</div>";
            }).join("");
            if (!anyRunning && state.teamTimer) {
                clearInterval(state.teamTimer);
                state.teamTimer = null;
            }
        });
    }


    function onProgress(eventData, raw) {
        if (!eventData) return;
        var step = eventData.step || eventData.event_type || "";
        var evRunId = eventData.run_id != null ? String(eventData.run_id) : "";
        var activeProject = String(activeProjectId() || "");
        var evProject = eventData.project_id != null ? String(eventData.project_id) : "";
        var terminalStep = (step === "completed" || step === "failed" || step === "cancelled") ? step : "";
        var belongsToSelectedRun = !!evRunId && !!state.runId && evRunId === String(state.runId);
        var belongsToSelectedProject = !evProject || !activeProject || evProject === activeProject;
        if (evRunId && terminalStep && !(belongsToSelectedRun && belongsToSelectedProject)) {
            var ownerKey = evProject && evProject !== activeProject ? evProject : "";
            if (ownerKey && projectOutputs[ownerKey] &&
                String(projectOutputs[ownerKey].runId || "") === evRunId) {
                var archived = projectOutputs[ownerKey];
                var archivedRun = archived.run || { run_id: evRunId, project_id: ownerKey };
                archived.run = Object.assign({}, archivedRun, { state: terminalStep });
                if (terminalStep === "failed" && eventData.message && !archived.run.error) {
                    archived.run.error = String(eventData.message);
                }
            } else {
                Object.keys(projectOutputs).forEach(function (key) {
                    if (key === activeProject) return;
                    var entry = projectOutputs[key];
                    if (!entry || String(entry.runId || "") !== evRunId) return;
                    var baseRun = entry.run || { run_id: evRunId, project_id: key };
                    entry.run = Object.assign({}, baseRun, { state: terminalStep });
                    if (terminalStep === "failed" && eventData.message && !entry.run.error) {
                        entry.run.error = String(eventData.message);
                    }
                });
            }
        }
        if (evProject && activeProject && evProject !== activeProject) return;
        if (state.run && state.run.project_id && activeProject &&
            String(state.run.project_id) !== activeProject) return;
        if (evRunId && (!state.runId || evRunId !== String(state.runId))) return;

        if (terminalStep && evRunId) {
            step = terminalStep;
            var terminalKey = String(evRunId) + "|" + String(step);
            if (!onProgress.terminalSeen) onProgress.terminalSeen = {};
            if (onProgress.terminalSeen[terminalKey]) return;
            onProgress.terminalSeen[terminalKey] = true;
            state.currentOperation = "";
            state.runWaitCondition = "";
            if (state.run && String(state.run.run_id || "") === evRunId) {
                state.run.state = step;
                if (step === "failed" && !state.run.error && eventData.message) {
                    state.run.error = String(eventData.message);
                }
                if (step === "failed" || step === "completed") {
                    state.run.waiting_condition = null;
                    state.run.current_operation = null;
                }
            }
            stopPolling();
            // Fetch the final snapshot/events once even when the terminal frame
            // arrived over the socket before the next poll tick.
            if (typeof pollRun === "function" && typeof api === "function") pollRun();
            if (typeof loadRuns === "function") loadRuns();
            if (typeof loadSessions === "function") loadSessions();
            if (typeof observeRunForCancellation === "function" && state.run) {
                observeRunForCancellation(state.run);
            }
            if (typeof syncExecOverlay === "function") syncExecOverlay();
            if (typeof reconcileRunVisuals === "function") reconcileRunVisuals();
            renderRunCard();
            var detail = eventData.message || "";
            var runCfg = (state.run && (state.run.config || state.run)) || {};
            var wasDeploy = runCfg.pipeline_mode === "deploy" || /publish|deploy/i.test(detail);
            if (step === "completed" && (runCfg.project_id || runCfg.project_name)) {
                showDoneDeeplink(runCfg, wasDeploy, evRunId);
            } else {
                var note;
                if (step === "completed") {
                    note = wasDeploy
                        ? "✅ Deploy finished — your app is published and ready at its public URL."
                        : "✅ Vibe agent finished — changes applied and ready to go.";
                } else if (step === "failed") {
                    note = "❌ Vibe run failed — " + (detail || "check the Runner Log for details.");
                } else {
                    note = "⏹ Vibe run cancelled.";
                }
                if (typeof vibeSafeMsg === "function") {
                    vibeSafeMsg("system", note);
                }
            }
            if (step === "completed" && wasDeploy) {
                openProdTab(
                    runCfg.project_name || (state.run && state.run.project_name) || "",
                    runCfg.project_id || (state.run && state.run.project_id) || "",
                    evRunId
                );
            }
        }

        var liveStage = parseLiveStageEvent(eventData);
        if (liveStage) {
            var liveOrder = Date.parse(eventData.timestamp || "");
            mergeStageState(liveStage.stageId, liveStage.status, liveStage.sequence, liveStage.error, liveStage.name,
                isNaN(liveOrder) ? undefined : liveOrder);
            recomputePipelineProgress();
            if (!(state.pipeline && Array.isArray(state.pipeline.stages) && state.pipeline.stages.length) &&
                typeof eventData.progress === "number") {
                var liveProgress = Math.min(100, Math.max(0, eventData.progress));
                if (state.run && ["running", "pending", "awaiting_approval"].indexOf(String(state.run.state)) !== -1) {
                    liveProgress = Math.min(99, liveProgress);
                }
                state.progress = liveProgress;
            }
            if (state.pipeline) renderPipelineStrip();
            renderRunCard();
        } else if (typeof eventData.progress === "number") {
            var nextProgress = Math.min(100, Math.max(0, eventData.progress));
            if (state.pipeline && Array.isArray(state.pipeline.stages) && state.pipeline.stages.length) {
                recomputePipelineProgress();
            } else {
                if (state.run && ["running", "pending", "awaiting_approval"].indexOf(String(state.run.state)) !== -1) {
                    nextProgress = Math.min(99, nextProgress);
                }
                state.progress = Math.max(state.progress, nextProgress);
            }
        } else if (eventData.current_step && eventData.total_steps) {
            state.progress = Math.max(state.progress, Math.round((eventData.current_step / eventData.total_steps) * 100));
        }

        var phase = phaseForStep(step);
        if (phase) state.phase = phase;
        if (step === "executing_tool" || String(step).indexOf("tool") === 0) {
            state.phase = "acting";
            state.runWaitCondition = "";
            var match = String(eventData.message || "").match(/Executing:\s*([^\s]+)/);
            if (match) state.currentOperation = match[1];
        } else if (step === "thinking" || step === "planning") {
            if (state.run && String(state.run.state || "") === "running") {
                state.currentOperation = "";
                state.runWaitCondition = "Waiting for model response";
            }
        } else if (step === "verifying") {
            state.currentOperation = "";
            state.runWaitCondition = "";
        }
        renderRunCard();
        if (String(step).indexOf("team:member:") === 0) {
            startTeamPolling();
        }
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
