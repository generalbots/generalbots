
    var ICONS = {
        Terminal: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/></svg>',
        Browser: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/></svg>',
        Chat: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>',
        "Runner Log": '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20"/><path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z"/></svg>',
        "Knowledge Graph": '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="18" cy="5" r="3"/><circle cx="6" cy="12" r="3"/><circle cx="18" cy="19" r="3"/><line x1="8.59" y1="13.51" x2="15.42" y2="17.49"/><line x1="15.41" y1="6.51" x2="8.59" y2="10.49"/></svg>',
        Canvas: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="9" cy="9" r="2"/><path d="M21 15l-5-5L5 21"/></svg>',
        Metrics: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="18" y1="20" x2="18" y2="10"/><line x1="12" y1="20" x2="12" y2="4"/><line x1="6" y1="20" x2="6" y2="14"/></svg>',
        "Source Control": '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="6" cy="5" r="3"/><circle cx="6" cy="19" r="3"/><circle cx="18" cy="12" r="3"/><line x1="6" y1="8" x2="6" y2="16"/><line x1="8.59" y1="5.86" x2="15.42" y2="11.14"/><line x1="15.42" y1="12.86" x2="8.59" y2="18.14"/></svg>',
        Run: '<svg viewBox="0 0 24 24" fill="currentColor"><polygon points="6 3 20 12 6 21"/></svg>',
        Deploy: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 16.5c-1.5 1.26-2 5-2 5s3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09z"/><path d="M12 15l-3-3a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.35 22.35 0 0 1-4 2z"/><path d="M9 12H4s.55-3.03 2-4c1.62-1.08 5 0 5 0"/><path d="M12 15v5s3.03-.55 4-2c1.08-1.62 0-5 0-5"/></svg>',
        Pause: '<svg viewBox="0 0 24 24" fill="currentColor"><rect x="5" y="4" width="5" height="16"/><rect x="14" y="4" width="5" height="16"/></svg>',
        Stop: '<svg viewBox="0 0 24 24" fill="currentColor"><rect x="5" y="5" width="14" height="14"/></svg>',
        "New Project": '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/></svg>',
        Properties: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><line x1="12" y1="16" x2="12" y2="12"/><line x1="12" y1="8" x2="12.01" y2="8"/></svg>',
        Delete: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="3 6 5 6 21 6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/></svg>',
        Editor: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>',
        Members: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/></svg>',
        Database: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><ellipse cx="12" cy="5" rx="9" ry="3"/><path d="M21 12c0 1.66-4 3-9 3s-9-1.34-9-3"/><path d="M3 5v14c0 1.66 4 3 9 3s9-1.34 9-3V5"/></svg>',
        MCP: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="6" cy="6" r="2"/><circle cx="18" cy="6" r="2"/><circle cx="12" cy="18" r="2"/><path d="M8 6h8M7 8l4 8M17 8l-4 8"/></svg>',
    };

    function buildButton(label, iconKey, handler, extraCls) {
        var btn = toolbarEl("button", "vibe-shell-tb-btn" + (extraCls ? " " + extraCls : ""));
        btn.type = "button";
        btn.title = label;
        btn.innerHTML =
            '<span class="vibe-shell-tb-icon">' + (ICONS[iconKey] || iconKey) + "</span>" +
            '<span class="vibe-shell-tb-label">' + label + "</span>";
        btn.addEventListener("click", handler);
        return btn;
    }

    var hintTimer = null;

    function flashHint(text) {
        var bar = document.getElementById("vibeShellToolbar");
        if (!bar) return;
        var pill = document.getElementById("vibeShellHint");
        if (!pill) {
            pill = toolbarEl("div", "vibe-shell-hint");
            pill.id = "vibeShellHint";
            bar.appendChild(pill);
        }
        pill.textContent = text;
        pill.classList.add("show");
        if (hintTimer) clearTimeout(hintTimer);
        hintTimer = setTimeout(function () {
            pill.classList.remove("show");
        }, 3600);
    }

    function setBusy(busy, label) {
        var existing = document.getElementById("vibeBusyOverlay");
        if (busy) {
            if (!existing) {
                var ov = toolbarEl("div", "vibe-busy-overlay");
                ov.id = "vibeBusyOverlay";
                ov.style.cssText =
                    "position:fixed;inset:0;z-index:var(--z-top);display:flex;align-items:center;justify-content:center;" +
                    "background:color-mix(in srgb, var(--id-ink) 55%, transparent);backdrop-filter:blur(2px);cursor:progress;";
                ov.innerHTML =
                    '<div style="background:#141628;border:1px solid color-mix(in srgb, var(--id-surface-solid) 18%, transparent);border-radius: var(--id-radius-control);' +
                    'padding:22px 34px;text-align:center;color:var(--id-gray-100);font-size: var(--id-text-xs);' +
                    'box-shadow:0 14px 40px rgba(0,0,0,.5)">' +
                    '<div style="width:26px;height:26px;margin:0 auto 12px;border:3px solid color-mix(in srgb, var(--id-surface-solid) 20%, transparent);' +
                    'border-top-color:var(--id-accent-light);border-radius:50%;animation:vibe-busy-spin .8s linear infinite"></div>' +
                    "<b>" + (label || "Working…") + "</b></div>";
                if (!document.getElementById("vibeBusySpinStyle")) {
                    var style = toolbarEl("style", null);
                    style.id = "vibeBusySpinStyle";
                    style.textContent = "@keyframes vibe-busy-spin{to{transform:rotate(360deg)}}";
                    document.head.appendChild(style);
                }
                document.body.appendChild(ov);
            } else {
                existing.style.display = "flex";
            }
        } else if (existing) {
            existing.remove();
        }
        if (busy && typeof syncBusyOverlayStop === "function") syncBusyOverlayStop();
        document.body.classList.toggle("vibe-shell-busy", busy);
        var bar = document.getElementById("vibeShellToolbar");
        if (bar) {
            bar.classList.toggle("vibe-shell-busy", busy);
            if (typeof bar.__refreshCommandState === "function") bar.__refreshCommandState();
        }
    }

    var knownProjects = [];
    var projectsInFlight = null;
    var projectsLoaded = false;
    var branchLoadSequence = 0;
    var projectListSequence = 0;
    var pendingCreatedProject = null;
    var projectIdentityPending = "";

    function projectIdOf(project) {
        var raw = project && (project.project_id != null ? project.project_id : project.id);
        return raw == null ? "" : String(raw);
    }

    function findKnownProject(id) {
        if (!id) return null;
        var wanted = String(id);
        var match = knownProjects.find(function (project) {
            return projectIdOf(project) === wanted;
        });
        if (match) return match;
        if (pendingCreatedProject && projectIdOf(pendingCreatedProject) === wanted) {
            return pendingCreatedProject;
        }
        return null;
    }

    function selectionPending() {
        var pid = S.projectId();
        if (projectsInFlight && !projectsLoaded) return true;
        return !!pid && !!projectIdentityPending &&
            String(projectIdentityPending) === String(pid);
    }

    function selectionReady() {
        var pid = S.projectId();
        if (!pid) return false;
        if (selectionPending()) return false;
        if (document.body && document.body.classList.contains("vibe-branch-loading")) return false;
        var sel = projectSelect();
        if (!sel || String(sel.value || "") !== String(pid)) return false;
        var match = findKnownProject(pid);
        if (!match || !match.project_type) return false;
        var branch = branchSelect();
        if (!branch || branch.disabled || !branch.value) return false;
        return true;
    }

    function projectTransitionBlocked() {
        var pid = S.projectId();
        var loading = !!(projectsInFlight || !projectsLoaded);
        if (!pid) {
            if (!loading) return false;
            var loadingHint = typeof vibeProjectsT === "function"
                ? vibeProjectsT("vibe-project-transition", "Wait for the selected project to finish loading.")
                : "Wait for the selected project to finish loading.";
            if (typeof flashHint === "function") flashHint(loadingHint);
            return true;
        }
        if (selectionReady()) return false;
        var hint = typeof vibeProjectsT === "function"
            ? vibeProjectsT("vibe-project-transition", "Wait for the selected project to finish loading.")
            : "Wait for the selected project to finish loading.";
        if (typeof flashHint === "function") flashHint(hint);
        return true;
    }

    function vibeProjectKindForSelection() {
        var pid = S.projectId();
        if (pid) {
            var match = findKnownProject(pid);
            if (match && match.project_type) return String(match.project_type).toLowerCase();
            if (typeof window.currentProjectKind !== "undefined" &&
                window.currentProjectKind &&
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

    function ensureProjectOption(project) {
        var sel = projectSelect();
        var id = projectIdOf(project);
        if (!sel || !id) return;
        var found = false;
        Array.prototype.forEach.call(sel.options, function (opt) {
            if (String(opt.value) === id) found = true;
        });
        if (!found) {
            var opt = toolbarEl("option", null, project.name || project.project_type || "Unnamed project");
            opt.value = id;
            sel.appendChild(opt);
        }
        sel.disabled = false;
        Array.prototype.forEach.call(sel.options, function (option) {
            option.selected = String(option.value) === id;
        });
        if (String(sel.value) !== id) sel.value = id;
    }

    function reconcileCreatedProject(project) {
        var id = projectIdOf(project);
        if (!id) return;
        pendingCreatedProject = Object.assign({}, pendingCreatedProject || {}, project, {
            id: id,
            project_id: id
        });
        projectListSequence += 1;
        projectsInFlight = null;
        var index = knownProjects.findIndex(function (item) {
            return projectIdOf(item) === id;
        });
        if (index >= 0) knownProjects[index] = Object.assign({}, knownProjects[index], pendingCreatedProject);
        else knownProjects.push(pendingCreatedProject);
        ensureProjectOption(pendingCreatedProject);
        projectIdentityPending = id;
        var bar = document.getElementById("vibeShellToolbar");
        if (bar && typeof bar.__refreshCommandState === "function") bar.__refreshCommandState();
        syncQuickProjectsExternal();
    }

    function syncQuickProjectsExternal() {
        if (window.VibeRunContext && typeof window.VibeRunContext.syncProjects === "function") {
            window.VibeRunContext.syncProjects();
        }
    }

    function projectSelect() {
        return document.getElementById("vibeShellProjectSelect");
    }

    function projectsStatus() {
        var sel = projectSelect();
        if (!sel || !sel.parentNode) return null;
        var node = document.getElementById("vibeProjectsStatus");
        if (!node) {
            node = toolbarEl("span", "vibe-projects-status");
            node.id = "vibeProjectsStatus";
            node.setAttribute("role", "status");
            node.setAttribute("aria-live", "polite");
            node.style.cssText = "display:none;font-size:var(--id-text-xs);color:var(--id-danger-text);gap:6px;align-items:center;";
            sel.parentNode.appendChild(node);
        }
        return node;
    }

    function clearProjectsStatus() {
        var node = projectsStatus();
        if (!node) return;
        node.style.display = "none";
        node.textContent = "";
    }

    function showProjectsStatus(message, actionLabel, action) {
        var node = projectsStatus();
        if (!node) return;
        node.textContent = "";
        node.style.display = "inline-flex";
        var text = toolbarEl("span", null, message);
        node.appendChild(text);
        if (actionLabel && action) {
            var retry = toolbarEl("button", "btn-secondary", actionLabel);
            retry.type = "button";
            retry.style.cssText = "min-height:28px;padding:2px 10px;font-size:var(--id-text-xs);";
            retry.addEventListener("click", action);
            node.appendChild(retry);
        }
    }

    function currentOptionValue(sel) {
        return sel && sel.options && sel.options.length ? String(sel.value || "") : "";
    }

    function syncProjectSelect() {
        var sel = projectSelect();
        if (!sel) return;
        var id = S.projectId();
        if (!id) return;
        var match = findKnownProject(id);
        if (match) ensureProjectOption(match);
        Array.prototype.forEach.call(sel.options, function (opt) {
            opt.selected = String(opt.value) === String(id);
        });
        if (String(sel.value) !== String(id)) sel.value = String(id);
    }

    function loadProjects() {
        var sel = projectSelect();
        if (!sel || typeof vibeApi !== "function") return Promise.resolve();
        var sequence = ++projectListSequence;
        var request = vibeApi("/api/vibe/projects")
            .then(function (data) {
                if (sequence !== projectListSequence) return;
                projectsInFlight = null;
                var result = vibeProjectsResult(data);

                if (result.state === "auth" || result.state === "error") {
                    // #3457 — never paint a failed discovery as "No projects"
                    // and never drop the known project: keep the existing
                    // options, surface retry (or sign-in) next to the select.
                    projectsLoaded = true;
                    var known = currentOptionValue(sel);
                    if (!known || known === "Loading…") {
                        sel.innerHTML = "";
                        sel.appendChild(toolbarEl("option", null,
                            vibeProjectsT("vibe-projects-unavailable", "Projects unavailable")));
                    }
                    sel.disabled = !known || known === "Loading…";
                    if (result.state === "auth") {
                        showProjectsStatus(
                            vibeProjectsT("vibe-projects-signin-hint", "Sign in to see your projects."),
                            vibeProjectsT("vibe-projects-signin", "Sign in"),
                            function () {
                                var base = window.GB_LOGIN_URL || "/login";
                                window.location.href = base + "?return_to=" + encodeURIComponent(window.location.href);
                            });
                    } else {
                        showProjectsStatus(
                            vibeProjectsT("vibe-projects-load-failed", "Could not load your projects. Nothing was changed."),
                            vibeProjectsT("action-retry", "Retry"),
                            function () { loadProjects(); });
                    }
                    syncQuickProjectsExternal();
                    var errorBar = document.getElementById("vibeShellToolbar");
                    if (errorBar && typeof errorBar.__refreshCommandState === "function") errorBar.__refreshCommandState();
                    return;
                }

                clearProjectsStatus();
                projectsLoaded = true;
                var projects = (result.projects || []).slice();
                if (pendingCreatedProject) {
                    var pendingId = projectIdOf(pendingCreatedProject);
                    var pendingIndex = projects.findIndex(function (item) {
                        return projectIdOf(item) === pendingId;
                    });
                    if (pendingIndex >= 0) {
                        projects[pendingIndex] = Object.assign({}, pendingCreatedProject, projects[pendingIndex]);
                        pendingCreatedProject = null;
                    } else {
                        projects.push(pendingCreatedProject);
                    }
                }
                knownProjects = projects;
                sel.innerHTML = "";
                if (result.state === "empty" && !knownProjects.length) {
                    sel.disabled = true;
                    sel.appendChild(toolbarEl("option", null, vibeProjectsT("vibe-projects-none", "No projects")));
                    // Confirmed empty response: the stored project is really gone.
                    clearStaleSelection();
                    loadBranches();
                    return;
                }
                sel.disabled = false;
                knownProjects.forEach(function (p) {
                    var id = p.project_id != null ? p.project_id : p.id;
                    var name = p.name || p.project_type || "Unnamed project";
                    var opt = toolbarEl("option", null, name);
                    opt.value = id == null ? "" : String(id);
                    sel.appendChild(opt);
                });
                var selectedId = S.projectId();
                var target = null;
                var persistSelection = true;
                if (!selectedId) {
                    var storedId = "";
                    try {
                        storedId = sessionStorage.getItem("gb-vibe-project-id") ||
                            localStorage.getItem("gb-vibe-project-id") || "";
                    } catch (ignore) { window.gbLogError ? gbLogError(ignore, "loadProjects") : console.error("loadProjects", ignore); }
                    target = knownProjects.find(function (p) {
                        var id = p.project_id != null ? p.project_id : p.id;
                        return storedId && String(id) === String(storedId);
                    }) || knownProjects.find(function (p) {
                        return String(p.status || "").toLowerCase() === "active";
                    }) || knownProjects[0];
                } else {
                    target = knownProjects.find(function (p) {
                        var id = p.project_id != null ? p.project_id : p.id;
                        return id != null && String(id) === String(selectedId);
                    });
                    if (!target) {
                        clearStaleSelection();
                        target = knownProjects[0];
                    }
                }
                if (target && typeof applyProjectSelection === "function") {
                    applyProjectSelection(target, persistSelection, { source: "list" });
                }
                syncProjectSelect();
                syncQuickProjectsExternal();
                loadBranches();
            }, function () {
                if (sequence !== projectListSequence) return;
                projectsInFlight = null;
                projectsLoaded = true;
                showProjectsStatus(
                    vibeProjectsT("vibe-projects-load-failed", "Could not load your projects. Nothing was changed."),
                    vibeProjectsT("action-retry", "Retry"),
                    function () { loadProjects(); });
                syncQuickProjectsExternal();
                var errorBar = document.getElementById("vibeShellToolbar");
                if (errorBar && typeof errorBar.__refreshCommandState === "function") errorBar.__refreshCommandState();
            });
        projectsInFlight = request;
        return request;
    }

    function clearStaleSelection() {
        projectIdentityPending = "";
        pendingCreatedProject = null;
        try {
            sessionStorage.removeItem("gb-vibe-project-id");
            localStorage.removeItem("gb-vibe-project-id");
            sessionStorage.removeItem("gb-vibe-project-name");
            localStorage.removeItem("gb-vibe-project-name");
            sessionStorage.removeItem("gb-vibe-project-bot-id");
            localStorage.removeItem("gb-vibe-project-kind");
        } catch (e) {   }
        if (typeof currentProjectId !== "undefined") currentProjectId = null;
        if (typeof currentProject !== "undefined") currentProject = "";
        if (typeof window.currentProjectId !== "undefined") window.currentProjectId = null;
        if (typeof window.currentProject !== "undefined") window.currentProject = "";
        window.currentProjectKind = "";
        window.currentProjectKindProjectId = "";
        window.currentProjectFramework = "";
        window.currentProjectBotId = "";
        window.currentProjectBotIdProject = "";
        syncQuickProjectsExternal();
        if (window.VibeRunContext && typeof window.VibeRunContext.refresh === "function") {
            window.VibeRunContext.refresh();
        }
        var bar = document.getElementById("vibeShellToolbar");
        if (bar && typeof bar.__refreshCommandState === "function") bar.__refreshCommandState();
    }

    function onProjectChange() {
        var sel = projectSelect();
        if (!sel) return;
        var previousId = S.projectId();
        var id = sel.value;
        var match = findKnownProject(id);
        if (!match) {
            syncProjectSelect();
            return;
        }
        var switching = previousId && String(previousId) !== String(id);
        var cleanup = switching && typeof beginDevVmSwitchCleanup === "function"
            ? beginDevVmSwitchCleanup(previousId, id)
            : null;
        if (typeof applyProjectSelection === "function") {
            applyProjectSelection(match, true, { source: "manual" });
        }
        if (cleanup && typeof releaseOutgoingDevVm === "function") {
            releaseOutgoingDevVm(cleanup);
        }
        if (window.VibeWindows && typeof window.VibeWindows.closeVibeSubwindows === "function") {
            window.VibeWindows.closeVibeSubwindows();
        }
    }

    function branchSelect() {
        return document.getElementById("vibeShellBranchSelect");
    }

    function setBranchBusy(busy) {
        document.body.classList.toggle("vibe-branch-loading", busy);
        var bar = document.getElementById("vibeShellToolbar");
        if (bar && typeof bar.__refreshCommandState === "function") bar.__refreshCommandState();
    }

    function branchStatus(message, retry) {
        var sel = branchSelect();
        if (!sel || !sel.parentNode) return;
        var node = document.getElementById("vibeBranchStatus");
        if (!node) {
            node = toolbarEl("span", "vibe-projects-status");
            node.id = "vibeBranchStatus";
            node.setAttribute("role", "status");
            node.setAttribute("aria-live", "polite");
            sel.parentNode.appendChild(node);
        }
        node.textContent = "";
        node.style.display = message ? "inline-flex" : "none";
        if (!message) return;
        node.appendChild(toolbarEl("span", null, message));
        if (retry) {
            var button = toolbarEl("button", "btn-secondary", vibeProjectsT("action-retry", "Retry"));
            button.type = "button";
            button.style.cssText = "min-height:28px;padding:2px 10px;font-size:var(--id-text-xs);";
            button.addEventListener("click", retry);
            node.appendChild(button);
        }
    }

    function loadBranches() {
        var sel = branchSelect();
        if (!sel) return;
        var pid = S.projectId();
        var request = { project: String(pid || ""), sequence: ++branchLoadSequence };
        if (!pid) {
            projectIdentityPending = "";
            setBranchBusy(false);
            branchStatus("");
            sel.disabled = true;
            sel.innerHTML = "";
            sel.appendChild(toolbarEl("option", null, "—"));
            return;
        }
        projectIdentityPending = request.project;
        setBranchBusy(true);
        syncQuickProjectsExternal();
        branchStatus("");
        sel.disabled = true;
        sel.innerHTML = "";
        sel.appendChild(toolbarEl("option", null, vibeProjectsT("vibe-branches-loading", "Loading branches…")));
        var bar = document.getElementById("vibeShellToolbar");
        if (bar && typeof bar.__refreshCommandState === "function") bar.__refreshCommandState();
        vibeApi("/api/vibe/projects/" + encodeURIComponent(pid) + "/branches")
            .then(function (data) {
                if (request.sequence !== branchLoadSequence || request.project !== String(S.projectId() || "")) return;
                var branches = (data && data.branches) || [];
                sel.innerHTML = "";
                if (!Array.isArray(branches) || !branches.length) {
                    if (projectIdentityPending === request.project) projectIdentityPending = "";
                    setBranchBusy(false);
                    sel.disabled = true;
                    sel.appendChild(toolbarEl("option", null, vibeProjectsT("vibe-branches-none", "No branches")));
                    sel.value = "";
                    if (bar && typeof bar.__refreshCommandState === "function") bar.__refreshCommandState();
                    document.dispatchEvent(new CustomEvent("gb:vibe-branch"));
                    return;
                }
                if (projectIdentityPending === request.project) projectIdentityPending = "";
                setBranchBusy(false);
                sel.disabled = false;
                branches.forEach(function (b) {
                    var name = typeof b === "string" ? b : (b.name || "");
                    if (!name) return;
                    var opt = toolbarEl("option", null, name);
                    opt.value = name;
                    if (typeof b === "object" && b.current) opt.selected = true;
                    sel.appendChild(opt);
                });
                if (!sel.value && sel.options.length) sel.selectedIndex = 0;
                branchStatus("");
                if (bar && typeof bar.__refreshCommandState === "function") bar.__refreshCommandState();
                document.dispatchEvent(new CustomEvent("gb:vibe-branch"));
            })
            .catch(function () {
                if (request.sequence !== branchLoadSequence || request.project !== String(S.projectId() || "")) return;
                if (projectIdentityPending === request.project) projectIdentityPending = "";
                setBranchBusy(false);
                sel.disabled = true;
                sel.innerHTML = "";
                sel.appendChild(toolbarEl("option", null, vibeProjectsT("vibe-branches-unavailable", "Branches unavailable")));
                branchStatus(vibeProjectsT("vibe-branches-load-failed", "Could not load branches. Nothing was changed."), loadBranches);
                if (bar && typeof bar.__refreshCommandState === "function") bar.__refreshCommandState();
                document.dispatchEvent(new CustomEvent("gb:vibe-branch"));
            });
    }

    function onBranchChange() {
        var sel = branchSelect();
        if (!sel || !sel.value) return;
        var pid = S.projectId();
        if (!pid) return;
        vibeApi("/api/vibe/projects/" + encodeURIComponent(pid) + "/branches/" +
            encodeURIComponent(sel.value), { method: "POST" })
            .then(function () { loadBranches(); })
            .catch(function (err) {
                console.error("[gb-vibe] Branch switch failed:", err);
            });
    }
