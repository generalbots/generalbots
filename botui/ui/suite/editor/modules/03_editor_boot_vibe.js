"use strict";
/* #4505 — repeatable Vibe project explorer boot for each mounted Editor window.
 * State, listeners, timers, Monaco readiness and save fallback are scoped to the
 * window root and released on close; project load failures offer Retry. */
(function (window, document) {
    var RT = window.GBEditorRuntime || null;
    var bootRoot = RT ? (RT.scriptRoot() || RT.resolveRoot()) : null;
    if (!bootRoot && document.currentScript && document.currentScript.closest) {
        bootRoot = document.currentScript.closest('[id^="window-body-"]') || document.currentScript.closest(".editor-container");
    }
    if (!bootRoot) {
        var bodies = document.querySelectorAll('[id^="window-body-editor"]');
        bootRoot = bodies.length ? bodies[bodies.length - 1] : document;
    }
    var root = bootRoot;
    if (RT) RT.mount(root);
    var host = root && root.closest ? root.closest('[id^="window-"]') : null;
    var winId = root && root.id && root.id.indexOf("window-body-") === 0 ? root.id.slice(12) : "";
    var disposed = false;
    var projectId = null;
    var vibeFilePath = null;
    var treeRequestSeq = 0;
    var bootRequestSeq = 0;
    var monacoFallbackTimer = null;

    function alive() {
        if (disposed) return false;
        return RT ? RT.isAlive(root) : true;
    }

    function q(selector) {
        if (root && typeof root.querySelector === "function") return root.querySelector(selector);
        return document.querySelector(selector);
    }

    function qa(selector) {
        if (root && typeof root.querySelectorAll === "function") return Array.prototype.slice.call(root.querySelectorAll(selector));
        return Array.prototype.slice.call(document.querySelectorAll(selector));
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
        return String(value == null ? "" : value).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    }

    function rootParams() {
        if (root && root.__gbWindowParams && typeof root.__gbWindowParams === "object") return root.__gbWindowParams;
        if (host && host.__gbWindowParams && typeof host.__gbWindowParams === "object") return host.__gbWindowParams;
        return null;
    }

    function fileCtx() {
        if (typeof window.gbEditorFileCtx === "function") return window.gbEditorFileCtx(root || document);
        var ds = (root && root.dataset) || {};
        if (ds.gbFilePath) return { bucket: ds.gbFileBucket || "", path: ds.gbFilePath, scope: ds.gbFileScope || "bot" };
        return { bucket: "", path: "", scope: "bot" };
    }

    function vibeProjectContext() {
        if (fileCtx().path) return null;
        var perWindow = rootParams();
        if (perWindow) return perWindow.project || perWindow.vibe || null;
        var p = window.__gbAppParams__ || {};
        if (p.project) return p.project;
        var explicit = window.__EDITOR_VIBE_PROJECT__;
        if (explicit) return explicit;
        var qs = new URLSearchParams(window.location.search);
        return qs.get("project") || null;
    }

    var editorCtx = fileCtx();
    var initialFileName = editorCtx.path || "";
    if (initialFileName) {
        var fileNameOnly = initialFileName.split("/").pop();
        var fnEl = q("#editor-filename");
        var fpEl = q("#editor-filepath");
        if (fnEl) fnEl.textContent = fileNameOnly;
        if (fpEl) fpEl.textContent = initialFileName;
    }

    function decodeBase64Utf8(encoded) {
        var binary = atob(encoded);
        var bytes = new Uint8Array(binary.length);
        for (var i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
        return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    }

    var boots = window.__EDITOR_BOOTS || {};
    var editorBootPromise = (winId && boots[winId]) || window.__EDITOR_BOOT || Promise.resolve();
    editorBootPromise.then(function () {
        if (!alive()) return;
        var filePath = editorCtx.path || "";
        var bucket = editorCtx.bucket || "";
        var scope = editorCtx.scope || "bot";
        if (!filePath) return;
        var isCsv = filePath.toLowerCase().endsWith(".csv");
        var pathParts = filePath.split("/");
        var relativePath = pathParts.slice(2).join("/");
        if (!relativePath) relativePath = filePath;
        window.authFetch("/api/files/download", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ bucket: bucket, path: relativePath, scope: scope })
        }).then(function (r) { return r.json(); }).then(function (data) {
            if (!alive() || !data || !data.content) return;
            var decoded = decodeBase64Utf8(data.content);
            if (isCsv) {
                if (typeof window.switchToCsvMode === "function") window.switchToCsvMode(decoded, root);
            } else {
                var ta = q("#text-editor");
                if (ta) ta.value = decoded;
                var mi = root && root.__monacoEditorInstance;
                if (mi && typeof mi.setValue === "function") mi.setValue(decoded);
            }
        }).catch(function (err) {
            console.warn("Failed to load file:", err);
        });
    });

    function vibeSetEditorValue(content) {
        var ta = q("#text-editor");
        if (ta) ta.value = content;
        var mi = root && root.__monacoEditorInstance;
        if (mi && typeof mi.setValue === "function") mi.setValue(content);
    }

    function vibeEditorContent() {
        var mi = root && root.__monacoEditorInstance;
        if (mi && typeof mi.getValue === "function") return mi.getValue();
        var ta = q("#text-editor");
        return ta ? ta.value : "";
    }

    function vibeSetActiveFile(path) {
        vibeFilePath = path;
        if (root) root.__vibeFilePath = path;
        if (RT && RT.activeRoot() === root) window.vibeFilePath = path;
        else if (!RT) window.vibeFilePath = path;
        var fileName = path.split("/").pop();
        var fnEl = q("#editor-filename");
        var fpEl = q("#editor-filepath");
        if (fnEl) fnEl.textContent = fileName;
        if (fpEl) fpEl.textContent = "dev VM workspace / " + path;
        var dirty = q("#dirty-indicator");
        if (dirty) dirty.style.display = "none";
        qa("#editor-tree .editor-tree-file.active").forEach(function (n) { n.classList.remove("active"); });
        var escaped = window.CSS && CSS.escape ? CSS.escape(path) : String(path).replace(/["\\]/g, "\\$&");
        var node = q('#editor-tree [data-vibe-path="' + escaped + '"]');
        if (node) node.classList.add("active");
    }
    if (root && root !== document) root.__vibeSetActiveFile = vibeSetActiveFile;

    function vibeTreeHtml(files) {
        var tree = {};
        files.forEach(function (p) {
            var parts = p.split("/");
            var node = tree;
            for (var i = 0; i < parts.length; i++) {
                var seg = parts[i];
                if (i === parts.length - 1) {
                    (node.__files = node.__files || []).push(seg);
                } else {
                    node = node[seg] = node[seg] || {};
                }
            }
        });
        function renderFolder(map, prefix) {
            var html = "";
            Object.keys(map).filter(function (k) { return k !== "__files"; }).sort().forEach(function (folder) {
                html += '<div class="editor-tree-folder" data-vibe-folder>' +
                    '<span class="tw">\u25b8</span>\ud83d\udcc1 ' + esc(folder) + "</div>" +
                    '<div class="editor-tree-children" style="display:none">' +
                    renderFolder(map[folder], prefix + folder + "/") + "</div>";
            });
            (map.__files || []).sort().forEach(function (f) {
                var full = prefix + f;
                html += '<div class="editor-tree-file" data-vibe-path="' + esc(full) + '">' +
                    "\ud83d\udcc4 " + esc(f) + "</div>";
            });
            return html;
        }
        return renderFolder(tree, "");
    }

    function showProjectError(retry) {
        if (!alive()) return;
        var tree = q("#editor-tree");
        if (!tree) return;
        tree.innerHTML = "";
        var box = document.createElement("div");
        box.className = "editor-tree-empty editor-tree-error";
        box.setAttribute("role", "status");
        box.setAttribute("aria-live", "polite");
        var msg = document.createElement("div");
        msg.textContent = t("editor-project-load-failed", "Could not load the project workspace.");
        var button = document.createElement("button");
        button.type = "button";
        button.className = "btn btn-small";
        button.setAttribute("data-editor-project-retry", "1");
        button.textContent = t("action-retry", "Retry");
        button.addEventListener("click", function (event) {
            if (event && event.preventDefault) event.preventDefault();
            if (button.disabled) return;
            button.disabled = true;
            if (typeof retry === "function") retry();
        });
        box.appendChild(msg);
        box.appendChild(button);
        tree.appendChild(box);
    }

    function vibeLoadTree() {
        if (!alive()) return;
        var tree = q("#editor-tree");
        if (!tree || !projectId) return;
        var seq = ++treeRequestSeq;
        var loading = t("editor-loading-workspace", "Loading workspace\u2026");
        tree.innerHTML = '<div class="editor-tree-empty">' + esc(loading) + "</div>";
        window.authFetch("/api/vibe/projects/" + encodeURIComponent(projectId) + "/files")
            .then(function (r) {
                if (!r.ok) throw new Error("HTTP " + r.status);
                return r.json();
            })
            .then(function (data) {
                if (!alive() || seq !== treeRequestSeq) return;
                if (!data || data.success === false) throw new Error("workspace files unavailable");
                var files = Array.isArray(data.files) ? data.files : [];
                if (!files.length) {
                    tree.innerHTML = '<div class="editor-tree-empty">' +
                        esc(t("editor-workspace-empty", "Workspace is empty \u2014 run the agent or create files.")) + "</div>";
                    return;
                }
                tree.innerHTML = vibeTreeHtml(files);
                tree.querySelectorAll("[data-vibe-folder]").forEach(function (folder) {
                    folder.addEventListener("click", function () {
                        var children = folder.nextElementSibling;
                        if (!children) return;
                        var open = children.style.display !== "none";
                        children.style.display = open ? "none" : "block";
                        var tw = folder.querySelector(".tw");
                        if (tw) tw.textContent = open ? "\u25b8" : "\u25be";
                    });
                });
                tree.querySelectorAll("[data-vibe-path]").forEach(function (node) {
                    node.addEventListener("click", function () {
                        vibeOpenFile(node.getAttribute("data-vibe-path"));
                    });
                });
                var requested = (root && root.__vibeRequestedPath) || window.__EDITOR_VIBE_PATH ||
                    new URLSearchParams(window.location.search).get("path") || "";
                var first = requested && files.indexOf(requested) !== -1 ? requested
                    : (files.indexOf("index.html") !== -1 ? "index.html"
                    : (files.find(function (f) { return /index\.js$/.test(f); }) || files[0]));
                vibeOpenFile(first);
            })
            .catch(function () {
                if (!alive() || seq !== treeRequestSeq) return;
                showProjectError(vibeLoadTree);
            });
    }

    function vibeOpenFile(path) {
        if (!projectId || !path) return;
        if (window.GBEditorChanges && typeof window.GBEditorChanges.openFileForRoot === "function") {
            window.GBEditorChanges.openFileForRoot(root, path);
            return;
        }
        if (root && root !== document) root.__gbEditorPendingPath = path;
        if (!window.__GB_EDITOR_CHANGES__) return;
        window.authFetch("/api/vibe/projects/" + encodeURIComponent(projectId) + "/files/content?path=" + encodeURIComponent(path))
            .then(function (r) {
                if (!r.ok) throw new Error("HTTP " + r.status);
                return r.json();
            })
            .then(function (data) {
                if (!alive()) return;
                if (data && typeof data.content === "string") {
                    vibeSetEditorValue(data.content);
                    vibeSetActiveFile(path);
                    if (path.toLowerCase().endsWith(".csv") && typeof window.switchToCsvMode === "function") {
                        window.switchToCsvMode(data.content, root);
                    }
                } else {
                    vibeSetActiveFile(path);
                    vibeSetEditorValue("");
                }
            })
            .catch(function (err) { console.warn("workspace file load failed:", err); });
    }

    function csvContentFromRoot() {
        var table = q("#csv-editor table.csv-table");
        if (!table) return vibeEditorContent();
        var headers = Array.from(table.querySelectorAll("thead th")).slice(1).map(function (th) { return th.textContent; });
        var lines = [headers.join(",")];
        table.querySelectorAll("tbody tr").forEach(function (tr) {
            var vals = Array.from(tr.querySelectorAll(".csv-input")).map(function (inp) {
                return '"' + inp.value.replace(/"/g, '""') + '"';
            });
            lines.push(vals.join(","));
        });
        return lines.join("\n");
    }

    function vibeSaveFallback() {
        if (!projectId || !vibeFilePath) return false;
        var spinner = q("#save-spinner");
        if (spinner) spinner.style.display = "inline-block";
        var body = {
            path: vibeFilePath,
            content: root && root.__csvActive ? csvContentFromRoot()
                : (window.__CSV_ACTIVE ? csvContentFromRoot() : vibeEditorContent())
        };
        window.authFetch("/api/vibe/projects/" + encodeURIComponent(projectId) + "/files", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify(body)
        }).then(function (r) {
            if (spinner) spinner.style.display = "none";
            if (!alive()) return;
            if (typeof window.showSaveNotification === "function") {
                window.showSaveNotification({ detail: { successful: r.ok } }, root);
            }
        }).catch(function () {
            if (spinner) spinner.style.display = "none";
            if (!alive()) return;
            if (typeof window.showSaveNotification === "function") {
                window.showSaveNotification({ detail: { successful: false } }, root);
            }
        });
        return true;
    }
    if (root && root !== document) root.__gbEditorVibeSave = vibeSaveFallback;

    function wireExplorerEvents() {
        if (root && root.__vibeExplorerWired) return;
        if (root && root !== document) root.__vibeExplorerWired = true;
        var refresh = q("#editor-tree-refresh");
        if (refresh && refresh.dataset) {
            refresh.dataset.wired = "1";
            var refreshHandler = function () { vibeLoadTree(); };
            if (RT) RT.listen(root, refresh, "click", refreshHandler);
            else refresh.addEventListener("click", refreshHandler);
        }
        var refreshEvent = function () {
            if (!alive() || !projectId) return;
            vibeLoadTree();
        };
        if (RT) RT.listen(root, document, "gb:vibe-app-refresh", refreshEvent);
        else document.addEventListener("gb:vibe-app-refresh", refreshEvent);
        if (RT) {
            RT.onCleanup(root, function () {
                if (root && root !== document) {
                    delete root.__vibeExplorerWired;
                    delete root.__vibeSetActiveFile;
                    delete root.__gbEditorVibeSave;
                    delete root.__gbEditorPendingPath;
                    delete root.__vibeProjectId;
                    delete root.__vibeEditorScoped;
                }
            });
        }
    }

    function startProject(pid) {
        if (!alive()) return;
        projectId = String(pid);
        if (root && root !== document) {
            root.__vibeProjectId = projectId;
            root.__vibeEditorScoped = true;
        }
        if (window.GBEditorChanges && typeof window.GBEditorChanges.setProjectIdForRoot === "function") {
            window.GBEditorChanges.setProjectIdForRoot(root, projectId);
        }
        var sidebar = q("#editor-sidebar");
        if (sidebar) sidebar.style.display = "flex";
        wireExplorerEvents();
        var tree = q("#editor-tree");
        if (tree) {
            tree.innerHTML = '<div class="editor-tree-empty">' +
                esc(t("editor-loading-workspace", "Loading workspace\u2026")) + "</div>";
        }
        var rootLabel = q("#editor-tree-root");
        var seq = ++bootRequestSeq;
        window.authFetch("/api/vibe/projects/" + encodeURIComponent(projectId))
            .then(function (r) {
                if (!r.ok) throw new Error("HTTP " + r.status);
                return r.json();
            })
            .then(function (data) {
                if (!alive() || seq !== bootRequestSeq) return;
                if (!data || data.success === false) throw new Error("project unavailable");
                var name = data.project && (data.project.name || data.project.project_id);
                if (rootLabel && name) rootLabel.textContent = String(name);
                vibeLoadTree();
            })
            .catch(function () {
                if (!alive() || seq !== bootRequestSeq) return;
                showProjectError(function () { startProject(projectId); });
            });
    }

    (function vibeExplorerBoot(tries) {
        if (!alive()) return;
        var pid = vibeProjectContext();
        if (!pid) {
            if (root && root !== document && root.__vibeEditorScoped === undefined) {
                root.__vibeProjectId = "";
                root.__vibeEditorScoped = true;
            }
            if (tries < 10) {
                var timer = window.setTimeout(function () {
                    if (RT) RT.untrackTimeout(root, timer);
                    vibeExplorerBoot(tries + 1);
                }, 250);
                if (RT) RT.trackTimeout(root, timer);
            }
            return;
        }
        startProject(pid);
    })(0);

    function projectEditorUsesSurface() {
        return !!(window.GBEditorSurface &&
            typeof window.GBEditorSurface.handlesProjectEditor === "function" &&
            window.GBEditorSurface.handlesProjectEditor(root));
    }

    function showLegacyMonacoFallback() {
        if (monacoFallbackTimer) {
            window.clearTimeout(monacoFallbackTimer);
            if (RT) RT.untrackTimeout(root, monacoFallbackTimer);
            monacoFallbackTimer = null;
        }
        if (projectEditorUsesSurface()) {
            if (window.GBEditorSurface && window.GBEditorSurface.showFallback) {
                window.GBEditorSurface.showFallback(root);
            }
            return;
        }
        var ta = q("#text-editor");
        var mc = q("#monaco-editor");
        if (ta && mc) { ta.style.display = "block"; mc.style.display = "none"; }
    }

    function bootMonaco() {
        if (!alive()) return;
        if (typeof window.initMonaco === "function") {
            window.initMonaco(root);
            return;
        }
        showLegacyMonacoFallback();
    }

    monacoFallbackTimer = window.setTimeout(function () {
        var finishedTimer = monacoFallbackTimer;
        monacoFallbackTimer = null;
        if (RT) RT.untrackTimeout(root, finishedTimer);
        if (!alive()) return;
        if (projectEditorUsesSurface()) {
            if (window.GBEditorSurface && window.GBEditorSurface.showFallback) {
                window.GBEditorSurface.showFallback(root);
            }
            return;
        }
        var ta = q("#text-editor");
        var mc = q("#monaco-editor");
        if (ta && mc && !(root && root.__monacoEditorInstance)) {
            ta.style.display = "block";
            mc.style.display = "none";
        }
    }, 3000);
    if (RT) RT.trackTimeout(root, monacoFallbackTimer);

    function requestMonaco(callback) {
        var loader = window.__gbEditorMonacoLoader;
        if (!loader) {
            loader = window.__gbEditorMonacoLoader = {
                state: window.monaco ? "ready" : "idle",
                waiters: []
            };
        }
        function dispatch(ok) {
            var list = loader.waiters.splice(0);
            list.forEach(function (item) {
                if (item.cancelled) return;
                if (RT && !RT.isAlive(item.root)) return;
                try { item.cb(ok); } catch (err) {
                    if (window.gbLogError) window.gbLogError(err, "editor monaco ready");
                }
            });
        }
        function begin() {
            if (loader.state === "loading" || loader.state === "ready") return;
            loader.state = "loading";
            var script = document.getElementById("monaco-script");
            function onLoad() {
                try {
                    require.config({ paths: { vs: "/suite/js/vendor/vs" } });
                    require(["vs/editor/editor.main"], function () {
                        loader.state = "ready";
                        dispatch(true);
                    });
                } catch (err) {
                    loader.state = "failed";
                    dispatch(false);
                }
            }
            function onError() {
                loader.state = "failed";
                dispatch(false);
            }
            if (!script) {
                script = document.createElement("script");
                script.id = "monaco-script";
                script.src = "/suite/js/vendor/vs/loader.js";
                script.onload = onLoad;
                script.onerror = onError;
                document.head.appendChild(script);
            } else if (window.require) {
                onLoad();
            } else {
                script.addEventListener("load", onLoad);
                script.addEventListener("error", onError);
            }
        }
        if (window.monaco) { callback(true); return; }
        if (loader.state === "failed") { callback(false); return; }
        var item = { root: root, cb: callback, cancelled: false };
        loader.waiters.push(item);
        if (RT) RT.onCleanup(root, function () { item.cancelled = true; });
        begin();
    }

    function onMonacoResult(ok) {
        if (!alive()) return;
        if (ok) {
            if (monacoFallbackTimer) {
                window.clearTimeout(monacoFallbackTimer);
                if (RT) RT.untrackTimeout(root, monacoFallbackTimer);
                monacoFallbackTimer = null;
            }
            var bootTimer = window.setTimeout(function () {
                if (RT) RT.untrackTimeout(root, bootTimer);
                if (alive()) bootMonaco();
            }, 0);
            if (RT) RT.trackTimeout(root, bootTimer);
            return;
        }
        if (monacoFallbackTimer) {
            window.clearTimeout(monacoFallbackTimer);
            if (RT) RT.untrackTimeout(root, monacoFallbackTimer);
            monacoFallbackTimer = null;
        }
        if (projectEditorUsesSurface()) {
            if (window.GBEditorSurface && window.GBEditorSurface.markUnavailable) {
                window.GBEditorSurface.markUnavailable(root);
            }
            return;
        }
        var ta = q("#text-editor");
        var mc = q("#monaco-editor");
        if (ta && mc) { ta.style.display = "block"; mc.style.display = "none"; }
    }

    if (window.monaco) {
        var deferTimer = window.setTimeout(function () {
            if (RT) RT.untrackTimeout(root, deferTimer);
            onMonacoResult(true);
        }, 0);
        if (RT) RT.trackTimeout(root, deferTimer);
    } else {
        requestMonaco(onMonacoResult);
    }

    if (RT) {
        RT.onCleanup(root, function () {
            disposed = true;
            treeRequestSeq += 1;
            bootRequestSeq += 1;
            if (monacoFallbackTimer) {
                window.clearTimeout(monacoFallbackTimer);
                monacoFallbackTimer = null;
            }
        });
    }
})(window, document);
