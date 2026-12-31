"use strict";
/* Standalone Editor workspace: file tree, open/edit/save. Search, format and
 * git live in 07b_editor_workspace_tools.js through the shared controller. */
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
    var root = bootRoot;
    if (!root || typeof root.querySelector !== "function") return;
    var registry = window.GBEditorWorkspace = window.GBEditorWorkspace || {
        controllers: [],
        register: function (item) {
            for (var i = 0; i < this.controllers.length; i += 1) {
                if (this.controllers[i].root === item.root) {
                    this.controllers[i] = item;
                    return item;
                }
            }
            this.controllers.push(item);
            return item;
        },
        find: function (scope) {
            for (var i = 0; i < this.controllers.length; i += 1) {
                if (this.controllers[i].root === scope) return this.controllers[i];
            }
            return null;
        }
    };
    if (registry.find(root)) return;

    function makeController() {
        function q(selector) {
            return root.querySelector(selector) || (root === document ? null : document.querySelector(selector));
        }
        function qa(selector) {
            return Array.prototype.slice.call(root.querySelectorAll(selector));
        }
        function t(key, fallback, params) {
            var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
            text = text == null ? "" : String(text);
            Object.keys(params || {}).forEach(function (name) {
                text = text.split("{" + name + "}").join(String(params[name]));
            });
            return text;
        }
        function esc(value) {
            return String(value == null ? "" : value)
                .replace(/&/g, "&amp;").replace(/</g, "&lt;")
                .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
        }
        function api(path, options) {
            var opts = Object.assign({ credentials: "same-origin" }, options || {});
            if (typeof window.authFetch === "function") return window.authFetch(path, opts);
            if (typeof window.gbEditorCsrfHeaders === "function") {
                opts.headers = window.gbEditorCsrfHeaders(opts.headers);
            }
            return fetch(path, opts);
        }
        async function readJson(response) {
            if (!response || typeof response.json !== "function") return null;
            try { return await response.json(); } catch (err) { return null; }
        }
        function encodePath(path) {
            return String(path || "").split("/").map(encodeURIComponent).join("/");
        }
        function fileUrl(path) {
            return "/api/editor/file/" + encodePath(path);
        }
        function listen(target, type, handler) {
            if (!target || typeof target.addEventListener !== "function") return;
            if (RT && root) RT.listen(root, target, type, handler);
            else target.addEventListener(type, handler);
        }
        function showState(text, isError) {
            var el = q("#editor-workspace-state");
            if (!el) return;
            el.textContent = text || "";
            el.dataset.state = isError ? "error" : "";
        }
        function statusFailure(response, fallbackKey) {
            if (response && (response.status === 401 || response.status === 403)) {
                return t("editor-workspace-permission-denied", "You do not have permission to edit this workspace.");
            }
            return t(fallbackKey, "Editor service unavailable. Try again.");
        }
        function editorInstance() {
            if (root && root.__gbEditorInstance) return root.__gbEditorInstance;
            if (root === document && window.gbEditorInstance) return window.gbEditorInstance;
            return null;
        }
        function editorContent() {
            var mi = editorInstance();
            if (mi && typeof mi.getValue === "function") return mi.getValue();
            var ta = q("#text-editor");
            return ta ? ta.value : "";
        }
        function setEditorValue(value) {
            var text = String(value == null ? "" : value);
            var ta = q("#text-editor");
            if (ta && ta.value !== text) ta.value = text;
            var mi = editorInstance();
            if (mi && typeof mi.setValue === "function") {
                if (mi.getValue() !== text) mi.setValue(text);
            } else if (root && root.__gbEditorInstance && root.__gbEditorInstance.setValue) {
                root.__gbEditorInstance.setValue(text);
            }
        }
        function projectContext() {
            if (root && root.__gbWindowParams && (root.__gbWindowParams.project || root.__gbWindowParams.vibe)) return true;
            var host = root && root.closest ? root.closest('[id^="window-"]') : null;
            if (host && host.__gbWindowParams && (host.__gbWindowParams.project || host.__gbWindowParams.vibe)) return true;
            if (window.__gbAppParams__ && window.__gbAppParams__.project) return true;
            if (window.__EDITOR_VIBE_PROJECT__) return true;
            try { return new URLSearchParams(window.location.search).has("project"); } catch (err) { return false; }
        }
        function fileCtxPath() {
            if (typeof window.gbEditorFileCtx === "function") {
                var ctx = window.gbEditorFileCtx(root || document);
                if (ctx && ctx.path) return ctx.path;
            }
            return root && root.dataset ? (root.dataset.gbFilePath || "") : "";
        }
        var state = {
            mode: "workspace", activePath: "", savedContent: "", revision: "",
            files: [], loaded: false, openSeq: 0, started: false, gitSelected: "", gitDiffSeq: 0
        };
        function syncDirty() {
            var dirty = state.activePath && editorContent() !== state.savedContent;
            var indicator = q("#dirty-indicator");
            if (indicator) indicator.style.display = dirty ? "inline-block" : "none";
        }
        function setActiveFile(path) {
            state.activePath = String(path || "");
            if (root) root.__workspaceFilePath = state.activePath;
            var name = state.activePath.split("/").pop();
            var fnEl = q("#editor-filename");
            var fpEl = q("#editor-filepath");
            if (fnEl) fnEl.textContent = name;
            if (fpEl) fpEl.textContent = t("editor-workspace-path", "Workspace · {path}", { path: state.activePath });
            var ext = name.indexOf(".") !== -1 ? name.split(".").pop().toUpperCase() : "TXT";
            var typeEl = q("#file-type");
            if (typeEl) typeEl.textContent = ext;
            qa("#editor-tree [data-workspace-path]").forEach(function (node) {
                var active = node.getAttribute("data-workspace-path") === state.activePath;
                node.classList.toggle("active", active);
                if (active) node.setAttribute("aria-current", "true");
                else node.removeAttribute("aria-current");
            });
        }
        function renderTreeMessage(message, retry) {
            var tree = q("#editor-tree");
            if (!tree) return;
            tree.innerHTML = "";
            var box = document.createElement("div");
            box.className = "editor-tree-empty";
            box.setAttribute("role", "status");
            box.setAttribute("aria-live", "polite");
            var msg = document.createElement("div");
            msg.textContent = message;
            box.appendChild(msg);
            if (typeof retry === "function") {
                var button = document.createElement("button");
                button.type = "button";
                button.className = "btn btn-small";
                button.textContent = t("action-retry", "Retry");
                listen(button, "click", function (event) {
                    if (event && event.preventDefault) event.preventDefault();
                    if (button.disabled) return;
                    button.disabled = true;
                    retry();
                });
                box.appendChild(button);
            }
            tree.appendChild(box);
        }
        function renderTree(files) {
            var tree = q("#editor-tree");
            if (!tree) return;
            if (!files.length) {
                renderTreeMessage(t("editor-workspace-empty", "Workspace is empty — run the agent or create files."));
                return;
            }
            tree.innerHTML = "";
            files.forEach(function (path) {
                var row = document.createElement("button");
                row.type = "button";
                row.className = "editor-tree-file" + (path === state.activePath ? " active" : "");
                row.setAttribute("data-workspace-path", path);
                row.title = path;
                var icon = document.createElement("span");
                icon.setAttribute("aria-hidden", "true");
                icon.textContent = "\ud83d\udcc4";
                var label = document.createElement("span");
                label.textContent = path;
                row.appendChild(icon);
                row.appendChild(label);
                listen(row, "click", function () { openWorkspaceFile(path); });
                tree.appendChild(row);
            });
        }
        function gotoLine(line) {
            var target = parseInt(line, 10);
            if (!isFinite(target) || target < 1) return;
            var mi = editorInstance();
            if (mi && typeof mi.revealLineInCenter === "function" && typeof mi.setPosition === "function") {
                mi.setPosition({ lineNumber: target, column: 1 });
                mi.revealLineInCenter(target);
                return;
            }
            var ta = q("#text-editor");
            if (!ta) return;
            var lines = String(ta.value || "").split("\n");
            var offset = 0;
            for (var i = 1; i < target && i < lines.length; i += 1) offset += lines[i - 1].length + 1;
            if (typeof ta.setSelectionRange === "function") ta.setSelectionRange(offset, offset);
            if (typeof ta.focus === "function") ta.focus();
        }
        async function openWorkspaceFile(path, line) {
            if (!path) return;
            var seq = ++state.openSeq;
            try {
                var response = await api(fileUrl(path));
                if (seq !== state.openSeq) return;
                if (!response.ok) {
                    if (response.status === 401 || response.status === 403) {
                        showState(t("editor-workspace-permission-denied", "You do not have permission to edit this workspace."), true);
                    } else {
                        showState(t("editor-workspace-file-open-failed", "Could not open {path}.", { path: path }), true);
                    }
                    return;
                }
                var data = await readJson(response);
                if (seq !== state.openSeq) return;
                if (!data || typeof data.content !== "string") {
                    showState(t("editor-workspace-file-open-failed", "Could not open {path}.", { path: path }), true);
                    return;
                }
                state.savedContent = data.content;
                state.revision = data.revision || "";
                setEditorValue(data.content);
                setActiveFile(path);
                syncDirty();
                showState("", false);
                if (line) gotoLine(line);
            } catch (err) {
                if (seq !== state.openSeq) return;
                showState(t("editor-workspace-file-open-failed", "Could not open {path}.", { path: path }), true);
            }
        }
        function saveWorkspace() {
            if (!state.activePath) {
                showState(t("editor-workspace-save-failed", "Could not save {path}.", { path: "" }), true);
                return false;
            }
            var path = state.activePath;
            var content = editorContent();
            var spinner = q("#save-spinner");
            if (spinner) spinner.style.display = "inline-block";
            var body = { content: content };
            if (state.revision) body.expected_revision = state.revision;
            (async function () {
                try {
                    var response = await api(fileUrl(path), {
                        method: "POST",
                        headers: { "Content-Type": "application/json" },
                        body: JSON.stringify(body)
                    });
                    if (spinner) spinner.style.display = "none";
                    if (response.status === 409) {
                        showState(t("editor-concurrent-change",
                            "This file changed on disk. Compare both versions before saving."), true);
                        if (typeof window.showSaveNotification === "function") {
                            window.showSaveNotification({ detail: { successful: false } }, root);
                        }
                        return;
                    }
                    if (!response.ok) {
                        var message = (response.status === 401 || response.status === 403)
                            ? t("editor-workspace-permission-denied", "You do not have permission to edit this workspace.")
                            : t("editor-workspace-save-failed", "Could not save {path}.", { path: path });
                        showState(message, true);
                        if (typeof window.showSaveNotification === "function") {
                            window.showSaveNotification({ detail: { successful: false } }, root);
                        }
                        return;
                    }
                    var payload = await readJson(response);
                    if (!payload || payload.success === false) {
                        showState(t("editor-workspace-save-failed", "Could not save {path}.", { path: path }), true);
                        if (typeof window.showSaveNotification === "function") {
                            window.showSaveNotification({ detail: { successful: false } }, root);
                        }
                        return;
                    }
                    state.savedContent = content;
                    state.revision = payload.revision || state.revision;
                    syncDirty();
                    showState(t("editor-file-saved", "Saved."), false);
                    if (typeof window.showSaveNotification === "function") {
                        window.showSaveNotification({ detail: { successful: true } }, root);
                    }
                    if (typeof controller.reloadGit === "function") controller.reloadGit();
                } catch (err) {
                    if (spinner) spinner.style.display = "none";
                    showState(t("editor-workspace-offline", "Editor service unavailable. Try again."), true);
                    if (typeof window.showSaveNotification === "function") {
                        window.showSaveNotification({ detail: { successful: false } }, root);
                    }
                }
            })();
            return true;
        }
        function wireRefresh() {
            var refresh = q("#editor-tree-refresh");
            if (!refresh || refresh.dataset.gbEditorWorkspaceRefresh === "1") return;
            refresh.dataset.gbEditorWorkspaceRefresh = "1";
            listen(refresh, "click", function (event) {
                if (event && event.preventDefault) event.preventDefault();
                loadWorkspace();
            });
        }
        async function loadWorkspace() {
            try {
                var response = await api("/api/editor");
                if (!response.ok) {
                    var failure = statusFailure(response, "editor-workspace-offline");
                    renderTreeMessage(failure, loadWorkspace);
                    showState(failure, true);
                    return;
                }
                var payload = await readJson(response);
                if (!payload || payload.success === false) {
                    renderTreeMessage(t("editor-workspace-offline", "Editor service unavailable. Try again."),
                        loadWorkspace);
                    return;
                }
                state.files = Array.isArray(payload.files) ? payload.files : [];
                state.loaded = true;
                var sidebar = q("#editor-sidebar");
                if (sidebar) sidebar.style.display = "flex";
                var label = q("#editor-tree-root");
                if (label) {
                    var name = payload.workspace && payload.workspace.name;
                    label.textContent = name || t("editor-workspace-title", "WORKSPACE");
                }
                renderTree(state.files);
                var searchGroup = q("#workspace-search-group");
                if (searchGroup) searchGroup.style.display = "flex";
                if (typeof controller.onWorkspaceReady === "function") controller.onWorkspaceReady();
                if (!state.activePath && state.files.length) {
                    var requested = (root && root.__workspaceRequestedPath) || "";
                    try {
                        requested = requested || new URLSearchParams(window.location.search).get("path") || "";
                    } catch (err) { requested = ""; }
                    var preferred = requested && state.files.indexOf(requested) !== -1 ? requested
                        : (state.files.indexOf("README.md") !== -1 ? "README.md" : state.files[0]);
                    openWorkspaceFile(preferred);
                }
            } catch (err) {
                renderTreeMessage(t("editor-workspace-offline", "Editor service unavailable. Try again."),
                    loadWorkspace);
            }
        }
        function start() {
            if (state.started) return;
            var container = q(".editor-container") ||
                (root.classList && root.classList.contains("editor-container") ? root : null);
            if (!container) return;
            state.started = true;
            if (projectContext()) state.mode = "project";
            else if (fileCtxPath()) state.mode = "file";
            else state.mode = "workspace";
            var ta = q("#text-editor");
            if (ta) {
                listen(ta, "input", function () {
                    if (state.activePath) syncDirty();
                });
            }
            if (state.mode === "workspace") {
                wireRefresh();
                root.__gbEditorWorkspaceSave = saveWorkspace;
                loadWorkspace();
            }
            if (RT) {
                RT.onCleanup(root, function () {
                    state.started = false;
                    if (root && root.__gbEditorWorkspaceSave === saveWorkspace) delete root.__gbEditorWorkspaceSave;
                    registry.controllers = registry.controllers.filter(function (item) { return item !== controller; });
                });
            }
        }
        var controller = {
            root: root, state: state, q: q, qa: qa, t: t, esc: esc, api: api, readJson: readJson,
            encodePath: encodePath, fileUrl: fileUrl, listen: listen, showState: showState,
            statusFailure: statusFailure, editorInstance: editorInstance, editorContent: editorContent,
            setEditorValue: setEditorValue, syncDirty: syncDirty, gotoLine: gotoLine,
            openFile: openWorkspaceFile, save: saveWorkspace, loadWorkspace: loadWorkspace,
            start: start
        };
        registry.register(controller);
        return controller;
    }

    var controller = makeController();
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", controller.start, { once: true });
    } else {
        controller.start();
    }
})(window, document);
