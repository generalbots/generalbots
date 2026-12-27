(function () {
    "use strict";

    function t(key, fallback, params) {
        if (window.gbT) return window.gbT(key, fallback, params);
        if (!params || typeof params !== "object") return fallback;
        return String(fallback).replace(/\{\s*\$?\s*([^{}]+?)\s*\}/g, function (token, name) {
            return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
        });
    }

    function el(tag, className, text) {
        var node = document.createElement(tag);
        if (className) node.className = className;
        if (text !== undefined && text !== null) node.textContent = text;
        return node;
    }

    function status(text) {
        if (window.WorkspaceEditor && typeof window.WorkspaceEditor.status === "function") {
            window.WorkspaceEditor.status(text);
        }
    }

    function closeModal() {
        if (typeof window.closeWorkspaceModal === "function") window.closeWorkspaceModal();
    }

    function currentPageId() {
        if (!window.WorkspaceEditor || typeof window.WorkspaceEditor.getPageId !== "function") return null;
        return window.WorkspaceEditor.getPageId();
    }

    function formatDate(value) {
        if (!value) return "";
        var date = new Date(value);
        if (isNaN(date.getTime())) return String(value);
        return date.toLocaleString();
    }

    function fetchJson(url, options) {
        var opts = options || {};
        opts.credentials = "same-origin";
        opts.headers = Object.assign({ Accept: "application/json" }, opts.headers || {});
        if (opts.body && typeof opts.body !== "string") {
            opts.headers["Content-Type"] = "application/json";
            opts.body = JSON.stringify(opts.body);
        }
        return fetch(url, opts).then(function (response) {
            if (!response.ok) {
                var error = new Error("request-failed");
                error.status = response.status;
                throw error;
            }
            if (response.status === 204) return null;
            return response.json().catch(function () { return null; });
        });
    }

    function openModalCard(titleKey, titleFallback, extraClass) {
        var modal = document.getElementById("workspace-modal");
        if (!modal) return null;
        modal.textContent = "";
        var card = el("div", "workspace-modal-card " + (extraClass || ""));
        var header = el("div", "invite-modal-header");
        header.appendChild(el("h3", "", t(titleKey, titleFallback)));
        var close = el("button", "modal-close", "\u00d7");
        close.type = "button";
        close.setAttribute("aria-label", t("action-close", "Close"));
        close.addEventListener("click", closeModal);
        header.appendChild(close);
        card.appendChild(header);
        modal.appendChild(card);
        return card;
    }

    function openComments(pageId) {
        var card = openModalCard("workspace-comments-title", "Comments", "workspace-comments-modal");
        if (!card) return;
        var state = el("p", "workspace-modal-state", t("label-loading", "Loading..."));
        state.setAttribute("role", "status");
        card.appendChild(state);
        var list = el("div", "workspace-comments-list");
        card.appendChild(list);
        var form = el("form", "workspace-comment-form");
        var textarea = document.createElement("textarea");
        textarea.name = "content";
        textarea.rows = 3;
        textarea.required = true;
        textarea.placeholder = t("workspace-comment-placeholder", "Write a comment...");
        textarea.setAttribute("aria-label", t("workspace-comment-placeholder", "Write a comment..."));
        form.appendChild(textarea);
        var submit = el("button", "btn btn-primary btn-sm", t("workspace-comment-add", "Add comment"));
        submit.type = "submit";
        form.appendChild(submit);
        card.appendChild(form);

        function load() {
            state.textContent = t("label-loading", "Loading...");
            fetchJson("/api/pages/" + encodeURIComponent(pageId) + "/comments")
                .then(function (comments) {
                    renderComments(pageId, list, state, comments || [], load);
                })
                .catch(function (error) {
                    if (error && error.status === 403) {
                        state.textContent = t("workspace-permission-denied", "You do not have permission to view comments.");
                    } else {
                        state.textContent = t("workspace-comments-load-failed", "Could not load comments.");
                    }
                });
        }

        form.addEventListener("submit", function (event) {
            event.preventDefault();
            var content = textarea.value.trim();
            if (!content) return;
            submit.disabled = true;
            fetchJson("/api/pages/" + encodeURIComponent(pageId) + "/comments", {
                method: "POST",
                body: { content: content },
            }).then(function () {
                textarea.value = "";
                status(t("workspace-comment-added", "Comment added"));
                load();
            }).catch(function (error) {
                if (error && error.status === 403) {
                    state.textContent = t("workspace-permission-denied", "You do not have permission to comment on this page.");
                } else {
                    state.textContent = t("workspace-comment-failed", "Could not save comment.");
                }
            }).then(function () {
                submit.disabled = false;
            });
        });

        load();
    }

    function renderComments(pageId, list, state, comments, reload) {
        list.textContent = "";
        if (!comments.length) {
            state.textContent = t("workspace-comments-empty", "No comments yet.");
            return;
        }
        state.textContent = "";
        comments.forEach(function (comment) {
            var row = el("div", "workspace-comment-row");
            row.dataset.commentId = comment.id;
            if (comment.resolved) row.classList.add("resolved");
            row.appendChild(el("p", "workspace-comment-content", comment.content));
            var meta = el("span", "workspace-comment-meta", formatDate(comment.created_at));
            row.appendChild(meta);
            if (comment.resolved) {
                row.appendChild(el("span", "workspace-comment-state", t("workspace-comment-resolved", "Resolved")));
            }
            var actions = el("div", "workspace-comment-actions");
            var toggle = el(
                "button",
                "btn btn-secondary btn-sm",
                comment.resolved
                    ? t("workspace-comment-reopen", "Reopen")
                    : t("workspace-comment-resolve", "Resolve")
            );
            toggle.type = "button";
            toggle.addEventListener("click", function () {
                toggle.disabled = true;
                fetchJson(
                    "/api/pages/" + encodeURIComponent(pageId) + "/comments/" + encodeURIComponent(comment.id) + "/resolve",
                    { method: "PUT", body: { resolved: !comment.resolved } }
                ).then(reload).catch(function (error) {
                    if (error && error.status === 403) {
                        state.textContent = t("workspace-permission-denied", "You do not have permission to change comments.");
                    }
                    toggle.disabled = false;
                });
            });
            actions.appendChild(toggle);
            var remove = el("button", "btn btn-danger btn-sm", t("workspace-comment-delete", "Delete"));
            remove.type = "button";
            remove.addEventListener("click", function () {
                remove.disabled = true;
                fetchJson(
                    "/api/pages/" + encodeURIComponent(pageId) + "/comments/" + encodeURIComponent(comment.id),
                    { method: "DELETE" }
                ).then(reload).catch(function () {
                    remove.disabled = false;
                });
            });
            actions.appendChild(remove);
            row.appendChild(actions);
            list.appendChild(row);
        });
    }

    function openVersions(pageId) {
        var card = openModalCard("workspace-versions-title", "Versions", "workspace-versions-modal");
        if (!card) return;
        var state = el("p", "workspace-modal-state", t("label-loading", "Loading..."));
        state.setAttribute("role", "status");
        card.appendChild(state);
        var list = el("div", "workspace-versions-list");
        card.appendChild(list);

        function load() {
            fetchJson("/api/pages/" + encodeURIComponent(pageId) + "/versions")
                .then(function (versions) {
                    renderVersions(pageId, list, state, versions || [], load);
                })
                .catch(function () {
                    state.textContent = t("workspace-versions-load-failed", "Could not load versions.");
                });
        }

        load();
    }

    function renderVersions(pageId, list, state, versions, reload) {
        list.textContent = "";
        if (!versions.length) {
            state.textContent = t("workspace-versions-empty", "No saved versions yet.");
            return;
        }
        state.textContent = "";
        versions.forEach(function (version) {
            var row = el("div", "workspace-version-row");
            row.dataset.versionId = version.id;
            var heading = el(
                "strong",
                "",
                t("workspace-version-number", "Version {number}", { number: version.version_number })
            );
            row.appendChild(heading);
            row.appendChild(el("span", "workspace-version-title", version.title || ""));
            row.appendChild(el("span", "workspace-version-meta", formatDate(version.created_at)));
            if (version.change_summary) {
                row.appendChild(el("p", "workspace-version-summary", version.change_summary));
            }
            var restore = el("button", "btn btn-secondary btn-sm", t("workspace-version-restore", "Restore"));
            restore.type = "button";
            restore.addEventListener("click", function () {
                restore.disabled = true;
                fetchJson(
                    "/api/pages/" + encodeURIComponent(pageId) + "/versions/" + encodeURIComponent(version.id) + "/restore",
                    { method: "POST" }
                ).then(function () {
                    closeModal();
                    status(t("workspace-version-restored", "Version restored"));
                    if (window.WorkspaceEditor && typeof window.WorkspaceEditor.openPage === "function") {
                        window.WorkspaceEditor.openPage(pageId);
                    }
                    if (window.WorkspaceEditor && typeof window.WorkspaceEditor.refreshTree === "function") {
                        window.WorkspaceEditor.refreshTree();
                    }
                }).catch(function (error) {
                    if (error && error.status === 403) {
                        state.textContent = t("workspace-permission-denied", "You do not have permission to restore this page.");
                    } else {
                        state.textContent = t("workspace-version-restore-failed", "Could not restore version.");
                    }
                    restore.disabled = false;
                    reload();
                });
            });
            row.appendChild(restore);
            list.appendChild(row);
        });
    }

    document.addEventListener("click", function (event) {
        var commentsBtn = event.target.closest("#page-comments-btn");
        if (commentsBtn && commentsBtn.closest(".workspace-app")) {
            var pageId = currentPageId();
            if (pageId) openComments(pageId);
            return;
        }
        var versionsBtn = event.target.closest("#page-versions-btn");
        if (versionsBtn && versionsBtn.closest(".workspace-app")) {
            var versionPageId = currentPageId();
            if (versionPageId) openVersions(versionPageId);
        }
    });

    window.WorkspaceCollab = {
        openComments: openComments,
        openVersions: openVersions,
    };
})();
