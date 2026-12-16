
"use strict";

function vibeProjectsT(key, fallback, params) {
    var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
    if (!params) return text;
    return Object.keys(params).reduce(function (out, name) {
        return out.split("{" + name + "}").join(String(params[name]))
            .split("{ " + name + " }").join(String(params[name]));
    }, text);
}

function vibeKnownProjectId() {
    if (typeof currentProjectId !== "undefined" && currentProjectId) return currentProjectId;
    if (window.currentProjectId) return window.currentProjectId;
    try {
        return sessionStorage.getItem("gb-vibe-project-id") ||
            localStorage.getItem("gb-vibe-project-id") || "";
    } catch (e) {
        return "";
    }
}

function vibeClearKnownProject() {
    try {
        sessionStorage.removeItem("gb-vibe-project-id");
        sessionStorage.removeItem("gb-vibe-project-name");
        sessionStorage.removeItem("gb-vibe-project-bot-id");
        localStorage.removeItem("gb-vibe-project-id");
        localStorage.removeItem("gb-vibe-project-name");
        localStorage.removeItem("gb-vibe-project-kind");
    } catch (e) { /* private mode */ }
    if (typeof currentProjectId !== "undefined") currentProjectId = null;
    if (typeof currentProject !== "undefined") currentProject = "";
    window.currentProjectId = null;
    window.currentProject = "";
    window.currentProjectKind = "";
    window.currentProjectBotId = "";
    window.currentProjectBotIdProject = "";
}

function vibeProjectNotice(kind, message, actions) {
    var list = document.getElementById("asProjectList");
    if (!list) return;
    var box = document.createElement("div");
    box.className = "vibe-rd-empty vibe-projects-" + kind;
    box.setAttribute("role", "status");
    box.setAttribute("aria-live", "polite");
    box.style.cssText = "padding:8px 12px;font-size:var(--id-text-xs);display:flex;flex-direction:column;gap:6px;";
    var text = document.createElement("span");
    text.textContent = message;
    box.appendChild(text);
    (actions || []).forEach(function (action) {
        var button = document.createElement("button");
        button.type = "button";
        button.className = action.className || "btn-secondary";
        button.textContent = action.label;
        button.style.cssText = "min-height:44px;padding:0 14px;align-self:flex-start;";
        button.addEventListener("click", action.run);
        box.appendChild(button);
    });
    list.textContent = "";
    list.appendChild(box);
}

function applyProjectSelection(p, persist) {
    if (!p) return;
    var id = p.project_id || p.id;
    var name = p.name || vibeProjectsT("vibe-projects-unnamed", "Unnamed project");
    var previousId = (typeof currentProjectId !== "undefined" && currentProjectId) ||
        window.currentProjectId || "";
    if (typeof currentProject !== "undefined") currentProject = name;
    if (typeof currentProjectId !== "undefined") currentProjectId = id;
    window.currentProjectKind = String(p.project_type || "").toLowerCase();
    var projectBotId = p.bot_id || (p.payload && (p.payload.bot_id || p.payload.botId)) || "";
    window.currentProject = name;
    window.currentProjectId = id;
    window.currentProjectBotId = projectBotId ? String(projectBotId) : "";
    window.currentProjectBotIdProject = projectBotId ? String(id || "") : "";
    if (persist !== false) {
        try {
            localStorage.setItem("gb-vibe-project-id", String(id || ""));
            localStorage.setItem("gb-vibe-project-name", String(name));
            localStorage.setItem("gb-vibe-project-kind", String(p.project_type || ""));
            sessionStorage.setItem("gb-vibe-project-id", String(id || ""));
            sessionStorage.setItem("gb-vibe-project-name", String(name));
            if (projectBotId) sessionStorage.setItem("gb-vibe-project-bot-id", String(projectBotId));
            else sessionStorage.removeItem("gb-vibe-project-bot-id");
        } catch (e) { /* private mode */ }
    }
    var trail = document.querySelector(".vibe-trail");
    if (trail) trail.textContent = "// " + String(name).toUpperCase();
    document.dispatchEvent(
        new CustomEvent("gb:vibe-project", { detail: { id: id, project: name, botId: projectBotId || "", previousId: previousId } }),
    );
}

