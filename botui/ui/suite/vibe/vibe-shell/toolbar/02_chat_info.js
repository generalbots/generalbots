
    var CHAT_BOOK_DIRECTIVE =
        "@botbook/src/10-configuration-deployment/config-csv.md";
    function openChat() {
        if (typeof projectTransitionBlocked === "function" && projectTransitionBlocked()) return;
        var pid = S.projectId();
        var selected = pid && typeof findKnownProject === "function" ? findKnownProject(pid) : null;
        var name = (selected && selected.name) || S.projectName();
        var kind = String(
            (selected && selected.project_type) ||
            (window.VibeShell && window.VibeShell.toolbar &&
                typeof window.VibeShell.toolbar.projectKindForSelection === "function" &&
                window.VibeShell.toolbar.projectKindForSelection()) ||
            (typeof window.currentProjectKind !== "undefined" && window.currentProjectKind) ||
            (function () { try { return localStorage.getItem("gb-vibe-project-kind") || ""; } catch (e) { return ""; } })()
        ).toLowerCase();
        if (pid && name && kind === "bot") {
            openBotChat(name, null);
            return;
        }
        var message =
            pid && name && String(name) !== "vibe"
                ? "@" + name
                : CHAT_BOOK_DIRECTIVE;
        openSharedApp("chat", { message: message });
    }

    function openBotChat(projectName, env) {
        var slug = String(projectName || "").toLowerCase().replace(/\s+/g, "-");
        var params = {
            bot: env === "production" ? slug : slug + "-test",
            botTest: slug + "-test",
            botProd: slug,
            botEnv: env || "test",
            botLabel: projectName,
        };
        if (env === "production") {
            params.bot = slug;
        }
        openSharedApp("chat", params);
    }

    function openCommit() {
        if (typeof projectTransitionBlocked === "function" && projectTransitionBlocked()) return;
        var pid = S.projectId();
        if (!pid) {
            if (typeof flashHint === "function") flashHint(vibeShellT("vibe-run-select-project", "SELECT A PROJECT FIRST"));
            return;
        }
        if (window.VibeDialogs) {
            window.VibeDialogs.open("git", "Source Control");
            return;
        }
        openSharedApp("editor", { project: pid });
    }

    function openPreview() {
        var projectId = S.projectId();
        if (!projectId) {
            flashHint(vibeShellT("vibe-run-select-project", "SELECT A PROJECT FIRST"));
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
        var projectName = (selectedProject && selectedProject.name) || S.projectName();
        var kind = String((selectedProject && selectedProject.project_type) || resolvedProjectKind()).toLowerCase();
        var isBot = kind === "bot";
        var targetId = String(projectId);
        function stillSelected() {
            return String(S.projectId() || "") === targetId &&
                (typeof selectionReady !== "function" || selectionReady());
        }

        bringVibeToFront();
        setBusy(true, vibeShellT("vibe-run-starting", "Starting {project}…", { project: projectName }));
        toolbarSetVibeStatus(
            vibeShellT("vibe-run-provisioning", "Starting {project} — provisioning the dev VM…", { project: projectName }),
            "running",
            projectId
        );

        var finished = false;
        function endBusy() { if (!finished) { finished = true; setBusy(false); } }

        startDevVm(projectId)
            .then(function (vm) {
                if (!stillSelected()) {
                    endBusy();
                    return;
                }
                if (isBot) {
                    updateBusyLabel(vibeShellT("vibe-run-opening-bot", "Opening the bot window (TEST)…"));
                    toolbarSetVibeStatus(
                        vibeShellT("vibe-run-bot-running", "{project} is running — opening the TEST conversation…", { project: projectName }),
                        "running",
                        projectId
                    );
                    D.api("/api/vibe/projects/" + encodeURIComponent(projectId) + "/bot/run-test", { method: "POST" })
                        .catch(function () {   })
                        .finally(function () {
                            if (!stillSelected()) {
                                endBusy();
                                return;
                            }
                            openBotChat(projectName, "test");
                            setRunVisual(true);
                            endBusy();
                            flashHint(vibeShellT("vibe-run-bot-hint", "BOT {project} (TEST) IS RUNNING", { project: String(projectName).toUpperCase() }));
                        });
                    return;
                }
                updateBusyLabel(vibeShellT("vibe-run-opening-browser", "Opening the app in the browser…"));
                openBrowser(vm.url);
                setRunVisual(true);
                toolbarSetVibeStatus(
                    vibeShellT("vibe-run-running-status", "Running {project} on the dev VM", { project: projectName }),
                    "running",
                    projectId
                );
                endBusy();
                flashHint(vibeShellT("vibe-run-running-hint", "RUNNING {project} ON THE DEV VM", { project: String(projectName).toUpperCase() }));
            })
            .catch(function (error) {
                if (!stillSelected()) {
                    endBusy();
                    showRunFailure(projectName, error, projectId);
                    return;
                }
                if (isBot) {
                    openBotChat(projectName, "test");
                    setRunVisual(true);
                    toolbarSetVibeStatus(vibeShellT("vibe-run-bot-unavailable", "TEST conversation opened (dev VM unavailable)"), "running", projectId);
                    endBusy();
                    flashHint(vibeShellT("vibe-run-bot-no-vm-hint", "NO DEV VM — OPENED TEST CONVERSATION"));
                    return;
                }
                endBusy();
                showRunFailure(projectName, error, projectId);
            });
    }

    function openProjectInfo() {
        var pid = S.projectId();
        if (!pid) {
            flashHint("SELECT A PROJECT FIRST");
            var sel = projectSelect();
            if (sel) sel.focus();
            return;
        }
        if (window.VibeWindows && typeof window.VibeWindows.openProjectInfo === "function") {
            window.VibeWindows.openProjectInfo();
            return;
        }
        if (typeof window.showProjectInfo === "function") {
            var match = knownProjects.find(function (p) {
                var id = p.project_id || p.id;
                return id != null && String(id) === String(pid);
            });
            window.showProjectInfo(match || {
                id: pid,
                name: pid,
                project_type: window.currentProjectKind || "",
            });
        }
    }

    function deleteSelectedProject() {
        var pid = S.projectId();
        if (!pid) {
            flashHint("SELECT A PROJECT FIRST");
            var sel = projectSelect();
            if (sel) sel.focus();
            return;
        }
        var match = knownProjects.find(function (p) {
            var id = p.project_id || p.id;
            return id != null && String(id) === String(pid);
        });
        if (typeof window.deleteProject === "function") {
            window.deleteProject(match || { project_id: pid, name: pid });
        } else if (typeof window.VibeAgents !== "undefined" && typeof window.VibeAgents.deleteProject === "function") {
            window.VibeAgents.deleteProject(match || { project_id: pid, name: pid });
        }
    }
