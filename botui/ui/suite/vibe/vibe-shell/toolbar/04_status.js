
    function setRunVisual(running) {
        var bar = document.getElementById("vibeShellToolbar");
        if (bar) bar.classList.toggle("vibe-shell-running", running);
    }

    function previewOpen() {
        var mgr = wm();
        return !!(mgr && mgr.getWindow && mgr.getWindow("browser"));
    }

    function startDevVm(projectId) {
        return vibeAuthFetch("/api/vibe/projects/" + encodeURIComponent(projectId) + "/run", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({}),
        })
            .then(function (r) {
                // Fetch resolves for HTTP errors. Do not trust a success shaped
                // body from a gateway/error page as a ready development VM.
                if (!r || !r.ok) {
                    var error = new Error("HTTP " + (r && r.status || "?"));
                    error.phase = "provision";
                    throw error;
                }
                return r.json();
            })
            .then(function (data) {
                var previewUrl = data && typeof data.url === "string"
                    ? data.url.trim() : "";
                if (data && data.success && previewUrl) {
                    if (typeof noteDevVmStarted === "function") noteDevVmStarted(projectId, data);
                    return { url: previewUrl, vm: true, container: data.container, vm_id: data.vm_id };
                }
                var error = new Error((data && data.error) || vibeShellT("vibe-run-failed-generic", "The development run failed"));
                error.phase = (data && data.phase) || (data && data.success ? "preview" : "provision");
                throw error;
            });
    }

    var vibeAppStatusByProject = {};
    var vibeAgentStatusByProject = {};

    function vibeStatusProjectKey() {
        if (typeof activeProjectId === "function") {
            var active = activeProjectId();
            if (active) return String(active);
        }
        if (typeof window.currentProjectId !== "undefined" && window.currentProjectId) {
            return String(window.currentProjectId);
        }
        return "";
    }

    function normalizeVibeStatusState(state) {
        var s = String(state || "").toLowerCase();
        if (s === "error") return "failed";
        if (s === "ok" || s === "success") return "ok";
        if (s === "hint") return "idle";
        return s || "idle";
    }

    function applyVibeStatusSurfaces(text, state) {
        var label = text || "";
        var normalized = normalizeVibeStatusState(state);
        var el = document.getElementById("vibeRibbonStatus");
        if (el) {
            el.textContent = label;
            el.className = "vibe-ribbon-status" +
                (normalized === "running" ? " running" :
                    normalized === "failed" ? " failed" :
                    normalized === "paused" ? " paused" :
                    normalized === "ok" ? " ok" : "");
            el.style.display = label ? "" : "none";
            el.dataset.state = normalized;
        }
        if (window.GBStatus && typeof window.GBStatus.set === "function") {
            window.GBStatus.set("vibe", {
                state: normalized,
                text: label || "Ready",
                busy: normalized === "running",
                progress: normalized === "running" ? { indeterminate: true, label: label } : null,
            });
        } else {
            var statusEl = document.querySelector("#window-vibe .window-statusbar-status");
            if (statusEl) {
                statusEl.textContent = label;
                statusEl.dataset.state = normalized;
            }
        }
        document.dispatchEvent(new CustomEvent("gb:vibe-status", {
            detail: { status: label, state: normalized },
        }));
    }

    function renderVibeStatus() {
        var pid = vibeStatusProjectKey();
        var agent = pid ? vibeAgentStatusByProject[pid] : null;
        var app = pid ? vibeAppStatusByProject[pid] : null;
        var chosen = { text: "", state: "idle" };
        if (agent && agent.text) chosen = agent;
        else if (app && app.text) chosen = app;
        applyVibeStatusSurfaces(chosen.text, chosen.state);
    }

    function setVibeAgentStatus(text, state) {
        var pid = vibeStatusProjectKey();
        if (!pid) return;
        if (text) vibeAgentStatusByProject[pid] = { text: text, state: normalizeVibeStatusState(state) };
        else delete vibeAgentStatusByProject[pid];
        renderVibeStatus();
    }

    function clearVibeAgentStatus(projectId) {
        var pid = String(projectId || vibeStatusProjectKey() || "");
        if (pid) delete vibeAgentStatusByProject[pid];
        else vibeAgentStatusByProject = {};
        renderVibeStatus();
    }

    function toolbarSetVibeStatus(text, state, projectId) {
        var pid = String(projectId || vibeStatusProjectKey() || "");
        if (pid) {
            if (text) vibeAppStatusByProject[pid] = { text: text, state: normalizeVibeStatusState(state) };
            else delete vibeAppStatusByProject[pid];
        }
        renderVibeStatus();
    }

    function updateBusyLabel(text) {
        var ov = document.getElementById("vibeBusyOverlay");
        if (!ov) return;
        var b = ov.querySelector("b");
        if (b) b.textContent = text || "";
    }

    function bringVibeToFront() {
        var mgr = wm();
        if (!mgr) return;
        try {
            if (typeof mgr.focus === "function") { mgr.focus("vibe"); return; }
        } catch (e) {   }
        if (typeof mgr.focusWindow === "function") mgr.focusWindow("vibe");
    }

    function resolvedProjectKind() {
        if (window.VibeShell && window.VibeShell.toolbar &&
            typeof window.VibeShell.toolbar.projectKindForSelection === "function") {
            return window.VibeShell.toolbar.projectKindForSelection();
        }
        var pid = S.projectId();
        if (pid) {
            var p = typeof findKnownProject === "function" ? findKnownProject(pid) :
                knownProjects.find(function (x) {
                    var id = x.project_id || x.id;
                    return id != null && String(id) === String(pid);
                });
            if (p && p.project_type) return String(p.project_type).toLowerCase();
            if (window.currentProjectKind &&
                String(window.currentProjectKindProjectId || "") === String(pid)) {
                return String(window.currentProjectKind).toLowerCase();
            }
            return "";
        }
        if (typeof window.currentProjectKind !== "undefined" && window.currentProjectKind) {
            return String(window.currentProjectKind).toLowerCase();
        }
        return "";
    }

    function stopActiveRun() {
        var transport = window.VibeTransport;
        if (transport && typeof transport.stop === "function") {
            return transport.stop();
        }
        flashHint(vibeProjectsT("vibe-run-no-run-stop", "No run to stop").toUpperCase());
        return Promise.resolve({ success: false, error: "no_active_run" });
    }

    function pausePreview() {
        var transport = window.VibeTransport;
        if (transport && typeof transport.pause === "function") {
            transport.pause();
            return;
        }
        flashHint(vibeProjectsT("vibe-run-pause-unavailable",
            "Pause is not supported — use Stop agent").toUpperCase());
    }

    function closePreview() {
        var mgr = wm();
        if (mgr && mgr.getWindow && mgr.getWindow("browser")) {
            mgr.close("browser");
        }
        setRunVisual(false);
        flashHint(vibeProjectsT("vibe-run-preview-closed", "Preview closed").toUpperCase());
    }

    function deployProject() {
        var projectId = S.projectId();
        if (!projectId) {
            flashHint("SELECT A PROJECT FIRST");
            var sel = projectSelect();
            if (sel) sel.focus();
            return;
        }
        if (typeof projectTransitionBlocked === "function" && projectTransitionBlocked()) return;
        var selectedProject = (typeof findKnownProject === "function" && findKnownProject(projectId)) ||
            knownProjects.find(function (project) {
                var id = project.project_id || project.id;
                return id != null && String(id) === String(projectId);
            });
        if (!selectedProject) {
            flashHint("SELECT A PROJECT FIRST");
            var fallbackSel = projectSelect();
            if (fallbackSel) fallbackSel.focus();
            return;
        }
        var projectName = selectedProject.name || S.projectName();
        var targetId = String(projectId);
        setRunVisual(true);
        flashHint("DEPLOYING " + String(projectName).toUpperCase() + " TO PRODUCTION");
        var poll = setInterval(function () {
            if (String(S.projectId() || "") !== targetId) {
                clearInterval(poll);
                return;
            }
            var t = window.VibeTransport;
            var done = !t || typeof t.hasActiveRun !== "function" || !t.hasActiveRun();
            if (done) {
                clearInterval(poll);
                loadBranches();
            }
        }, 2500);
        var transport = window.VibeTransport;
        if (transport && typeof transport.deploy === "function") {
            transport.deploy();
            return;
        }
        if (window.VibeRun && typeof window.VibeRun.deploy === "function") {
            window.VibeRun.deploy();
        }
    }

    function openRunnerLog() {
        if (window.VibeWindows && window.VibeWindows.openRunDock) window.VibeWindows.openRunDock();
    }

    function syncBusyOverlayStop() {
        var overlay = document.getElementById("vibeBusyOverlay");
        if (!overlay) return;
        var button = document.getElementById("vibeBusyStopAgent");
        if (!button) {
            button = document.createElement("button");
            button.type = "button";
            button.id = "vibeBusyStopAgent";
            button.className = "vibe-btn vibe-run-stop-btn";
            button.dataset.vibeStopRun = "1";
            button.hidden = true;
            button.addEventListener("click", stopActiveRun);
            (overlay.firstElementChild || overlay).appendChild(button);
        }
        if (typeof syncRunStopControls === "function") syncRunStopControls();
    }

