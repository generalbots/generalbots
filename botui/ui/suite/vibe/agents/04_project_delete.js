
"use strict";

    function t(key, fallback, params) {
        const value = window.gbT ? window.gbT(key, fallback, params) : fallback;
        if (value !== fallback || !params) return value;
        return Object.keys(params).reduce(function (text, name) {
            return text.replace(new RegExp("\\{\\s*" + name + "\\s*\\}", "g"), params[name]);
        }, fallback);
    }

function deleteProject(p, force) {
    if (!p) return;
    var id = p.project_id || p.id;
    var name = p.name || "this project";

    function vibeConfirm(message, title) {
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            return new Promise(function (resolve) {
                window.GBModal.confirm(String(message), title || "Confirm", function () { resolve(true); }, function () { resolve(false); });
            });
        }
        return Promise.resolve(false);
    }
    function vibeAlert(message, title) {
        if (window.GBModal && typeof window.GBModal.alert === "function") {
            window.GBModal.alert(String(message), title || "Alert");
        } else if (window.GBToasts && typeof window.GBToasts.show === "function") {
            window.GBToasts.show(title || "Alert", String(message), "error");
        }
    }

    vibeConfirm(
        t("vibe-project-delete-confirm", "Delete project '{name}'?\n\nThis removes its VMs and workspace files. This cannot be undone.", { name: name }),
        t("vibe-project-delete-title", "Delete project")
    ).then(function (confirmed) {
        if (!confirmed) return;
        var shell = window.VibeShell && window.VibeShell.toolbar;
        var setBusy = shell && typeof shell.setBusy === "function" ? shell.setBusy : null;
        var unfreeze = function () {
            if (setBusy) setBusy(false);
        };
        if (setBusy) setBusy(true, t("vibe-project-deleting", "Deleting project…"));

        var refreshCombo = function () {
            if (shell && typeof shell.loadProjects === "function") {
                var done = shell.loadProjects();
                if (done && typeof done.then === "function") return done;
            }
            return Promise.resolve();
        };

        vibeApi("/api/vibe/projects/" + encodeURIComponent(id) + (force ? "?force=true" : ""), {
            method: "DELETE",
        })
            .then(function (data) {
                if (data && data.success) {
                    if (typeof vibeAddMsg === "function") {
                        vibeAddMsg("system", "🗑 Project '" + name + "' deleted.");
                    }
                    if (String(id) === String(currentProjectId || "")) {
                        currentProjectId = null;
                        currentProject = "";
                        window.currentProjectId = null;
                        window.currentProject = "";
                    }
                    try {
                        localStorage.removeItem("gb-vibe-project-id");
                        sessionStorage.removeItem("gb-vibe-project-id");
                    } catch (ignore) { window.gbLogError ? gbLogError(ignore, "refreshCombo") : console.error("refreshCombo", ignore); }
                    if (window.VibeWindows && typeof window.VibeWindows.closeVibeSubwindows === "function") {
                        window.VibeWindows.closeVibeSubwindows();
                    }
                    loadVibeProjects();
                    document.dispatchEvent(new CustomEvent("gb:vibe-project", { detail: {} }));
                    return refreshCombo().then(unfreeze, unfreeze);
                } else {
                    unfreeze();
                    var msg = (data && data.error) || "delete failed";
                    if (data && data.code === "default_bot_project_protected") {
                        vibeConfirm(t("vibe-project-delete-default-confirm", "Delete default bot project: {message}", { message: msg }), t("vibe-project-delete-title", "Delete project")).then(function (forceOk) {
                            if (forceOk) deleteProject(p, true);
                        });
                        return;
                    }
                    if (data && data.code === "vm_cleanup_pending") {
                        var phase = (data && data.phase) || "confirm";
                        var phaseLabel = t("vibe-project-delete-phase-" + phase, phase);
                        vibeAlert(
                            t("vibe-project-delete-vm-pending", "Project '{name}' was not deleted because its VM could not be confirmed removed at the {phase} step. Retry when the VM provider is available.", { name: name, phase: phaseLabel }),
                            t("vibe-project-delete-title", "Delete project")
                        );
                        return;
                    }
                    vibeAlert(t("vibe-project-delete-failed", "Could not delete project: {reason}", { reason: msg }), t("vibe-project-delete-title", "Delete project"));
                }
            })
            .catch(function (e) {
                unfreeze();
                vibeAlert(t("vibe-project-delete-failed", "Could not delete project: {reason}", { reason: e.message }), t("vibe-project-delete-title", "Delete project"));
            });
    });
}

document.addEventListener("gb:vibe-project-created", function () {
    loadVibeProjects();
});
document.addEventListener("gb:vibe-project", function (event) {
    var detail = (event && event.detail) || {};
    if (detail.source === "list") return;
    loadVibeProjects();
});

(function () {
    var __cb = function () {
        loadVibeProjects();
    };
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", __cb);
    } else {
        __cb();
    }
})();
