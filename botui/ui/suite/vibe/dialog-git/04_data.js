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
        M.loadStatus();
        M.loadLog();
        if (M.state.selected) M.loadDiff(); else M.loadTree();
    }

    function loadStatus() {
        M.state.statusState = "loading";
        D.api("/api/git/status?repo=" + encodeURIComponent(M.repoName()))
            .then(function (data) {
                var valid = data && data.success !== false && Array.isArray(data.files);
                if (!valid) throw new Error((data && data.error) || "invalid status response");
                M.state.statusReady = true;
                M.state.statusState = "ready";
                M.state.files = data.files;
                M.state.branch = (data && data.branch) || null;
                var count = document.getElementById("vibeGitCount");
                if (count) {
                    count.textContent = M.state.files.length + " changed";
                    count.className = "vibe-status " + (M.state.files.length ? "warn" : "ok");
                }
                M.renderStagedList();
                if (!M.state.selected) M.loadTree();
                M.loadBranches();
            })
            .catch(function (err) {
                M.state.statusReady = false;
                M.state.statusState = "unavailable";
                var list = document.getElementById("vibeGitFileList");
                var count = document.getElementById("vibeGitCount");
                if (count) {
                    count.textContent = "Status unavailable · Retry Fetch";
                    count.className = "vibe-status err";
                }
                if (list) {
                    /* Keep the last known rows visible, but never turn an
                       outage into a false clean-tree result. */
                    M.renderStagedList();
                }
                if (M.updateSelectionCount) M.updateSelectionCount();
                notifyGit(t("vibe-git-status-unavailable", "Git status unavailable. Retry Fetch before committing."), "error");
            });
    }

    function loadBranches() {
        D.api("/api/git/branches?repo=" + encodeURIComponent(M.repoName()))
            .then(function (data) {
                var branches = (data && data.branches) || [];
                var sel = document.getElementById("vibeGitBranch");
                if (!sel) return;
                sel.innerHTML = "";
                var names = (Array.isArray(branches) && branches.length)
                    ? branches.map(function (b) { return typeof b === "string" ? b : (b.name || "?"); })
                    : ["main"];
                names.forEach(function (name) {
                    var opt = document.createElement("option");
                    opt.value = name;
                    opt.textContent = name + (name === M.state.branch ? " *" : "");
                    sel.appendChild(opt);
                });
                if (M.state.branch && names.indexOf(M.state.branch) !== -1) sel.value = M.state.branch;
            })
            .catch(function () {   });
    }

    function switchBranch(name) {
        if (!name) return;
        D.api("/api/git/branch/" + encodeURIComponent(name) + "?repo=" + encodeURIComponent(M.repoName()), {
            method: "POST",
        }).then(function (data) {
            if (data && data.status === "failure") {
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
        D.api("/api/git/log?repo=" + encodeURIComponent(M.repoName()))
            .then(function (data) {
                M.state.log = (data && data.log) || (data && data.commits) || [];
            })
            .catch(function (err) {
                console.debug("[gb-vibe] Git log fetch failed:", err);
            });
    }

    function pullBranch() {
        D.api("/api/git/pull?repo=" + encodeURIComponent(M.repoName()), { method: "POST" })
            .then(function (data) {
                if (data && data.status === "failure") {
                    notifyGit(t("vibe-git-pull-failed", "Pull failed: {reason}", { reason: (data && data.error) || t("vibe-unknown-error", "unknown") }), "error");
                } else {
                    M.refreshAll();
                }
            })
            .catch(function (err) { notifyGit(t("vibe-git-pull-error", "Pull error: {reason}", { reason: err }), "error"); });
    }

    function pushBranch() {
        var btn = document.getElementById("vibeGitPushBtn");
        if (btn) { btn.disabled = true; btn.textContent = t("vibe-git-pushing", "Pushing…"); }
        D.api("/api/git/push?repo=" + encodeURIComponent(M.repoName()), { method: "POST" })
            .then(function (data) {
                if (data && (data.status === "failure" || data.success === false)) {
                    notifyGit(t("vibe-git-push-failed", "Push failed: {reason}", { reason: (data && data.error) || t("vibe-unknown-error", "unknown") }), "error");
                } else {
                    M.loadStatus();
                    M.loadLog();
                }
            })
            .catch(function (err) { notifyGit(t("vibe-git-push-error", "Push error: {reason}", { reason: err }), "error"); })
            .finally(function () {
                if (btn) { btn.disabled = false; btn.textContent = "⤒ Push"; }
            });
    }

    function commit(andPush) {
        andPush = andPush === true;
        var msg = document.getElementById("vibeGitMessage");
        var btn = document.getElementById("vibeGitCommitBtn");
        var pushBtn = document.getElementById("vibeGitCommitPushBtn");
        if (!msg || !msg.value.trim() || commitInFlight) return;
        if (M.state.statusReady !== true) {
            notifyGit(t("vibe-git-status-required", "Refresh Git status successfully before committing."), "error");
            return;
        }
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
            body: { message: msg.value.trim(), repo: M.repoName(), files: files },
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
            if (btn) { btn.disabled = false; btn.textContent = "Commit"; }
            if (pushBtn) pushBtn.disabled = false;
            commitInFlight = false;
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
})(window.VibeDialogs);
