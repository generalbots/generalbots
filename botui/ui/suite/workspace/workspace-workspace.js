(function () {
    "use strict";

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function status(text) {
        if (window.WorkspaceEditor && typeof window.WorkspaceEditor.status === "function") {
            window.WorkspaceEditor.status(text);
        }
    }

    function trigger(name, detail) {
        if (window.htmx && typeof window.htmx.trigger === "function") {
            window.htmx.trigger(document.body, name, detail || {});
            return;
        }
        document.body.dispatchEvent(new CustomEvent(name, { bubbles: true, detail: detail || {} }));
    }

    function refreshHost(id) {
        var host = document.getElementById(id);
        if (!host || !window.htmx) return;
        var url = host.getAttribute("hx-get");
        if (url) window.htmx.ajax("GET", url, { target: host, swap: "innerHTML" });
    }

    function reloadSwitcher() {
        var wrap = document.getElementById("workspace-switcher-wrap");
        if (!wrap || !window.htmx) return;
        var url = wrap.getAttribute("hx-get");
        if (url) window.htmx.ajax("GET", url, { target: wrap, swap: "innerHTML" });
    }

    function reloadWorkspace() {
        if (window.WorkspaceEditor && typeof window.WorkspaceEditor.resetEditor === "function") {
            window.WorkspaceEditor.resetEditor();
        }
        ["page-tree", "recent-pages", "favorite-pages"].forEach(refreshHost);
        reloadSwitcher();
        if (window.workspaceMembers && typeof window.workspaceMembers.reload === "function") {
            window.workspaceMembers.reload();
        }
        trigger("workspaceChanged", {});
    }

    function switchWorkspace(workspaceId) {
        if (!workspaceId) return;
        fetch("/api/ui/workspaces/current/switch", {
            method: "POST",
            credentials: "same-origin",
            headers: { "Content-Type": "application/json", Accept: "application/json" },
            body: JSON.stringify({ workspace_id: workspaceId }),
        }).then(function (response) {
            if (!response.ok) throw new Error("switch-failed");
            reloadWorkspace();
        }).catch(function () {
            status(t("workspace-switch-failed", "Could not switch workspace"));
            reloadSwitcher();
        });
    }

    function updatePage(pageId, payload) {
        return fetch("/api/ui/pages/" + encodeURIComponent(pageId) + "/editor", {
            method: "PUT",
            credentials: "same-origin",
            headers: { "Content-Type": "application/json", Accept: "application/json" },
            body: JSON.stringify(payload),
        }).then(function (response) {
            if (!response.ok) throw new Error("page-update-failed");
            return response.json().catch(function () { return {}; });
        });
    }

    document.addEventListener("change", function (event) {
        if (!event.target || event.target.id !== "workspace-switcher") return;
        switchWorkspace(event.target.value);
    });

    document.addEventListener("click", function (event) {
        var close = event.target.closest("[data-workspace-close]");
        if (close) {
            if (typeof window.closeWorkspaceModal === "function") window.closeWorkspaceModal();
            return;
        }

        var trash = event.target.closest("[data-trash-page]");
        if (trash) {
            event.preventDefault();
            var pageId = trash.getAttribute("data-trash-page");
            if (!pageId) return;
            updatePage(pageId, { trashed: true }).then(function () {
                if (
                    window.WorkspaceEditor &&
                    typeof window.WorkspaceEditor.getPageId === "function" &&
                    window.WorkspaceEditor.getPageId() === pageId
                ) {
                    window.WorkspaceEditor.resetEditor();
                }
                trigger("pageDeleted", { id: pageId });
                status(t("workspace-page-trashed", "Moved to trash"));
            }).catch(function () {
                status(t("workspace-trash-failed", "Could not move page to trash"));
            });
            return;
        }

        var restore = event.target.closest("[data-restore-page]");
        if (restore) {
            event.preventDefault();
            var restoreId = restore.getAttribute("data-restore-page");
            if (!restoreId) return;
            updatePage(restoreId, { trashed: false }).then(function () {
                if (typeof window.closeWorkspaceModal === "function") window.closeWorkspaceModal();
                trigger("pageDeleted", { id: restoreId });
                status(t("workspace-page-restored", "Page restored"));
            }).catch(function () {
                status(t("workspace-restore-failed", "Could not restore page"));
            });
        }
    });

    document.addEventListener("keydown", function (event) {
        if (event.key !== "Escape") return;
        var modal = document.getElementById("workspace-modal");
        if (!modal || !modal.textContent.trim()) return;
        if (typeof window.closeWorkspaceModal === "function") window.closeWorkspaceModal();
    });

    document.body.addEventListener("workspaceCreated", function () {
        if (typeof window.closeWorkspaceModal === "function") window.closeWorkspaceModal();
        reloadWorkspace();
    });

    window.WorkspaceSwitch = {
        switchTo: switchWorkspace,
        reload: reloadWorkspace,
    };
})();
