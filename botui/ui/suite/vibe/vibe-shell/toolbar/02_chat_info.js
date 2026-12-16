
    var CHAT_BOOK_DIRECTIVE =
        "@botbook/src/10-configuration-deployment/config-csv.md";
    function openChat() {
        var pid = S.projectId();
        var name = S.projectName();
        var kind = String(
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
        if (window.VibeDialogs) {
            window.VibeDialogs.open("git", "Source Control");
            return;
        }
        openSharedApp("editor", {});
    }

    function openPreview() {
        var projectId = S.projectId();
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
        var kind = resolvedProjectKind();
        var isBot = kind === "bot";

        bringVibeToFront();
        setBusy(true, "Starting " + projectName + "…");
        toolbarSetVibeStatus("Starting " + projectName + " — provisioning the dev VM…", "running");

        var finished = false;
        function endBusy() { if (!finished) { finished = true; setBusy(false); } }

        startDevVm(projectId)
            .then(function (vm) {
                if (isBot) {
                    updateBusyLabel("Opening the bot window (TEST)…");
                    toolbarSetVibeStatus(projectName + " is running — opening the TEST conversation…", "running");
                    D.api("/api/vibe/projects/" + encodeURIComponent(projectId) + "/bot/run-test", { method: "POST" })
                        .catch(function () {   })
                        .finally(function () {
                            openBotChat(projectName, "test");
                            setRunVisual(true);
                            endBusy();
                            flashHint("BOT " + String(projectName).toUpperCase() + " (TEST) IS RUNNING");
                        });
                    return;
                }
                updateBusyLabel("Opening the app in the browser…");
                openBrowser(vm.url);
                setRunVisual(true);
                toolbarSetVibeStatus("Running " + projectName + " on the dev VM", "running");
                endBusy();
                flashHint("RUNNING " + String(projectName).toUpperCase() + " ON THE DEV VM");
            })
            .catch(function () {
                if (isBot) {
                    openBotChat(projectName, "test");
                    setRunVisual(true);
                    toolbarSetVibeStatus("TEST conversation opened (dev VM unavailable)", "running");
                    endBusy();
                    flashHint("NO DEV VM — OPENED TEST CONVERSATION");
                    return;
                }
                return workspaceServeUrl(projectId)
                    .then(function (url) {
                        if (url) return url;
                        return resolvePreviewUrl(projectId);
                    })
                    .then(function (url) {
                        updateBusyLabel("Opening the static preview…");
                        openBrowser(url);
                        setRunVisual(true);
                        toolbarSetVibeStatus("Running " + projectName + " (static preview — no VM)", "running");
                        endBusy();
                        flashHint("RUNNING " + String(projectName).toUpperCase() + " (STATIC PREVIEW — NO VM)");
                    })
                    .catch(function (err) {
                        setRunVisual(false);
                        openBrowser(null);
                        toolbarSetVibeStatus("Not running — deploy the project to view it", "failed");
                        endBusy();
                        flashHint((err && err.message ? err.message : "No preview available") + " — deploy the project to see your app");
                    });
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
