(function (D) {
    "use strict";
    var M = D.__git;
    var D = window.VibeDialogs;

    function t(key, fallback, params) {
        const value = window.gbT ? window.gbT(key, fallback, params) : fallback;
        if (value !== fallback || !params) return value;
        return Object.keys(params).reduce(function (text, name) {
            return text.replace(new RegExp("\\{\\s*" + name + "\\s*\\}", "g"), params[name]);
        }, fallback);
    }

    function renderCrumb() {
        var crumb = document.getElementById("vibeGitCrumb");
        if (!crumb) return;
        crumb.innerHTML = "";
        if (!M.state.selected) {
            var repoLink = D.el("span", "vibe-git-crumb-link", M.repoName());
            repoLink.addEventListener("click", function () { M.openTree(""); });
            crumb.appendChild(repoLink);
            if (M.state.path) {
                var parts = M.state.path.split("/");
                var acc = "";
                parts.forEach(function (part) {
                    acc = acc ? acc + "/" + part : part;
                    crumb.appendChild(D.el("span", "vibe-git-crumb-sep", " / "));
                    var seg = acc;
                    var link = D.el("span", "vibe-git-crumb-link", part);
                    link.addEventListener("click", function () { M.openTree(seg); });
                    crumb.appendChild(link);
                });
            }
        } else {
            var back = D.el("span", "vibe-git-crumb-link", "← " + M.repoName());
            back.addEventListener("click", function () {
                M.state.selected = null;
                M.openTree(M.state.path);
            });
            crumb.appendChild(back);
            crumb.appendChild(D.el("span", "vibe-git-crumb-sep", " / "));
            crumb.appendChild(D.el("span", "vibe-git-crumb-file", M.state.selected));
        }
    }

    function openTree(path) {
        M.state.path = path || "";
        M.state.selected = null;
        M.renderCrumb();
        M.loadTree();
    }

    function loadTree() {
        var grid = document.getElementById("vibeGitMain");
        var repo = M.repoName();
        if (!repo) {
            if (grid) {
                grid.innerHTML = '<div class="vibe-empty vibe-git-state-error" role="status" aria-live="polite" data-state="unavailable">' +
                    D.esc(t("vibe-git-no-project", "Select a project before using Source Control.")) + "</div>";
            }
            return;
        }
        if (grid) grid.innerHTML = '<div class="vibe-empty">Loading tree…</div>';
        D.api("/api/git/tree?repo=" + encodeURIComponent(repo) +
            "&path=" + encodeURIComponent(M.state.path))
            .then(function (data) {
                if (M.repoName() !== repo) return;
                if (data && (data.error || data.success === false)) {
                    var reason = data.error || t("vibe-unknown-error", "unknown");
                    if (grid) {
                        grid.innerHTML = '<div class="vibe-empty vibe-git-state-error" role="status" aria-live="polite" data-state="error">' +
                            D.esc(t("vibe-git-tree-load-failed", "Could not load the file tree: {reason}", { reason: reason })) +
                            "</div>";
                    }
                    return;
                }
                M.state.tree = (data && data.entries) || [];
                M.renderTree();
            })
            .catch(function (err) {
                if (M.repoName() !== repo || !grid) return;
                grid.innerHTML = '<div class="vibe-empty vibe-git-state-error" role="status" aria-live="polite" data-state="error">' +
                    D.esc(t("vibe-git-tree-load-failed", "Could not load the file tree: {reason}", { reason: err })) +
                    "</div>";
            });
    }

    function renderTree() {
        var grid = document.getElementById("vibeGitMain");
        if (!grid) return;
        var map = M.statusMap();
        if (!M.state.tree.length) {
            grid.innerHTML = '<div class="vibe-empty">Empty directory.</div>';
            return;
        }
        var list = D.el("div", "vibe-git-list");
        M.state.tree.forEach(function (entry) {
            var row = D.el("div", "vibe-git-row" + (entry.is_dir ? " is-dir" : ""));
            var icon = D.el("span", "vibe-git-icon", entry.is_dir ? "📁" : "📄");
            var name = D.el("span", "vibe-git-name", M.fileName(entry.path));
            row.appendChild(icon);
            row.appendChild(name);
            if (map[entry.path]) {
                row.appendChild(D.el("span", M.badgeClass(map[entry.path]), map[entry.path]));
            }
            row.addEventListener("click", function () {
                if (entry.is_dir) {
                    M.openTree(entry.path);
                } else {
                    M.state.selected = entry.path;
                    M.renderCrumb();
                    M.loadDiff();
                }
            });
            list.appendChild(row);
        });
        grid.innerHTML = "";
        grid.appendChild(list);
    }

    function fileName(path) {
        var parts = String(path || "").split("/");
        return parts[parts.length - 1] || path;
    }

    function emptyDiffMessage(data) {
        var state = data && data.state ? String(data.state) : "";
        if (state === "error" || (data && data.error)) {
            return t("vibe-git-diff-git-error", "Git error: {reason}", {
                reason: (data && data.error) || t("vibe-unknown-error", "unknown"),
            });
        }
        switch (state) {
            case "empty": return t("vibe-git-diff-empty", "This file is empty — nothing to review.");
            case "binary": return t("vibe-git-diff-binary", "Binary file — no textual diff to display.");
            case "unavailable": return t("vibe-git-diff-unavailable", "File unavailable — it may have been moved or deleted.");
            case "oversized": return t("vibe-git-diff-oversized", "File is too large to preview.");
            default: return t("vibe-git-diff-unchanged", "No textual changes.");
        }
    }

    function loadDiff() {
        var grid = document.getElementById("vibeGitMain");
        var repo = M.repoName();
        if (!M.state.selected) {
            M.loadTree();
            return;
        }
        if (!repo) {
            if (grid) {
                grid.innerHTML = '<div class="vibe-empty vibe-git-state-error" role="status" aria-live="polite" data-state="unavailable">' +
                    D.esc(t("vibe-git-no-project", "Select a project before using Source Control.")) + "</div>";
            }
            return;
        }
        M.renderCrumb();
        if (grid) grid.innerHTML = '<div class="vibe-empty">Loading diff…</div>';
        D.api("/api/git/diff/" + encodeURIComponent(M.state.selected) + "?repo=" +
            encodeURIComponent(repo))
            .then(function (data) {
                if (M.repoName() !== repo || !grid) return;
                var diff = data && data.diff != null ? String(data.diff) : "";
                if (diff.trim()) {
                    grid.innerHTML = '<div class="vibe-diff"><pre>' +
                        M.highlightDiff(diff) + "</pre></div>";
                } else {
                    var state = data && data.state ? String(data.state) : "unchanged";
                    grid.innerHTML = '<div class="vibe-empty vibe-git-diff-state" data-state="' +
                        D.esc(state) + '">' + D.esc(emptyDiffMessage(data)) + "</div>";
                }
            })
            .catch(function (err) {
                if (M.repoName() !== repo || !grid) return;
                grid.innerHTML = '<div class="vibe-empty vibe-git-diff-state" data-state="error">' +
                    D.esc(t("vibe-git-diff-request-error", "Could not load the diff: {reason}", { reason: err })) +
                    "</div>";
            });
    }

    function highlightDiff(text) {
        return text.split("\n").map(function (line) {
            var esc = D.esc(line);
            if (line.indexOf("+++") === 0 || line.indexOf("---") === 0 || line.indexOf("diff ") === 0) {
                return '<span class="vibe-diff-meta">' + esc + "</span>";
            }
            if (line.indexOf("@@") === 0) return '<span class="vibe-diff-hunk">' + esc + "</span>";
            if (line.indexOf("+") === 0) return '<span class="vibe-diff-add">' + esc + "</span>";
            if (line.indexOf("-") === 0) return '<span class="vibe-diff-del">' + esc + "</span>";
            return esc;
        }).join("\n");
    }

    M.renderCrumb = renderCrumb;
    M.openTree = openTree;
    M.loadTree = loadTree;
    M.renderTree = renderTree;
    M.fileName = fileName;
    M.loadDiff = loadDiff;
    M.highlightDiff = highlightDiff;
    M.emptyDiffMessage = emptyDiffMessage;
})(window.VibeDialogs);
