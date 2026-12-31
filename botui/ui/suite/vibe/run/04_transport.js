

    function runFocus(runId, opts) {
        if (!runId) return;
        if (state.runId && String(state.runId) !== String(runId) && typeof snapshotOutput === "function") {
            snapshotOutput(activeProjectId());
        }
        state.viewRevision += 1;
        state.runId = String(runId);
        state.run = null;
        state.metrics = null;
        state.events = [];
        state.loadedPipeline = false;
        state.pipelineMode = "";
        state.pipelineKey = "";
        state.pipeline = null;
        state.progress = 0;
        state.phase = "planning";
        state.stageDone = {};
        state.stageStates = {};
        state.stageActive = null;
        state.currentOperation = "";
        state.runWaitCondition = "";
        state.pollStale = false;
        state.pollStaleFor = "";
        clearRunCardDisplay();
        var card = q("vibeRunCard");
        if (card) card.classList.add("visible");
        setText("vibeRunId", "RUN " + shortRunId(state.runId));
        setText("vibeRunState", vibeT("vibe-run-loading", "LOADING"));
        updateRibbonStatus(vibeT("vibe-run-loading", "LOADING"), "running");
        var dock = q("vibeRunDockState");
        if (dock) {
            dock.textContent = vibeT("vibe-run-loading", "LOADING");
            dock.className = "vibe-chip state-pending";
        }
        renderRunCard();
        renderEventLog();
        renderTodoBoard();
        if (typeof syncRunStopControls === "function") syncRunStopControls();
        if (typeof syncExecOverlay === "function") syncExecOverlay();
        if (typeof reconcileRunVisuals === "function") reconcileRunVisuals();
        state.paused = false;
        if (typeof document !== "undefined" && typeof document.dispatchEvent === "function" &&
            typeof CustomEvent !== "undefined") {
            document.dispatchEvent(new CustomEvent("gb:vibe-run-context", {
                detail: { run_id: String(runId), project_id: activeProjectId() }
            }));
        }
        startPolling();
        startTicker();
        if (!opts || opts.skipLists !== true) {
            loadRuns();
            loadSessions();
        }
    }


    function start(intent, opts) {
        opts = opts || {};
        uiMsg("🔄 Starting Vibe run: " + intent.substring(0, 80) + "…");
        var pid = null;
        if (typeof currentProjectId !== "undefined" && currentProjectId) pid = currentProjectId;
        var pname = null;
        if (typeof currentProject !== "undefined" && currentProject) pname = currentProject;
        var activeBotName =
            (typeof vibeBotName !== "undefined" && vibeBotName) ||
            window.__INITIAL_BOT_NAME__ ||
            "default";
        var body = {
            intent: intent,
            bot_id: activeBotName !== "default" && typeof vibeBotId !== "undefined" && vibeBotId
                ? vibeBotId
                : null,
            use_case: state.useCase,
            auto_approve: true,
            pipeline_mode: opts.pipeline_mode || null,
            project_id: pid,
            project_name: pname,
        };
        return api("/api/vibe/run", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(body),
        }).then(function (data) {
            if (data.success && data.run_id) {
                var dockState = q("vibeRunDockState");
                if (dockState) {
                    dockState.textContent = "ACTIVE";
                    dockState.className = "vibe-chip state-running";
                }
                runFocus(data.run_id);
                return { ok: true, run_id: data.run_id };
            }
            var err = data.error || ("HTTP " + (data.http_status || "?"));
            uiMsg("⚠️ Vibe run API unavailable (" + err + ") — falling back to autotask flow.");
            var dockIdle = q("vibeRunDockState");
            if (dockIdle) {
                dockIdle.textContent = "IDLE";
                dockIdle.className = "vibe-chip state-pending";
            }
            throw new Error(err);
        });
    }

    function retry(fn, key) {
        var n = (retry.count[key] = (retry.count[key] || 0) + 1);
        if (n < 30) setTimeout(fn, 1000);
    }
    retry.count = {};


    function runWorkspaceServeUrl(projectId, project) {
        // A VM-backed app can contain index.html even when its server failed.
        // Only an explicit Website may skip runtime preview readiness.
        if (!projectId || !project || project.project_type !== "website") return Promise.resolve(null);
        return api("/api/vibe/projects/" + encodeURIComponent(projectId) + "/files")
            .then(function (data) {
                if (!data || data.success === false || !Array.isArray(data.files) ||
                    !data.files.includes("index.html")) return null;
                return window.location.origin + "/api/vibe/projects/" + encodeURIComponent(projectId) + "/serve/index.html";
            })
            .catch(function () { return null; });
    }

    function probeSandboxStatus(url) {
        var path = sandboxStatusPath(url);
        if (!path) return Promise.resolve(null);
        return api(path).then(function (data) {
            return vibeStaleReason(data);
        }).catch(function (error) {
            window.gbLogError ? gbLogError(error, "probeSandboxStatus") : console.error("probeSandboxStatus", error);
            return null;
        });
    }

    var previewTab = null;
    var previewRequest = 0;

    function runClosePreview() {
        var tab = previewTab;
        previewTab = null;
        if (tab && !tab.window.closed) {
            tab.window.close();
            uiMsg("⛔ Preview closed.");
        }
    }

    function previewProject() {
        var projectId = typeof currentProjectId !== "undefined" ? currentProjectId : null;
        if (!projectId) {
            uiMsg("⚠️ Select a project before opening Preview App.");
            return;
        }
        if (!previewTab || previewTab.window.closed) {
            var previewWindow = window.GBOpen.popup("about:blank");
            if (!previewWindow) {
                uiMsg("⚠️ Allow pop-ups to open the project preview.");
                return;
            }
            previewWindow.opener = null;
            previewWindow.document.body.innerHTML = "<p style='font-family:system-ui;padding:24px'>Resolving project preview…</p>";
            previewTab = { window: previewWindow, hasPreview: false };
        } else {
            previewTab.window.focus();
        }
        var tab = previewTab;
        var request = ++previewRequest;
        function isCurrent() {
            return previewTab === tab && request === previewRequest && !tab.window.closed;
        }
        api("/api/vibe/projects/" + encodeURIComponent(projectId)).then(function (projectData) {
            if (projectData && projectData.success === false) throw new Error(projectData.error || vibeT("vibe-browser-project-lookup-failed", "Project lookup failed"));
            var project = projectData && projectData.project;
            return runWorkspaceServeUrl(projectId, project).then(function (url) {
                if (url) return url;
                var env = (project && project.environment) || "development";
                return api("/api/vibe/projects/" + encodeURIComponent(projectId) + "/preview?env=" + encodeURIComponent(env));
            }).then(function (data) {
                if (typeof data === "string") return data;
                if (data && data.success === false) throw new Error(data.error || vibeT("vibe-browser-no-preview", "No preview is available"));
                var payload = data && data.data ? data.data : data;
                var url = payload && payload.preview_url;
                if (!url || (String(url).indexOf("http://") !== 0 && String(url).indexOf("https://") !== 0)) {
                    var stale = vibeStaleLabel(vibeStaleReason(payload || data));
                    throw new Error(stale || "No live preview is available yet. Deploy the project first.");
                }
                return url;
            });
        }).then(function (url) {
            return probeSandboxStatus(url).then(function (reason) {
                if (reason) throw new Error(vibeStaleLabel(reason));
                return url;
            });
        }).then(function (url) {
            if (!isCurrent()) return;
            tab.window.location.href = url;
            tab.hasPreview = true;
            uiMsg("🌐 Preview opened: " + url);
            return null;
        }).catch(function (err) {
            if (!isCurrent()) return;
            if (!tab.hasPreview) {
                tab.window.close();
                previewTab = null;
            }
            uiMsg("⚠️ Preview unavailable: " + err);
        });
    }

    function showDoneDeeplink(data, isDeploy, runId) {
        if (typeof vibeSafeMsg !== "function") return;
        var guardKey = "vibeDoneLink:" + (runId || state.runId || "anon");
        if (window.sessionStorage && sessionStorage.getItem(guardKey)) return;
        if (window.sessionStorage) sessionStorage.setItem(guardKey, "1");
        var pid = String(data.project_id || "");
        var name = String(data.project_name || "");
        var label = name ? "@" + name : "the app";
        var attr = vibeRunEsc(pid).replace(/"/g, "&quot;");
        var nameAttr = vibeRunEsc(name).replace(/"/g, "&quot;");
        var msg;
        if (isDeploy) {
            msg = "✅ Run completed — <a href=\"#\" data-vibe-open-prod=\"" + attr +
                "\" data-vibe-open-prod-name=\"" + nameAttr +
                "\" style=\"color:var(--id-accent-text,#84d669);text-decoration:underline\">open " + vibeRunEsc(label) +
                "</a> in a new tab (production).";
        } else {
            msg = "✅ Run completed — <a href=\"#\" data-vibe-open-app=\"" + attr +
                "\" style=\"color:var(--id-accent-text,#84d669);text-decoration:underline\">open " + vibeRunEsc(label) +
                "</a> in the Browser window (click to refresh).";
        }
        vibeSafeMsg("system", msg);
    }

    function openProdTab(projectName, projectId, runId) {
        var guardKey = "vibeDeployTabOpened:" + (runId || "anon");
        if (window.sessionStorage && sessionStorage.getItem(guardKey)) return;
        var slug = String(projectName || "").toLowerCase().replace(/[^a-z0-9-]+/g, "-").replace(/^-+|-+$/g, "");
        var host = (window.location.hostname || "").split(".").slice(-2).join(".");
        var direct = slug ? "https://" + slug + "." + host + "/" : null;
        var w = window.GBOpen.popup("about:blank");
        if (w) { try { w.opener = null; } catch (e) { window.gbLogError ? gbLogError(e, "openProdTab") : console.error("openProdTab", e); } }
        if (!w) {
            if (typeof vibeSafeMsg === "function") {
                vibeSafeMsg("system", "⚠️ Deploy finished — allow pop-ups to open " + (direct || "your app") + ".");
            }
            return;
        }
        if (window.sessionStorage) sessionStorage.setItem(guardKey, "1");
        w.document.body.innerHTML = "<p style='font-family:system-ui;padding:24px'>Opening deployed app…</p>";
        if (direct) { w.location.href = direct; return; }
        if (!projectId) {
            w.close();
            if (typeof vibeSafeMsg === "function") {
                vibeSafeMsg("system", "✅ Deploy finished — open your app at its public URL.");
            }
            return;
        }
        api("/api/vibe/projects/" + encodeURIComponent(projectId) + "/preview?env=production")
            .then(function (data) {
                var payload = data && data.data ? data.data : data;
                var url = payload && payload.preview_url;
                if (url && /^https?:/i.test(String(url))) { w.location.href = url; return; }
                w.close();
                if (typeof vibeSafeMsg === "function") {
                    vibeSafeMsg("system", "✅ Deploy finished — no public URL reported for the app.");
                }
            })
            .catch(function () {
                w.close();
                if (typeof vibeSafeMsg === "function") {
                    vibeSafeMsg("system", "✅ Deploy finished — could not resolve the public URL.");
                }
            });
    }

    function playRun() {
        state.paused = false;
        if (typeof hasActiveRun === "function" && hasActiveRun()) {
            updateRibbonStatus(transportStatus(), "running");
            if (window.VibeWindows && typeof window.VibeWindows.openRunDock === "function") {
                window.VibeWindows.openRunDock();
            }
            return Promise.resolve({ ok: true, run_id: state.runId, active: true });
        }
        if (typeof start !== "function") {
            return Promise.resolve({ ok: false, error: "start_unavailable" });
        }
        var projectName = typeof currentProject !== "undefined" && currentProject ? String(currentProject) : "";
        var intent = vibeT("vibe-review-run-project", "Run project") + (projectName ? " " + projectName : "");
        return start(intent, { auto_approve: true }).then(function (result) {
            updateRibbonStatus(vibeT("vibe-run-status-running", "RUNNING"), "running");
            if (window.VibeWindows && typeof window.VibeWindows.openRunDock === "function") {
                window.VibeWindows.openRunDock();
            }
            var pid = typeof currentProjectId !== "undefined" ? currentProjectId : null;
            if (pid && window.VibeShell && window.VibeShell.toolbar &&
                typeof window.VibeShell.toolbar.openProjectApp === "function") {
                window.VibeShell.toolbar.openProjectApp(pid);
            }
            return result || { ok: true };
        }).catch(function (error) {
            updateRibbonStatus(vibeT("vibe-run-status-start-failed", "START FAILED"), "error");
            return { ok: false, error: (error && error.message) || "start failed" };
        });
    }

    function retryRun() {
        state.paused = false;
        var current = state.run;
        var canRetry = state.runId && current &&
            (current.state === "failed" || current.state === "cancelled");
        if (!canRetry) return playRun();
        return api("/api/vibe/run/" + encodeURIComponent(state.runId) + "/retry", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: "{}"
        }).then(function (data) {
            if (data && data.success && data.run_id) {
                runFocus(data.run_id);
                if (window.VibeWindows && typeof window.VibeWindows.openRunDock === "function") {
                    window.VibeWindows.openRunDock();
                }
                return { ok: true, run_id: data.run_id };
            }
            return playRun();
        }).catch(function () { return playRun(); });
    }

    function deployRun() {
        if (typeof hasActiveRun === "function" && hasActiveRun()) {
            var activeMsg = vibeT("vibe-run-run-in-progress",
                "A run is already active — stop it before deploying.");
            uiMsg(activeMsg);
            updateRibbonStatus(activeMsg, "hint");
            return Promise.resolve({ ok: false, error: "run_active" });
        }
        if (typeof start !== "function") {
            return Promise.resolve({ ok: false, error: "start_unavailable" });
        }
        var projectName = typeof currentProject !== "undefined" && currentProject ? String(currentProject) : "";
        var intent = vibeT("vibe-review-deploy-project", "Deploy…") + (projectName ? " " + projectName : "");
        uiMsg("\uD83D\uDE80 " + intent);
        return start(intent, { pipeline_mode: "deploy", auto_approve: true }).then(function (result) {
            updateRibbonStatus(vibeT("vibe-run-status-deploying", "DEPLOYING"), "running");
            if (window.VibeWindows && typeof window.VibeWindows.openRunDock === "function") {
                window.VibeWindows.openRunDock();
            }
            return result || { ok: true };
        }).catch(function (error) {
            updateRibbonStatus(vibeT("vibe-run-deploy-failed", "DEPLOY FAILED"), "error");
            return { ok: false, error: (error && error.message) || "deploy failed" };
        });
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
