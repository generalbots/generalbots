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
                || document.getElementById("vibeMonacoHost")
                || document.getElementById("vibeCodeFileList");
            var active = document.activeElement;
            var insideDialog = dlg && active && dlg.contains(active);
            if (insideDialog || (M.monacoInstance && M.monacoInstance.hasTextFocus && M.monacoInstance.hasTextFocus()) || (M.textarea && M.textarea === active)) {
                e.preventDefault();
                M.saveFile();
            }
        }
    });

    D.register("code", {
        build: function (body) {
            body.appendChild(M.sidebar());
            body.appendChild(M.main());
            M.loadMonaco(function () {
                M.showMonacoFor(M.state.current || "untitled.txt");
            });
            M.loadFiles();
        },
        teardown: function () {
            if (M.isDirty()) {
                M.confirmDiscard(function () { });
            }
        M.state = { files: [], current: null, loadedPath: null, loading: false, savedContent: null, dirty: false, expandedFolders: {} };
            if (M.monacoInstance) {
                try { M.monacoInstance.dispose(); } catch (ignore) { window.gbLogError ? gbLogError(ignore, "teardown") : console.error("teardown", ignore); }
                M.monacoInstance = null;
            }
            if (M.textarea) M.textarea.value = "";
        },
    });
})(window.VibeDialogs);
