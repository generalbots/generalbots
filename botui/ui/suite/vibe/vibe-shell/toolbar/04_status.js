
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
            .then(function (r) { return r.json(); })
            .then(function (data) {
                if (data && data.success && data.url) {
                    return { url: data.url, vm: true, container: data.container };
                }
                throw new Error((data && data.error) || "dev VM run failed");
            });
    }

    function toolbarSetVibeStatus(text, state) {
        var el = document.getElementById("vibeRibbonStatus");
        if (el) {
            el.textContent = text || "";
            el.className = "vibe-ribbon-status" + (state === "running" ? " running" : state === "failed" ? " failed" : "");
            el.style.display = text ? "" : "none";
        }
        if (window.GBStatus && typeof window.GBStatus.set === "function") {
            window.GBStatus.set("vibe", {
                state: state || "idle",
                text: text || "Ready",
                busy: state === "running",
                progress: state === "running" ? { indeterminate: true, label: text || "" } : null,
            });
        } else {
            var statusEl = document.querySelector("#window-vibe .window-statusbar-status");
            if (statusEl) {
                statusEl.textContent = text || "";
                statusEl.dataset.state = state || "idle";
            }
        }
        document.dispatchEvent(new CustomEvent("gb:vibe-status", {
            detail: { status: text || "", state: state || "idle" },
        }));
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
        if (typeof window.currentProjectKind !== "undefined" && window.currentProjectKind) {
            return String(window.currentProjectKind).toLowerCase();
        }
        var pid = S.projectId();
        if (pid) {
            var p = knownProjects.find(function (x) {
                var id = x.project_id || x.id;
                return id != null && String(id) === String(pid);
            });
            if (p && p.project_type) return String(p.project_type).toLowerCase();
        }
        return "";
    }

    function pausePreview() {
        var transport = window.VibeTransport;
        if (transport && typeof transport.pause === "function") {
            transport.pause();
            return;
        }
        flashHint("NO RUN TO PAUSE");
    }

    function closePreview() {
        var transport = window.VibeTransport;
        if (transport && typeof transport.hasActiveRun === "function" && transport.hasActiveRun()) {
            transport.stop();
        }
        var mgr = wm();
        if (mgr && mgr.getWindow && mgr.getWindow("browser")) {
            mgr.close("browser");
        }
        setRunVisual(false);
        flashHint("STOPPED");
    }

    function deployProject() {
        var projectId = S.projectId();
        if (!projectId) {
            try {
                var savedId = localStorage.getItem("gb-vibe-project-id");
                var savedName = localStorage.getItem("gb-vibe-project-name");
                if (savedId && typeof applyProjectSelection === "function") {
                    var match = knownProjects.find(function (p) {
                        var pid = p.project_id || p.id;
                        return pid != null && String(pid) === String(savedId);
                    });
                    applyProjectSelection(match || { project_id: savedId, name: savedName || "" }, false);
                    projectId = savedId;
                }
            } catch (_e) {   }
        }
        if (!projectId) {
            flashHint("SELECT A PROJECT FIRST");
            var sel = projectSelect();
            if (sel) sel.focus();
            return;
        }
        var selectedProject = knownProjects.find(function (project) {
            var id = project.project_id || project.id;
            return id != null && String(id) === String(projectId);
        });
        var projectName = (selectedProject && selectedProject.name) || S.projectName();
        setRunVisual(true);
        flashHint("DEPLOYING " + String(projectName).toUpperCase() + " TO PRODUCTION");
        var poll = setInterval(function () {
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

