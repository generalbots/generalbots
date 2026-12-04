
"use strict";

function applyProjectSelection(p, persist) {
    if (!p) return;
    var id = p.project_id || p.id;
    var name = p.name || "Unnamed project";
    if (typeof currentProject !== "undefined") currentProject = name;
    if (typeof currentProjectId !== "undefined") currentProjectId = id;
    window.currentProjectKind = String(p.project_type || "").toLowerCase();
    window.currentProject = name;
    window.currentProjectId = id;
    if (persist !== false) {
        try {
            localStorage.setItem("gb-vibe-project-id", String(id || ""));
            localStorage.setItem("gb-vibe-project-name", String(name));
            localStorage.setItem("gb-vibe-project-kind", String(p.project_type || ""));
            sessionStorage.setItem("gb-vibe-project-id", String(id || ""));
            sessionStorage.setItem("gb-vibe-project-name", String(name));
        } catch (_) {
        }
    }
    var trail = document.querySelector(".vibe-trail");
    if (trail) trail.textContent = "// " + String(name).toUpperCase();
    document.dispatchEvent(
        new CustomEvent("gb:vibe-project", { detail: { id: id, project: name } }),
    );
}

function loadVibeProjects() {
    var list = document.getElementById("asProjectList");
    if (!list) return;
    list.innerHTML =
        '<div class="vibe-rd-empty" style="padding: 8px 12px; font-size: var(--id-text-xs);">Loading projects…</div>';
    vibeApi("/api/vibe/projects")
        .then(function (data) {
            var projects =
                (data && data.success && data.projects) ||
                (data && data.projects) ||
                [];
            if (!projects.length) {
                list.innerHTML =
                    '<div class="vibe-rd-empty" style="padding: 8px 12px; font-size: var(--id-text-xs);">' +
                    "No projects yet — create one to start building.</div>";
                return;
            }
            if (typeof currentProjectId !== "undefined" && !currentProjectId) {
                var storedId = "";
                try {
                    storedId = sessionStorage.getItem("gb-vibe-project-id") || "";
                } catch (_) {
                    storedId = "";
                }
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
            }
            list.innerHTML = "";
            projects.forEach(function (p) {
                var id = p.project_id || p.id;
                var name = p.name || p.project_type || "Unnamed project";
                var status = p.status || "";
                var active =
                    typeof currentProjectId !== "undefined" &&
                    currentProjectId &&
                    id &&
                    String(id) === String(currentProjectId);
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
                    '<button type="button" class="as-ws-info" title="Project info" data-info="' + esc(id) + '">ⓘ</button>' +
                    '<button type="button" class="as-ws-delete" title="Delete project" data-delete="' + esc(id) + '">' + (window.GBIcons ? window.GBIcons.html("trash", 14) : "") + '</button>' +
                    "</span>";
                item
                    .querySelector(".as-workspace-toggle")
                    .addEventListener("click", function () {
                        selectProject(p);
                    });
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
        })
        .catch(function () {
            list.innerHTML =
                '<div class="vibe-rd-empty" style="padding: 8px 12px; font-size: var(--id-text-xs);">' +
                "Could not load projects.</div>";
        });
}

function selectProject(p) {
    applyProjectSelection(p, true);
    if (window.VibeWindows && typeof window.VibeWindows.closeVibeSubwindows === "function") {
        window.VibeWindows.closeVibeSubwindows();
    }
    loadVibeProjects();
}
