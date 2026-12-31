"use strict";
/* Editor workspace tools: shared Format plus workspace Search and Source
 * Control (status, diff, local commit). Uses the controller from
 * 07_editor_workspace.js so each mounted window keeps its own state. */
(function (window, document) {
    var RT = window.GBEditorRuntime || null;
    var bootRoot = RT ? (RT.scriptRoot() || RT.resolveRoot()) : null;
    if (!bootRoot && document.currentScript && document.currentScript.closest) {
        bootRoot = document.currentScript.closest('[id^="window-body-"]') ||
            document.currentScript.closest(".editor-container");
    }
    if (!bootRoot) {
        var bodies = document.querySelectorAll('[id^="window-body-editor"]');
        bootRoot = bodies.length ? bodies[bodies.length - 1] : document;
    }
    var registry = window.GBEditorWorkspace;
    var C = registry && typeof registry.find === "function" ? registry.find(bootRoot) : null;
    if (!C) return;
    var q = C.q;
    var t = C.t;
    var esc = C.esc;
    var api = C.api;
    var listen = C.listen;
    var showState = C.showState;
    var state = C.state;
    var readJson = C.readJson;

    /* ── Shared Format (workspace, project buffer and Drive file modes) ── */
    function wireFormat() {
        var button = q("#editor-format");
        if (!button || button.dataset.gbEditorFormatWired === "1") return;
        button.dataset.gbEditorFormatWired = "1";
        listen(button, "click", function (event) {
            if (event && event.preventDefault) event.preventDefault();
            formatActive();
        });
    }
    async function formatActive() {
        var changes = window.GBEditorChanges;
        var instance = changes && typeof changes.instanceFor === "function" ? changes.instanceFor(C.root) : null;
        var buffer = instance && typeof instance.activeBuffer === "function" ? instance.activeBuffer() : null;
        var fileNameEl = q("#editor-filename");
        var path = (buffer && buffer.path) || state.activePath ||
            ((fileNameEl && fileNameEl.textContent) || "");
        var content = buffer ? buffer.value : C.editorContent();
        try {
            var response = await api("/api/editor/format", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ content: content, path: path })
            });
            if (!response.ok) {
                showState(C.statusFailure(response, "editor-format-failed"), true);
                return;
            }
            var payload = await readJson(response);
            if (!payload || typeof payload.content !== "string" || payload.formatted === false) {
                showState(t("editor-format-invalid", "Could not format this file."), true);
                return;
            }
            if (payload.content !== content) {
                if (buffer && instance && typeof instance.applyBufferValue === "function") {
                    instance.applyBufferValue(buffer, payload.content, { source: "user" });
                } else {
                    C.setEditorValue(payload.content);
                    if (state.activePath) C.syncDirty();
                }
            }
            var message = payload.changed ? t("editor-formatted", "Formatted.")
                : t("editor-format-no-change", "No formatting changes.");
            if (instance && typeof instance.showState === "function") instance.showState(message, false);
            else showState(message, false);
        } catch (err) {
            showState(t("editor-format-failed", "Format failed. Try again."), true);
        }
    }

    /* ── Search ── */
    async function runSearch() {
        var input = q("#editor-search-input");
        var section = q("#editor-search-section");
        var results = q("#editor-search-results");
        var count = q("#editor-search-count");
        if (!input || !section || !results) return;
        var query = String(input.value || "").trim();
        if (!query) {
            section.hidden = true;
            results.innerHTML = "";
            if (count) count.textContent = "";
            return;
        }
        var seq = (state.searchSeq || 0) + 1;
        state.searchSeq = seq;
        section.hidden = false;
        results.textContent = t("editor-search-loading", "Searching…");
        try {
            var response = await api("/api/editor/search?q=" + encodeURIComponent(query));
            if (seq !== state.searchSeq) return;
            if (!response.ok) {
                var failure = C.statusFailure(response, "editor-search-failed");
                results.textContent = failure;
                if (count) count.textContent = "";
                showState(failure, true);
                return;
            }
            var payload = await readJson(response);
            if (seq !== state.searchSeq) return;
            var matches = payload && Array.isArray(payload.matches) ? payload.matches : [];
            results.innerHTML = "";
            if (count) count.textContent = String(matches.length) + (payload && payload.truncated ? "+" : "");
            if (!matches.length) {
                var empty = document.createElement("div");
                empty.className = "editor-search-empty";
                empty.textContent = t("editor-search-empty", "No matches found.");
                results.appendChild(empty);
                return;
            }
            matches.forEach(function (match) {
                var row = document.createElement("button");
                row.type = "button";
                row.className = "editor-search-row";
                var line = document.createElement("span");
                line.className = "editor-search-path";
                line.textContent = t("editor-search-result-line", "{path}:{line}", {
                    path: match.path, line: match.line
                });
                var preview = document.createElement("span");
                preview.className = "editor-search-preview";
                preview.textContent = match.preview || "";
                row.appendChild(line);
                row.appendChild(preview);
                listen(row, "click", function () { C.openFile(match.path, match.line); });
                results.appendChild(row);
            });
            showState(t("editor-search-results-count", "{count} match(es)", { count: matches.length }), false);
        } catch (err) {
            if (seq !== state.searchSeq) return;
            results.textContent = t("editor-search-failed", "Search failed. Try again.");
        }
    }
    function wireSearch() {
        var input = q("#editor-search-input");
        var button = q("#editor-search-button");
        if (button && button.dataset.gbEditorSearchWired !== "1") {
            button.dataset.gbEditorSearchWired = "1";
            listen(button, "click", function (event) {
                if (event && event.preventDefault) event.preventDefault();
                runSearch();
            });
        }
        if (input && input.dataset.gbEditorSearchWired !== "1") {
            input.dataset.gbEditorSearchWired = "1";
            listen(input, "keydown", function (event) {
                if (event && event.key === "Enter") {
                    event.preventDefault();
                    runSearch();
                }
            });
        }
    }

    /* ── Source Control ── */
    function statusLabel(status) {
        var key = "editor-git-status-" + String(status || "changed");
        return t(key, String(status || "changed"));
    }
    function renderDiff(diffText) {
        var el = q("#editor-git-diff");
        if (!el) return;
        el.hidden = false;
        if (!diffText) {
            el.innerHTML = '<div class="editor-search-empty">' +
                esc(t("editor-git-diff-empty", "Select a changed file to view its diff.")) + "</div>";
            return;
        }
        el.innerHTML = String(diffText).split("\n").map(function (line) {
            var cls = "";
            if (line.startsWith("+") && !line.startsWith("+++")) cls = "add";
            else if (line.startsWith("-") && !line.startsWith("---")) cls = "del";
            return '<div class="editor-diff-line ' + cls + '">' + esc(line) + "</div>";
        }).join("");
    }
    async function loadGitDiff(file) {
        var diffSeq = ++state.gitDiffSeq;
        state.gitSelected = file;
        C.qa("#editor-git-list .editor-git-row").forEach(function (node) {
            node.classList.toggle("active", node.getAttribute("data-git-file") === file);
        });
        try {
            var response = await api("/api/editor/git/diff/" + C.encodePath(file));
            if (diffSeq !== state.gitDiffSeq) return;
            if (!response.ok) {
                renderDiff(t("editor-git-diff-failed", "Could not load the diff for {path}.", { path: file }));
                return;
            }
            var payload = await readJson(response);
            if (diffSeq !== state.gitDiffSeq) return;
            if (!payload || payload.success === false || payload.state === "error") {
                renderDiff(t("editor-git-diff-failed", "Could not load the diff for {path}.", { path: file }));
                return;
            }
            if (payload.state === "binary" || payload.state === "oversized" || payload.state === "unavailable") {
                renderDiff(t("editor-git-diff-unavailable", "Diff unavailable for this file."));
                return;
            }
            renderDiff(payload.diff || "");
        } catch (err) {
            if (diffSeq !== state.gitDiffSeq) return;
            renderDiff(t("editor-git-diff-failed", "Could not load the diff for {path}.", { path: file }));
        }
    }
    async function loadGit() {
        if (state.mode !== "workspace") return;
        var section = q("#editor-git-section");
        if (!section) return;
        section.hidden = false;
        var summary = q("#editor-git-summary");
        var branchEl = q("#editor-git-branch");
        var list = q("#editor-git-list");
        var commitButton = q("#editor-git-commit");
        function clearGitState() {
            state.gitDiffSeq += 1;
            state.gitFiles = [];
            state.gitSelected = "";
            if (branchEl) branchEl.textContent = "";
            if (list) list.innerHTML = "";
            if (commitButton) commitButton.disabled = true;
            renderDiff("");
        }
        if (summary) summary.textContent = t("editor-git-loading", "Loading changes…");
        try {
            var response = await api("/api/editor/git/status");
            if (!response.ok) {
                if (summary) {
                    summary.textContent = C.statusFailure(response, "editor-git-failed");
                    summary.dataset.state = "error";
                }
                clearGitState();
                return;
            }
            var payload = await readJson(response);
            if (!payload || payload.code === "editor-git-no-repo") {
                if (summary) {
                    summary.textContent = t("editor-git-no-repo", "Git repository unavailable for this workspace.");
                    summary.dataset.state = "error";
                }
                clearGitState();
                return;
            }
            if (payload.success === false) {
                if (summary) {
                    summary.textContent = t("editor-git-failed", "Could not load git status.");
                    summary.dataset.state = "error";
                }
                clearGitState();
                return;
            }
            if (summary) summary.dataset.state = "";
            if (branchEl) {
                branchEl.textContent = payload.branch
                    ? t("editor-git-branch", "Branch: {branch}", { branch: payload.branch }) : "";
            }
            state.gitFiles = Array.isArray(payload.files) ? payload.files : [];
            if (!state.gitFiles.length) {
                if (summary) summary.textContent = t("editor-git-clean", "Working tree clean.");
                if (list) list.innerHTML = "";
                if (commitButton) commitButton.disabled = true;
                renderDiff("");
                return;
            }
            if (summary) {
                summary.textContent = t("editor-git-change-count", "{count} changed file(s)", { count: state.gitFiles.length });
            }
            if (commitButton) commitButton.disabled = false;
            if (list) {
                list.innerHTML = "";
                state.gitFiles.forEach(function (item) {
                    var file = item.file || item.path || "";
                    var row = document.createElement("button");
                    row.type = "button";
                    row.className = "editor-git-row" + (file === state.gitSelected ? " active" : "");
                    row.setAttribute("data-git-file", file);
                    row.setAttribute("aria-label", t("editor-git-file-status", "{path} ({status})", {
                        path: file, status: statusLabel(item.status)
                    }));
                    row.innerHTML = '<span class="editor-git-path">' + esc(file) + "</span>" +
                        '<span class="editor-git-badge">' + esc(item.letter || "M") + "</span>" +
                        '<span class="editor-git-status">' + esc(statusLabel(item.status)) + "</span>";
                    listen(row, "click", function () { loadGitDiff(file); });
                    list.appendChild(row);
                });
            }
            var selected = state.gitFiles.some(function (item) {
                return (item.file || item.path || "") === state.gitSelected;
            }) ? state.gitSelected : (state.gitFiles[0].file || state.gitFiles[0].path || "");
            loadGitDiff(selected);
        } catch (err) {
            if (summary) {
                summary.textContent = t("editor-git-failed", "Could not load git status.");
                summary.dataset.state = "error";
            }
            clearGitState();
        }
    }
    function wireGitCommit() {
        var form = q("#editor-git-commit-form");
        if (!form || form.dataset.gbEditorGitWired === "1") return;
        form.dataset.gbEditorGitWired = "1";
        listen(form, "submit", async function (event) {
            if (event && event.preventDefault) event.preventDefault();
            var input = q("#editor-git-message");
            var button = q("#editor-git-commit");
            var message = input ? input.value.trim() : "";
            if (!message) {
                showState(t("editor-git-message-required", "Enter a commit message."), true);
                if (input && typeof input.focus === "function") input.focus();
                return;
            }
            if (button) button.disabled = true;
            showState(t("editor-git-committing", "Committing…"), false);
            try {
                var response = await api("/api/editor/git/commit", {
                    method: "POST",
                    headers: { "Content-Type": "application/json" },
                    body: JSON.stringify({ message: message })
                });
                var payload = await readJson(response);
                if (!response.ok) {
                    showState(response.status === 400
                        ? t("editor-git-message-required", "Enter a commit message.")
                        : C.statusFailure(response, "editor-git-commit-failed"), true);
                    return;
                }
                if (!payload || payload.success === false) {
                    var code = payload && payload.code;
                    var nothing = code === "editor-git-nothing-to-commit";
                    showState(t(nothing ? "editor-git-nothing-to-commit" : "editor-git-commit-failed",
                        nothing ? "Nothing to commit." : "Commit failed. Check your message and changes."), true);
                    return;
                }
                if (input) input.value = "";
                showState(t("editor-git-committed", "Committed."), false);
                await loadGit();
            } catch (err) {
                showState(t("editor-workspace-offline", "Editor service unavailable. Try again."), true);
            } finally {
                if (button) button.disabled = false;
            }
        });
    }

    C.formatActive = formatActive;
    C.wireFormat = wireFormat;
    C.runSearch = runSearch;
    C.loadGit = loadGit;
    C.loadGitDiff = loadGitDiff;
    C.reloadGit = loadGit;
    C.onWorkspaceReady = function () {
        wireSearch();
        loadGit();
    };

    function init() {
        wireFormat();
        if (state.mode === "workspace") {
            wireGitCommit();
            wireSearch();
            if (state.loaded) loadGit();
        }
    }
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", init, { once: true });
    } else {
        init();
    }
})(window, document);