function vibeRenderProjectList(projects) {
    var list = document.getElementById("asProjectList");
    if (!list) return;
    list.textContent = "";
    projects.forEach(function (p) {
        var id = p.project_id || p.id;
        var name = p.name || p.project_type || vibeProjectsT("vibe-projects-unnamed", "Unnamed project");
        var status = p.status || "";
        var active = vibeKnownProjectId() && id && String(id) === String(vibeKnownProjectId());
        var item = document.createElement("div");
        item.className = "as-workspace-item";
        item.innerHTML =
            '<button class="as-workspace-toggle" type="button" style="background:' + (active ? "var(--bg);" : "var(--bg);") +
            (active ? "border-left: 3px solid var(--id-accent);" : "") +
            '">' +
            '<span class="as-workspace-arrow" aria-hidden="true">' + (window.GBIcons ? window.GBIcons.html("chevronRight", 12) : "") + '</span>' +
            '<span style="flex:1;text-align:left;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">' +
            esc(name) +
            "</span>" +
            (status
                ? '<span class="vibe-chip ' +
                  (status === "active" ? "state-completed" : "state-pending") +
                  '">' +
                  esc(status) +
                  "</span>"
                : "") +
            "</button>" +
            '<span class="as-workspace-actions">' +
            '<button type="button" class="as-ws-info" title="' + esc(vibeProjectsT("vibe-projects-info", "Project info")) + '" data-info="' + esc(id) + '">ⓘ</button>' +
            '<button type="button" class="as-ws-delete" title="' + esc(vibeProjectsT("vibe-projects-delete", "Delete project")) + '" data-delete="' + esc(id) + '">' + (window.GBIcons ? window.GBIcons.html("trash", 14) : "") + '</button>' +
            "</span>";
        var toggle = item.querySelector(".as-workspace-toggle");
        if (toggle) toggle.addEventListener("click", function () { selectProject(p); });
        var infoBtn = item.querySelector(".as-ws-info");
        if (infoBtn) {
            infoBtn.addEventListener("click", function (ev) {
                ev.stopPropagation();
                showProjectInfo(p);
            });
        }
        var delBtn = item.querySelector(".as-ws-delete");
        if (delBtn) {
            delBtn.addEventListener("click", function (ev) {
                ev.stopPropagation();
                deleteProject(p);
            });
        }
        list.appendChild(item);
    });
}

function loadVibeProjects() {
    var list = document.getElementById("asProjectList");
    if (!list) return Promise.resolve();
    list.innerHTML =
        '<div class="vibe-rd-empty" style="padding: 8px 12px; font-size: var(--id-text-xs);" role="status" aria-live="polite">' +
        vibeProjectsT("vibe-projects-loading", "Loading projects…") + "</div>";

    return vibeApi("/api/vibe/projects").then(function (data) {
        var result = vibeProjectsResult(data);

        if (result.state === "auth") {
            // #3457 — a rejected session is not an empty account: keep the
            // known selection and send the user to sign in.
            vibeProjectNotice("auth",
                vibeProjectsT("vibe-projects-signin-hint", "Sign in to see your projects. Your selection was kept."),
                [{
                    label: vibeProjectsT("vibe-projects-signin", "Sign in"),
                    className: "btn-primary",
                    run: function () {
                        var base = window.GB_LOGIN_URL || "/login";
                        window.location.href = base + "?return_to=" + encodeURIComponent(window.location.href);
                    },
                }]);
            return;
        }

        if (result.state === "error") {
            // Transient failures (403/503/malformed/network) must not look like
            // "no projects yet" and must not clear the known project.
            vibeProjectNotice("error",
                vibeProjectsT("vibe-projects-load-failed", "Could not load your projects. Nothing was changed.") +
                    (result.error ? " (" + result.error + ")" : ""),
                [{
                    label: vibeProjectsT("action-retry", "Retry"),
                    run: function () { loadVibeProjects(); },
                }]);
            return;
        }

        var projects = result.projects || [];
        if (result.state === "empty") {
            // Confirmed HTTP 200 + [] is the only first-project prompt.
            if (vibeKnownProjectId()) vibeClearKnownProject();
            vibeProjectNotice("empty",
                vibeProjectsT("vibe-projects-empty", "No projects yet — create your first project."),
                [{
                    label: vibeProjectsT("vibe-projects-create-first", "Create project"),
                    className: "btn-primary",
                    run: function () {
                        if (window.VibeNewProject && typeof window.VibeNewProject.open === "function") {
                            window.VibeNewProject.open();
                        }
                    },
                }]);
            return;
        }

        if (!vibeKnownProjectId()) {
            var storedId = "";
            try { storedId = sessionStorage.getItem("gb-vibe-project-id") || ""; } catch (e) { storedId = ""; }
            var preferred = projects.find(function (p) {
                var id = p.project_id || p.id;
                return storedId && String(id) === String(storedId);
            });
            if (!preferred) {
                preferred = projects.find(function (p) {
                    return String(p.status || "").toLowerCase() === "active";
                });
            }
            applyProjectSelection(preferred || projects[0], false);
        } else {
            var stillExists = projects.some(function (p) {
                var id = p.project_id || p.id;
                return id != null && String(id) === String(vibeKnownProjectId());
            });
            // The list loaded successfully and no longer contains the stored
            // project: only now is it safe to clear it.
            if (!stillExists) {
                vibeClearKnownProject();
                applyProjectSelection(projects[0], false);
            }
        }
        vibeRenderProjectList(projects);
    }).catch(function () {
        // Defensive: vibeApi resolves failures, but a thrown render error must
        // still show retry instead of falling through to an empty list.
        vibeProjectNotice("error",
            vibeProjectsT("vibe-projects-load-failed", "Could not load your projects. Nothing was changed."),
            [{
                label: vibeProjectsT("action-retry", "Retry"),
                run: function () { loadVibeProjects(); },
            }]);
    });
}

function selectProject(p) {
    applyProjectSelection(p, true);
    if (window.VibeWindows && typeof window.VibeWindows.closeVibeSubwindows === "function") {
        window.VibeWindows.closeVibeSubwindows();
    }
    loadVibeProjects();
}
