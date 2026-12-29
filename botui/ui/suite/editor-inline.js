"use strict";
/* Local editor lifecycle for a mounted Editor root. Project buffers use the
 * shared per-window surface; standalone Drive files own one editor instance
 * that is disposed with the window. */
(function (window, document) {
    var RT = window.GBEditorRuntime || null;
    var moduleRoot = RT ? RT.scriptRoot() : ((document.currentScript && document.currentScript.closest)
        ? document.currentScript.closest('[id^="window-body-"]') : null);

    function resolveRoot(el) {
        if (RT) return RT.resolveRoot(el || moduleRoot);
        if (el && el.nodeType) return el;
        if (moduleRoot) return moduleRoot;
        return document;
    }

    function q(root, selector) {
        if (root && typeof root.querySelector === "function") return root.querySelector(selector);
        return document.querySelector(selector);
    }

    function disposeEditorRoot(root) {
        if (!root) return;
        if (root.__gbEditorContentDisposable) {
            try { root.__gbEditorContentDisposable.dispose(); } catch (e) { /* already disposed */ }
            root.__gbEditorContentDisposable = null;
        }
        var instance = root.__gbEditorInstance;
        if (instance) {
            try { instance.dispose(); } catch (e) {
                if (window.gbLogError) window.gbLogError(e, "dispose inline editor");
            }
            root.__gbEditorInstance = null;
            if (window.gbEditorInstance === instance) window.gbEditorInstance = null;
        }
    }

    function initEditor(rootArg) {
        var root = resolveRoot(rootArg);
        if (window.GBEditorSurface &&
            typeof window.GBEditorSurface.handlesProjectEditor === "function" &&
            window.GBEditorSurface.handlesProjectEditor(root)) {
            window.GBEditorSurface.enhance(window.GBEditorEngine, root);
            return;
        }
        if (!window.GBEditorSurface && (window.vibeProjectId || window.__EDITOR_VIBE_PROJECT__)) {
            return;
        }
        var fileName = "";
        var fnEl = q(root, "#editor-filename");
        if (fnEl) fileName = fnEl.textContent || fnEl.innerText || "";
        if (fileName.toLowerCase().endsWith(".csv") || (root && root.__csvActive) || window.__CSV_ACTIVE) return;
        var container = q(root, "#gb-code-editor");
        if (!container) return;
        if (root && root.__gbEditorInstance) return;
        var textarea = q(root, "#text-editor");
        // A window can mount before the shared loader finishes, or after
        // a failed download. Keep the editable source visible in both cases.
        if (!window.GBEditorEngine) {
            container.style.display = "none";
            if (textarea) {
                textarea.style.display = "block";
                textarea.removeAttribute("tabindex");
            }
            if (root && !root.__gbWaitingForEngine && typeof window.gbLoadEditorEngine === "function") {
                root.__gbWaitingForEngine = true;
                window.gbLoadEditorEngine(function (ok) {
                    delete root.__gbWaitingForEngine;
                    if (ok && window.GBEditorEngine && root.isConnected !== false) initEditor(root);
                });
            }
            return;
        }
        if (textarea) {
            textarea.style.display = "none";
            textarea.setAttribute("tabindex", "-1");
        }
        container.style.display = "block";
        var filenameElement = q(root, "#editor-filename");
        var filepath = filenameElement ? (filenameElement.innerText || filenameElement.textContent || "").trim() : "";
        var language = window.GBEditorEngine && typeof window.GBEditorEngine.languageForPath === "function"
            ? window.GBEditorEngine.languageForPath(filepath) : "plaintext";
        var typeEl = q(root, "#file-type");
        if (typeEl) typeEl.textContent = "\ud83d\udcc4 " + language.toUpperCase();
        window.__GB_EDITOR_CREATE_STARTED = true;
        var instance = window.GBEditorEngine.editor.create(container, {
            value: textarea ? textarea.value : "",
            language: language,
            theme: "default",
            automaticLayout: true,
            ariaLabel: filepath || language
        });
        if (root) root.__gbEditorInstance = instance;
        window.gbEditorInstance = instance;
        if (RT && root) {
            if (!root.__gbInlineEditorCleanupBound) {
                root.__gbInlineEditorCleanupBound = true;
                RT.onCleanup(root, function () {
                    disposeEditorRoot(root);
                    delete root.__gbInlineEditorCleanupBound;
                });
            }
        }
        var contentDisposable = instance.onDidChangeContent(function () {
            if (textarea) textarea.value = instance.getValue();
            var dirty = q(root, "#dirty-indicator");
            if (dirty) dirty.style.display = "inline-block";
            var pos = instance.getPosition();
            var statusPos = q(root, "#cursor-position");
            if (statusPos && pos) {
                statusPos.textContent = window.gbT
                    ? window.gbT("editor-cursor-position", "Ln {line}, Col {col}",
                        { line: pos.lineNumber, col: pos.column })
                    : "Ln " + pos.lineNumber + ", Col " + pos.column;
            }
        });
        if (root) root.__gbEditorContentDisposable = contentDisposable;
        instance.addCommand("CtrlCmd+S", function () {
            var save = q(root, '[hx-post="/api/editor/save"]');
            if (save && window.htmx) window.htmx.trigger(save, "click");
            else if (typeof window.saveEditorFile === "function") window.saveEditorFile(textarea || root);
        });
        window.__GB_EDITOR_INIT_COMPLETE = true;
    }

    window.initEditor = initEditor;
    window.GBEditorDisposeEditor = disposeEditorRoot;
})(window, document);
