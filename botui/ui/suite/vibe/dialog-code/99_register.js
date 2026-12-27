(function (D) {
    "use strict";
    var M = D.__code;
    var D = window.VibeDialogs;
    document.addEventListener("gb:vibe-project", function () {
        M.state = { files: [], current: null, loadedPath: null, loading: false, savedContent: null, dirty: false, expandedFolders: {} };
        M.loadFiles();
    });

    document.addEventListener("keydown", function (e) {
        if ((e.ctrlKey || e.metaKey) && e.key === "s") {
            var dlg = document.querySelector("[id^=window-body-] .vibe-code-editor")
                || document.getElementById("vibeEditorHost")
                || document.getElementById("vibeCodeFileList");
            var active = document.activeElement;
            var insideDialog = dlg && active && dlg.contains(active);
            if (insideDialog || (M.editorInstance && M.editorInstance.hasTextFocus && M.editorInstance.hasTextFocus()) || (M.textarea && M.textarea === active)) {
                e.preventDefault();
                M.saveFile();
            }
        }
    });

    D.register("code", {
        build: function (body) {
            body.appendChild(M.sidebar());
            body.appendChild(M.main());
            M.loadEditorEngine(function (ok) {
                if (ok && window.GBEditorEngine) M.showEditorFor(M.state.current || "untitled.txt");
                else M.useTextareaFallback();
            });
            M.loadFiles();
        },
        teardown: function () {
            if (M.isDirty()) {
                M.confirmDiscard(function () { });
            }
        M.state = { files: [], current: null, loadedPath: null, loading: false, savedContent: null, dirty: false, expandedFolders: {} };
            if (M.editorInstance) {
                try { M.editorInstance.dispose(); } catch (ignore) { window.gbLogError ? gbLogError(ignore, "teardown") : console.error("teardown", ignore); }
                M.editorInstance = null;
            }
            if (M.textarea) M.textarea.value = "";
        },
    });
})(window.VibeDialogs);
