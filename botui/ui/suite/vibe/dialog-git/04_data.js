(function (D) {
    "use strict";

    function t(key, fallback, params) {
        const value = window.gbT ? window.gbT(key, fallback, params) : fallback;
        if (value !== fallback || !params) return value;
        return Object.keys(params).reduce(function (text, name) {
            return text.replace(new RegExp("\\{\\s*" + name + "\\s*\\}", "g"), params[name]);
        }, fallback);
    }
    var M = D.__git;
    var D = window.VibeDialogs;
    var commitInFlight = false;
    function refreshAll() {
        if (!M.repoName()) {
            showRepositoryError(t("vibe-git-no-project", "Select a project before using Source Control."));
            return;
        }
        M.loadStatus();
        M.loadLog();
        if (M.state.selected) M.loadDiff();
    }

    function setToolbarAvailability(available) {
        M.state.available = available;
        var branch = document.getElementById("vibeGitBranch");
        if (branch) branch.disabled = !available;
        ["vibeGitPullBtn", "vibeGitPushBtn"].forEach(function (id) {
            var button = document.getElementById(id);
            if (button) button.disabled = !available;
        });
        var stageAll = document.getElementById("vibeGitStageAll");
        if (stageAll) stageAll.disabled = !available;
        if (!available) {
            ["vibeGitCommitBtn", "vibeGitCommitPushBtn"].forEach(function (id) {
                var button = document.getElementById(id);
                if (button) button.disabled = true;
            });
        } else if (M.updateSelectionCount) {
            M.updateSelectionCount();
        }
    }

    function errorMarkup(message) {
        return '<div class="vibe-empty vibe-git-state-error" role="status" aria-live="polite" data-state="unavailable">' +
            D.esc(message) + "</div>";
    }

    function showRepositoryError(message) {
        M.state.error = String(message || "");
        M.state.files = [];
        M.state.tree = [];
        M.state.branch = null;
        M.state.staged = {};
        M.state.selected = null;
        var list = document.getElementById("vibeGitFileList");
        if (list) list.innerHTML = errorMarkup(M.state.error);
        var grid = document.getElementById("vibeGitMain");
        if (grid) grid.innerHTML = errorMarkup(M.state.error);
        var crumb = document.getElementById("vibeGitCrumb");
        if (crumb) crumb.textContent = "";
        var count = document.getElementById("vibeGitCount");
        if (count) {
            count.textContent = t("vibe-git-unavailable", "Unavailable");
            count.className = "vibe-status err";
        }
        setToolbarAvailability(false);
        if (M.updateSelectionCount) M.updateSelectionCount();
    }

    function loadStatus() {
        var repo = M.repoName();
        if (!repo) {
            showRepositoryError(t("vibe-git-no-project", "Select a project before using Source Control."));
            return;
        }
        D.api("/api/git/status?repo=" + encodeURIComponent(repo))
            .then(function (data) {
                if (M.repoName() !== repo) return;
                if (data && (data.error || data.success === false)) {
                    var reason = data.error || t("vibe-unknown-error", "unknown");
                    showRepositoryError(t("vibe-git-repository-unavailable",
                        "Repository unavailable: {reason}", { reason: reason }));
                    return;
                }
                M.state.error = "";
                M.state.available = true;
                M.state.files = (data && data.files) || [];
                M.state.branch = (data && data.branch) || null;
                var count = document.getElementById("vibeGitCount");
                if (count) {
                    count.textContent = M.state.files.length + " changed";
                    count.className = "vibe-status " + (M.state.files.length ? "warn" : "ok");
                }
                M.renderStagedList();
                setToolbarAvailability(true);
                if (!M.state.selected) M.loadTree();
                M.loadBranches();
            })
            .catch(function (err) {
                if (M.repoName() !== repo) return;
                var reason = String(err);
                var escaped = D.esc(err);
                var message = window.gbT
                    ? t("vibe-git-status-error", "Status error: {reason}", { reason: reason })
                    : "Status error: " + escaped;
                showRepositoryError(message);
            });
    }

    function loadBranches() {
        var sel = document.getElementById("vibeGitBranch");
        if (!sel) return;
        var repo = M.repoName();
        if (!repo) {
            sel.innerHTML = "";
            sel.disabled = true;
            return;
        }
        D.api("/api/git/branches?repo=" + encodeURIComponent(repo))
            .then(function (data) {
                if (M.repoName() !== repo) return;
                if (!data || data.success === false || data.error || !Array.isArray(data.branches)) {
                    throw new Error((data && data.error) || t("vibe-unknown-error", "unknown"));
                }
                var branches = data.branches;
                sel.innerHTML = "";
                if (!branches.length) {
                    var missing = document.createElement("option");
                    missing.textContent = t("vibe-git-branch-unavailable", "Branches unavailable");
                    sel.appendChild(missing);
                    sel.disabled = true;
                    return;
                }
                var names = branches.map(function (b) {
                    return typeof b === "string" ? b : (b.name || "?");
                });
                names.forEach(function (name) {
                    var opt = document.createElement("option");
                    opt.value = name;
                    opt.textContent = name + (name === M.state.branch ? " *" : "");
                    sel.appendChild(opt);
                });
                if (M.state.branch && names.indexOf(M.state.branch) !== -1) sel.value = M.state.branch;
                sel.disabled = !!(M.state.error || M.state.available === false);
            })
            .catch(function () {
                if (M.repoName() !== repo) return;
                sel.innerHTML = "";
                var opt = document.createElement("option");
                opt.textContent = t("vibe-git-branch-unavailable", "Branches unavailable");
                sel.appendChild(opt);
                sel.disabled = true;
            });
    }

    function switchBranch(name) {
        if (!name) return;
        var repo = M.repoName();
        if (!repo || M.state.error) {
            notifyGit(M.state.error || t("vibe-git-no-project", "Select a project before using Source Control."), "error");
            return;
        }
        D.api("/api/git/branch/" + encodeURIComponent(name) + "?repo=" + encodeURIComponent(repo), {
            method: "POST",
        }).then(function (data) {
            if (data && (data.status === "failure" || data.success === false || data.error)) {
                notifyGit(t("vibe-git-branch-switch-failed", "Branch switch failed: {reason}", { reason: (data && data.error) || t("vibe-unknown-error", "unknown") }), "error");
            }
            M.state.selected = null;
            M.refreshAll();
        }).catch(function (err) { notifyGit(t("vibe-git-branch-error", "Branch error: {reason}", { reason: err }), "error"); });
    }

    function notifyGit(message, kind) {
        if (window.GBToasts && typeof window.GBToasts.show === "function") {
            window.GBToasts.show("Source Control", String(message), kind || "error");
            return;
        }
        if (window.GBModal && typeof window.GBModal.alert === "function") {
            window.GBModal.alert(String(message), "Source Control");
            return;
        }
        var status = document.getElementById("vibeGitCount");
        if (status) {
            status.textContent = String(message);
            status.className = "vibe-status " + (kind === "success" ? "ok" : "err");
        }
    }

    function loadLog() {
        var repo = M.repoName();
        if (!repo) return;
        D.api("/api/git/log?repo=" + encodeURIComponent(repo))
            .then(function (data) {
                if (M.repoName() !== repo) return;
                if (data && (data.error || data.success === false)) {
                    M.state.log = [];
                    return;
                }
                M.state.log = (data && data.log) || (data && data.commits) || [];
            })
            .catch(function (err) {
                console.debug("[gb-vibe] Git log fetch failed:", err);
            });
    }

    function pullBranch() {
        var repo = M.repoName();
        if (!repo || M.state.error) {
            notifyGit(M.state.error || t("vibe-git-no-project", "Select a project before using Source Control."), "error");
            return;
        }
        D.api("/api/git/pull?repo=" + encodeURIComponent(repo), { method: "POST" })
            .then(function (data) {
                if (data && (data.status === "failure" || data.success === false || data.error)) {
                    notifyGit(t("vibe-git-pull-failed", "Pull failed: {reason}", { reason: (data && data.error) || t("vibe-unknown-error", "unknown") }), "error");
                } else {
                    M.refreshAll();
                }
            })
            .catch(function (err) { notifyGit(t("vibe-git-pull-error", "Pull error: {reason}", { reason: err }), "error"); });
    }

    function pushBranch() {
        var repo = M.repoName();
        if (!repo || M.state.error) {
            notifyGit(M.state.error || t("vibe-git-no-project", "Select a project before using Source Control."), "error");
            return;
        }
        var btn = document.getElementById("vibeGitPushBtn");
        if (btn) { btn.disabled = true; btn.textContent = t("vibe-git-pushing", "Pushing…"); }
        D.api("/api/git/push?repo=" + encodeURIComponent(repo), { method: "POST" })
            .then(function (data) {
                if (M.repoName() !== repo) return;
                if (data && (data.status === "failure" || data.success === false || data.error)) {
                    notifyGit(t("vibe-git-push-failed", "Push failed: {reason}", { reason: (data && data.error) || t("vibe-unknown-error", "unknown") }), "error");
                } else {
                    M.loadStatus();
                    M.loadLog();
                }
            })
            .catch(function (err) { notifyGit(t("vibe-git-push-error", "Push error: {reason}", { reason: err }), "error"); })
            .finally(function () {
                if (btn) {
                    btn.disabled = !!M.state.error || !M.repoName();
                    btn.textContent = "⤒ Push";
                }
            });
    }

    function commit(andPush) {
        andPush = andPush === true;
        var repo = M.repoName();
        if (!repo || M.state.error) {
            notifyGit(M.state.error || t("vibe-git-no-project", "Select a project before using Source Control."), "error");
            return;
        }
        var msg = document.getElementById("vibeGitMessage");
        var btn = document.getElementById("vibeGitCommitBtn");
        var pushBtn = document.getElementById("vibeGitCommitPushBtn");
        if (!msg || !msg.value.trim() || commitInFlight) return;
        commitInFlight = true;
        if (btn) { btn.disabled = true; btn.textContent = t("vibe-git-committing", "Committing…"); }
        if (pushBtn) pushBtn.disabled = true;
        var files = M.state.files
            .filter(function (f) { return M.state.staged[f.file] !== false; })
            .map(function (f) { return f.file; });
        if (!files.length) {
            commitInFlight = false;
            if (M.updateSelectionCount) M.updateSelectionCount();
            notifyGit(t("vibe-git-no-files-selected", "Select at least one file before committing."), "error");
            return;
        }
        D.api("/api/git/commit", {
            method: "POST",
            body: { message: msg.value.trim(), repo: repo, files: files },
        }).then(function (data) {
            if (data && (data.success === true || data.status === "success")) {
                msg.value = "";
                M.state.staged = {};
                if (andPush) M.pushBranch();
                M.refreshAll();
            } else {
                notifyGit(t("vibe-git-commit-failed", "Commit failed: {reason}", { reason: (data && data.error) || t("vibe-unknown-error", "unknown") }), "error");
            }
        }).catch(function (err) {
            notifyGit(t("vibe-git-commit-error", "Commit error: {reason}", { reason: err }), "error");
        }).finally(function () {
            if (btn) { btn.textContent = "Commit"; }
            if (pushBtn) { pushBtn.textContent = t("git-commit-push", "Commit & Push"); }
            commitInFlight = false;
            if (M.updateSelectionCount) M.updateSelectionCount();
        });
    }

    M.refreshAll = refreshAll;
    M.loadStatus = loadStatus;
    M.loadBranches = loadBranches;
    M.switchBranch = switchBranch;
    M.loadLog = loadLog;
    M.pullBranch = pullBranch;
    M.pushBranch = pushBranch;
    M.commit = commit;
    M.showRepositoryError = showRepositoryError;
})(window.VibeDialogs);
