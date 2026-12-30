
    // Browser can display a static Website without provisioning a VM.
    // Run and executable Apps still require the normal readiness checks.
    function browserDestination(pid, kind) {
        if (kind !== "website") return startDevVm(pid);
        var path = "/api/vibe/projects/" + encodeURIComponent(pid) + "/serve/index.html?preview=static";
        var branch = branchSelect().value;
        return vibeAuthFetch(path, { method: "HEAD", redirect: "error" }).then(function (response) {
            if (String(S.projectId() || "") !== String(pid) || !selectionReady() || branchSelect().value !== branch) return null;
            if (response.status === 404) return startDevVm(pid);
            if (!response.ok || !/^text\/html(?:;|$)/i.test(response.headers.get("content-type") || "")) {
                throw new Error("HTTP " + response.status);
            }
            return { url: window.location.origin + path };
        });
    }

    function build() {
        if (document.getElementById("vibeShellToolbar")) return;
        var container = document.getElementById("vibeWindow");
        if (!container) return;

        var bar = toolbarEl("div", "vibe-shell-toolbar vibe-shell-tb-grid");
        bar.id = "vibeShellToolbar";
        bar.setAttribute("role", "toolbar");
        bar.setAttribute("aria-label", "Vibe commands");

        var runGroup = toolbarEl("div", "vibe-shell-tb-group vibe-shell-tb-run-group");
        runGroup.appendChild(buildButton("Run", "Run", openPreview, "vibe-shell-tb-run"));
        var stopButton = buildButton(
            window.gbT ? window.gbT("vibe-run-stop-agent", "Stop agent") : "Stop agent",
            "Stop", stopActiveRun, "vibe-shell-tb-stop");
        stopButton.id = "vibeStopBtn";
        stopButton.dataset.vibeStopRun = "1";
        stopButton.hidden = true;
        runGroup.appendChild(stopButton);
        bar.appendChild(runGroup);

        var deployGroup = toolbarEl("div", "vibe-shell-tb-group vibe-shell-tb-deploy-group");
        deployGroup.appendChild(buildButton("Deploy", "Deploy", deployProject, "vibe-shell-tb-deploy"));
        bar.appendChild(deployGroup);

        var selectors = toolbarEl("div", "vibe-shell-tb-group vibe-shell-tb-selectors");

        var projWrap = toolbarEl("label", "vibe-shell-tb-field");
        projWrap.appendChild(toolbarEl("span", "vibe-shell-tb-field-label", "Project"));
        var sel = toolbarEl("select", "vibe-shell-project-select");
        sel.id = "vibeShellProjectSelect";
        sel.title = "Active project";
        sel.setAttribute("aria-label", "Active project");
        sel.disabled = true;
        sel.appendChild(toolbarEl("option", null, "Loading…"));
        sel.addEventListener("change", onProjectChange);
        projWrap.appendChild(sel);
        selectors.appendChild(projWrap);

        var brWrap = toolbarEl("label", "vibe-shell-tb-field");
        brWrap.appendChild(toolbarEl("span", "vibe-shell-tb-field-label", "Branch"));
        var brSel = document.createElement("select");
        brSel.id = "vibeShellBranchSelect";
        brSel.className = "vibe-shell-project-select vibe-shell-branch-select";
        brSel.title = "Active branch";
        brSel.setAttribute("aria-label", "Active branch");
        brSel.disabled = true;
        brSel.appendChild(toolbarEl("option", null, "—"));
        brSel.addEventListener("change", onBranchChange);
        brWrap.appendChild(brSel);
        selectors.appendChild(brWrap);
        bar.appendChild(selectors);

        var cmds = toolbarEl("div", "vibe-shell-tb-group vibe-shell-tb-cmds");
        var mcpLabel = window.gbT ? window.gbT("vibe-mcp-toolbar", "MCP") : "MCP";
        var defs = [
            ["New Project", "New Project", function () { if (window.VibeNewProject) window.VibeNewProject.open(); else if (window.VibeWindows) window.VibeWindows.openNewProject(); }, "vibe-shell-tb-new"],
            ["Browser", "Browser", function () {
                if (projectTransitionBlocked()) return;
                var pid = S.projectId();
                var name = S.projectName();
                if (pid && name && selectedProjectKind() === "bot") {
                    openBotChat(name, "test");
                    return;
                }
                if (!pid) {
                    if (typeof flashHint === "function") {
                        flashHint(vibeShellT("vibe-run-select-project", "SELECT A PROJECT FIRST"));
                    }
                    return;
                }
                browserDestination(pid, selectedProjectKind())
                    .then(function (vm) {
                        if (!vm || String(S.projectId() || "") !== String(pid) || !selectionReady()) return;
                        openBrowser(vm.url);
                    })
                    .catch(function (error) {
                        showRunFailure(name || S.projectName(), error, pid);
                    });
            }, null],
            ["Editor", "Editor", function () {
                if (projectTransitionBlocked()) return;
                var pid = S.projectId();
                if (!pid) {
                    if (typeof flashHint === "function") flashHint(vibeShellT("vibe-run-select-project", "SELECT A PROJECT FIRST"));
                    return;
                }
                openSharedApp("editor", { project: pid });
            }, null],
            ["Canvas", "Canvas", function () { if (window.VibeWindows) window.VibeWindows.openCanvas(); }, null],
            ["Chat", "Chat", function () { if (projectTransitionBlocked()) return; openChat(); }, null],
            ["Terminal", "Terminal", function () { if (projectTransitionBlocked()) return; openTerminal(); }, "vibe-shell-tb-terminal"],
            ["Database", "Database", function () { if (window.VibeDialogs) window.VibeDialogs.open("db", "Database Schema"); }, null],
            ["Knowledge Graph", "Knowledge Graph", function () { if (window.VibeWindows) window.VibeWindows.openGraph(); }, null],
            ["Properties", "Properties", function () { if (projectTransitionBlocked()) return; openProjectInfo(); }, "vibe-shell-tb-info"],
            ["Run Logger", "Runner Log", openRunnerLog, null],
            ["Source Control", "Source Control", function () { if (projectTransitionBlocked()) return; openCommit(); }, null],
            ["Members", "Members", function () { if (window.VibeWindows) window.VibeWindows.openMembers(); }, null],
            [mcpLabel, "MCP", function () { if (window.VibeShell && VibeShell.palettes) VibeShell.palettes.open("vibe-palette-mcp"); }, "vibe-shell-tb-mcp"],
        ];
        defs.forEach(function (d, i) {
            var btn = buildButton(d[0], d[1], d[2], d[3]);
            if (d[3] === "vibe-shell-tb-mcp") {
                btn.setAttribute("data-gb-command", "vibe.mcp");
                if (window.GBCommands && typeof window.GBCommands.decorate === "function") {
                    window.GBCommands.decorate(btn);
                }
            }
            btn.style.gridColumn = String((i % 4) * 2 + 1);
            btn.style.gridRow = String(Math.floor(i / 4) + 1);
            cmds.appendChild(btn);
        });
        for (var s = 0; s < 3; s++) {
            var sep = toolbarEl("span", "vibe-shell-tb-sep vibe-shell-tb-sep3");
            sep.setAttribute("aria-hidden", "true");
            sep.style.gridColumn = String(s * 2 + 2);
            sep.style.gridRow = "1 / 4";
            cmds.appendChild(sep);
        }
        bar.appendChild(cmds);

        function refreshCommandState() {
            var hasProject = !!S.projectId();
            var kind = selectedProjectKind();
            var branch = document.getElementById("vibeShellBranchSelect");
            var branchReady = !!(branch && !branch.disabled && branch.value);
            var identityPending = !!projectIdentityPending &&
                String(projectIdentityPending) === String(S.projectId() || "");
            var busy = document.body.classList.contains("vibe-shell-busy");
            var branchLoading = document.body.classList.contains("vibe-branch-loading");
            var frozen = busy || branchLoading || identityPending;
            var ready = hasProject && branchReady && !frozen &&
                (typeof selectionReady === "function" ? selectionReady() : true);
            var generating = typeof activeProjectRunGenerating === "function" && activeProjectRunGenerating();
            bar.classList.toggle("vibe-shell-generating", generating);
            Array.prototype.forEach.call(bar.querySelectorAll(".vibe-shell-tb-btn"), function (b) {
                if (b.classList.contains("vibe-shell-tb-stop")) return;
                if (b.classList.contains("vibe-shell-tb-new") || b.classList.contains("vibe-shell-tb-closeall") || b.classList.contains("vibe-shell-tb-mcp")) {
                    b.disabled = busy || branchLoading;
                    if (b.disabled) b.classList.add("vibe-shell-tb-disabled");
                    else b.classList.remove("vibe-shell-tb-disabled");
                    return;
                }
                var conflicts = generating &&
                    (b.classList.contains("vibe-shell-tb-run") || b.classList.contains("vibe-shell-tb-deploy"));
                b.disabled = !ready || conflicts;
                b.classList.toggle("vibe-shell-tb-disabled", !ready || conflicts);
                if (b.classList.contains("vibe-shell-tb-run") || b.classList.contains("vibe-shell-tb-deploy")) {
                    b.setAttribute("aria-disabled", b.disabled ? "true" : "false");
                }
            });
            if (typeof syncRunStopControls === "function") syncRunStopControls();
            Array.prototype.forEach.call(bar.querySelectorAll(".vibe-shell-tb-btn"), function (b) {
                var labelEl = b.querySelector(".vibe-shell-tb-label");
                if (!labelEl) return;
                if (labelEl.textContent === "Browser" && kind === "bot") {
                    labelEl.textContent = "Bot";
                    b.title = "Open the bot conversation (TEST)";
                } else if (labelEl.textContent === "Bot" && kind !== "bot") {
                    labelEl.textContent = "Browser";
                    b.title = "Browser";
                }
            });
            if (frozen) return;
            var terminal = bar.querySelector(".vibe-shell-tb-terminal");
            if (terminal) {
                var terminalKindDisabled = kind === "website" || kind === "bot";
                var noTerminal = !ready || terminalKindDisabled;
                terminal.disabled = noTerminal;
                terminal.classList.toggle("vibe-shell-tb-disabled", noTerminal);
                terminal.title = terminalKindDisabled ? "No terminal for this project kind" : "Terminal";
            }
        }

        function selectedProjectKind() {
            if (typeof vibeProjectKindForSelection === "function") {
                return vibeProjectKindForSelection();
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
        bar.__selectedProjectKind = selectedProjectKind;
        bar.__refreshCommandState = refreshCommandState;
        refreshCommandState();
        document.addEventListener("gb:vibe-project", refreshCommandState);
        document.addEventListener("gb:vibe-project-created", refreshCommandState);


        var closeGroup = toolbarEl("div", "vibe-shell-tb-group vibe-shell-tb-close-group");
        var closeBtn = toolbarEl("button", "vibe-shell-tb-btn vibe-shell-tb-closeall");
        closeBtn.type = "button";
        closeBtn.title = "Close all vibe windows";
        closeBtn.innerHTML = '<span class="vibe-shell-tb-icon" aria-hidden="true">' + (window.GBIcons ? window.GBIcons.html("close", 13) : "") + '</span>';
        closeBtn.addEventListener("click", function () {
            if (window.VibeWindows && typeof window.VibeWindows.closeVibeSubwindows === "function") {
                window.VibeWindows.closeVibeSubwindows();
            }
        });
        closeGroup.appendChild(closeBtn);
        bar.appendChild(closeGroup);

        var ribbon = container.querySelector(".vibe-ribbon");
        if (ribbon) ribbon.style.display = "none";

        var body = container.querySelector(".vibe-body");
        if (body && body.parentNode) {
            body.parentNode.insertBefore(bar, body);
        } else {
            container.insertBefore(bar, container.firstChild);
        }

        var statusBarTimer = setInterval(function () {
            var src = document.getElementById("vibeRibbonStatus");
            if (!src) return;
            var text = String(src.textContent || "").trim();
            if (!text) {
                if (window.GBStatus && typeof window.GBStatus.set === "function") {
                    window.GBStatus.set("vibe", {
                        state: "idle",
                        text: "Ready",
                        busy: false,
                        progress: null,
                    });
                } else {
                    var idleEl = document.querySelector("#window-vibe .window-statusbar-status");
                    if (idleEl) {
                        idleEl.textContent = "";
                        idleEl.dataset.state = "idle";
                    }
                }
                return;
            }
            var state = src.dataset && src.dataset.state ? src.dataset.state
                : /running|execut/i.test(text) ? "running"
                : /paus|approv/i.test(text) ? "paused"
                : /fail|error|stop/i.test(text) ? "failed"
                : "idle";
            if (window.GBStatus && typeof window.GBStatus.set === "function") {
                window.GBStatus.set("vibe", {
                    state: state,
                    text: text,
                    busy: state === "running",
                    progress: state === "running" ? { indeterminate: true, label: text } : null,
                });
            } else {
                var statusEl = document.querySelector("#window-vibe .window-statusbar-status");
                if (!statusEl) return;
                statusEl.textContent = text;
                statusEl.dataset.state = state;
            }
            document.dispatchEvent(new CustomEvent("gb:vibe-status", { detail: { status: text, state: state } }));
        }, 800);
        if (bar && bar.__statusBarTimer && typeof bar.__statusBarTimer === "number") clearInterval(bar.__statusBarTimer);
        bar.__statusBarTimer = statusBarTimer;

        loadProjects();
        document.addEventListener("gb:vibe-project", function (event) {
            var detail = (event && event.detail) || {};
            var source = detail.source || "";
            var pid = String(S.projectId() || "");
            if (source !== "list") {
                projectIdentityPending = pid;
                if (source === "create" || !source) {
                    loadProjects();
                } else if (pid && !findKnownProject(pid)) {
                    loadProjects();
                }
                loadBranches();
            }
            syncProjectSelect();
            syncQuickProjectsExternal();
            refreshCommandState();
        });
        document.addEventListener("gb:vibe-run-finished", function (e) {
            var detail = (e && e.detail) || {};
            if (detail.project && typeof openProjectApp === "function") {
                openProjectApp(detail.project);
            }
            document.dispatchEvent(new CustomEvent("gb:vibe-app-refresh", { detail: detail }));
        });
        document.addEventListener("gb:vibe-project-created", function () {
            syncProjectSelect();
            syncQuickProjectsExternal();
            refreshCommandState();
        });
    }

    window.VibeShell.toolbar = {
        build: build,
        loadProjects: loadProjects,
        loadBranches: loadBranches,
        reconcileCreatedProject: reconcileCreatedProject,
        projectKindForSelection: vibeProjectKindForSelection,
        selectionPending: selectionPending,
        selectionReady: selectionReady,
        openTerminal: openTerminal,
        openBrowser: openBrowser,
        openProjectApp: openProjectApp,
        openChat: openChat,
        openBotChat: openBotChat,
        openCommit: openCommit,
        openPreview: openPreview,
        deployProject: deployProject,
        stopDevVm: stopDevVm,
        stopActiveRun: stopActiveRun,
        pausePreview: pausePreview,
        closePreview: closePreview,
        flashHint: flashHint,
        setBusy: setBusy,
        icons: ICONS,
    };
