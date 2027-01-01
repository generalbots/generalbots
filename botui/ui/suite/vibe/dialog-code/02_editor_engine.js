(function (D) {
    "use strict";
    var M = D.__code;
    var D = window.VibeDialogs;

    function langFor(name) {
        if (window.GBEditorEngine && typeof window.GBEditorEngine.languageForPath === "function") {
            return window.GBEditorEngine.languageForPath(name);
        }
        return "plaintext";
    }

    function loadEditorEngine(cb) {
        if (window.GBEditorEngine) { cb(true); return; }
        var script = document.getElementById("gb-editor-engine-script");
        function attach() {
            if (typeof window.gbLoadEditorEngine === "function") {
                window.gbLoadEditorEngine(function (ok) { cb(!!(ok && window.GBEditorEngine)); });
            } else {
                cb(!!window.GBEditorEngine);
            }
        }
        if (!script) {
            script = document.createElement("script");
            script.id = "gb-editor-engine-script";
            script.src = "/suite/editor/vendor/editor-engine-loader.js";
            script.onload = attach;
            script.onerror = function () {
                if (typeof script.remove === "function") script.remove();
                cb(false);
            };
            document.head.appendChild(script);
            return;
        }
        if (typeof window.gbLoadEditorEngine === "function") attach();
        else if (window.GBEditorEngine) cb(true);
        else {
            script.addEventListener("load", attach);
            script.addEventListener("error", function () { cb(false); });
        }
    }

    function useTextareaFallback() {
        if (!M.editorHost || !M.textarea) return;
        M.editorHost.style.display = "none";
        M.textarea.style.display = "block";
    }

    function setValue(content) {
        if (M.editorInstance) {
            M.editorInstance.setValue(content == null ? "" : String(content));
        } else {
            M.textarea.value = content == null ? "" : String(content);
        }
        M.state.savedContent = M.getValue();
        M.setDirty(false);
    }

    function setStatus(msg, isError) {
        var status = document.getElementById("vibeCodeStatusMsg");
        if (!status) return;
        status.textContent = msg;
        status.className = isError ? "vibe-code-status-error" : "";
    }

    function isDirty() {
        return M.state.current != null && M.getValue() !== M.state.savedContent;
    }

    function setDirty(dirty) {
        var chip = document.getElementById("vibeCodeFileName");
        if (chip) {
            var base = M.displayName(M.state.current || "");
            chip.textContent = dirty ? base + " \u25CF" : base;
        }
        M.state.dirty = !!dirty;
    }

    function getValue() {
        if (M.editorInstance) return M.editorInstance.getValue();
        return M.textarea.value;
    }

    function showEditorFor(name) {
        M.editorLang = M.langFor(name);
        var langEl = document.getElementById("vibeCodeFileLang");
        if (langEl) {
            langEl.textContent = M.editorLang.toUpperCase();
            langEl.className = "vibe-status warn";
        }
        if (!window.GBEditorEngine || !M.editorHost) { M.useTextareaFallback(); return; }
        M.editorHost.style.display = "block";
        M.textarea.style.display = "none";
        if (M.editorInstance) {
            M.editorInstance.dispose();
            M.editorInstance = null;
        }
        M.editorInstance = window.GBEditorEngine.editor.create(M.editorHost, {
            value: "",
            language: M.editorLang,
            theme: "default",
            automaticLayout: true,
            ariaLabel: name || M.editorLang
        });
        if (M.textarea.value) M.editorInstance.setValue(M.textarea.value);
        var markDirty = function () { M.setDirty(true); };
        M.editorInstance.onDidChangeContent(markDirty);
    }

    M.langFor = langFor;
    M.loadEditorEngine = loadEditorEngine;
    M.useTextareaFallback = useTextareaFallback;
    M.setValue = setValue;
    M.setStatus = setStatus;
    M.isDirty = isDirty;
    M.setDirty = setDirty;
    M.getValue = getValue;
    M.showEditorFor = showEditorFor;
})(window.VibeDialogs);
