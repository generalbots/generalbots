"use strict";
/* #4505 — inline Monaco lives on its own Editor root and is disposed with the
 * window. The shared loader/Monaco dependency stays loaded across reopens. */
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

    function disposeMonacoRoot(root) {
        if (!root) return;
        if (root.__monacoContentDisposable) {
            try { root.__monacoContentDisposable.dispose(); } catch (e) { /* already disposed */ }
            root.__monacoContentDisposable = null;
        }
        var instance = root.__monacoEditorInstance;
        if (instance) {
            try { instance.dispose(); } catch (e) {
                if (window.gbLogError) window.gbLogError(e, "dispose inline monaco");
            }
            root.__monacoEditorInstance = null;
            if (window.monacoEditorInstance === instance) window.monacoEditorInstance = null;
        }
    }

    function initMonaco(rootArg) {
        var root = resolveRoot(rootArg);
        if (window.GBEditorSurface &&
            typeof window.GBEditorSurface.handlesProjectEditor === "function" &&
            window.GBEditorSurface.handlesProjectEditor(root)) {
            window.GBEditorSurface.enhance(window.monaco, root);
            return;
        }
        if (!window.GBEditorSurface && (window.vibeProjectId || window.__EDITOR_VIBE_PROJECT__)) {
            return;
        }
        var fileName = "";
        var fnEl = q(root, "#editor-filename");
        if (fnEl) fileName = fnEl.textContent || fnEl.innerText || "";
        if (fileName.toLowerCase().endsWith(".csv") || (root && root.__csvActive) || window.__CSV_ACTIVE) return;
        var container = q(root, "#monaco-editor");
        if (!container) return;
        if (root && root.__monacoEditorInstance) return;
        var textarea = q(root, "#text-editor");
        if (textarea) {
            textarea.style.display = "none";
            textarea.setAttribute("tabindex", "-1");
        }
        container.style.display = "block";
        var filenameElement = q(root, "#editor-filename");
        var filepath = filenameElement ? (filenameElement.innerText || filenameElement.textContent || "").trim() : "";
        var language = "plaintext";
        if (filepath.endsWith(".js")) language = "javascript";
        else if (filepath.endsWith(".html")) language = "html";
        else if (filepath.endsWith(".css")) language = "css";
        else if (filepath.endsWith(".rs")) language = "rust";
        else if (filepath.endsWith(".json")) language = "json";
        else if (filepath.endsWith(".md")) language = "markdown";
        var typeEl = q(root, "#file-type");
        if (typeEl) typeEl.textContent = "\ud83d\udcc4 " + language.toUpperCase();
        window.__MONACO_CREATE_STARTED = true;
        var instance = monaco.editor.create(container, {
            value: textarea ? textarea.value : "",
            language: language,
            theme: "vs-dark",
            automaticLayout: true,
            minimap: { enabled: false },
            fontSize: 13,
            fontFamily: "'JetBrains Mono','Fira Code','Cascadia Code','DejaVu Sans Mono','Ubuntu Mono',monospace",
            scrollBeyondLastLine: false
        });
        if (root) root.__monacoEditorInstance = instance;
        window.monacoEditorInstance = instance;
        if (RT && root) {
            if (!root.__gbInlineMonacoCleanupBound) {
                root.__gbInlineMonacoCleanupBound = true;
                RT.onCleanup(root, function () {
                    disposeMonacoRoot(root);
                    delete root.__gbInlineMonacoCleanupBound;
                });
            }
        }
        var contentDisposable = instance.onDidChangeModelContent(function () {
            if (textarea) textarea.value = instance.getValue();
            var dirty = q(root, "#dirty-indicator");
            if (dirty) dirty.style.display = "inline-block";
            var pos = instance.getPosition();
            var statusPos = q(root, "#cursor-position");
            if (statusPos && pos) statusPos.textContent = "Ln " + pos.lineNumber + ", Col " + pos.column;
        });
        if (root) root.__monacoContentDisposable = contentDisposable;
        instance.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, function () {
            var save = q(root, '[hx-post="/api/editor/save"]');
            if (save && window.htmx) window.htmx.trigger(save, "click");
            else if (typeof window.saveEditorFile === "function") window.saveEditorFile(textarea || root);
        });
        window.__MONACO_INIT_COMPLETE = true;
    }

    window.initMonaco = initMonaco;
    window.GBEditorDisposeMonaco = disposeMonacoRoot;
})(window, document);
