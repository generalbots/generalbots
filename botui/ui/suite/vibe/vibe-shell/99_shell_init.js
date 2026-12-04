"use strict";
(function () {
    "use strict";

    var S = window.VibeShell;

    function wm() {
        return typeof window.WindowManager !== "undefined" ? window.WindowManager : null;
    }

    function wrapClose() {
        var mgr = wm();
        if (!mgr || mgr.__vibeShellCloseWrapped) return;
        var original = mgr.close.bind(mgr);
        mgr.close = function (id) {
            original(id);
            document.dispatchEvent(new CustomEvent("gb-shell-window-closed", {
                detail: { id: id },
            }));
        };
        mgr.__vibeShellCloseWrapped = true;
    }

    function purgeStaleStash() {
        var stashHost = document.getElementById("vibeShellStash");
        if (stashHost) stashHost.innerHTML = "";
    }

    function boot() {
        purgeStaleStash();
        S.setMode("toolbar");
        wrapClose();
        S.toolbar.build();
    }

    document.addEventListener("gb-shell-window-closed", function (e) {
        if (e.detail && e.detail.id && S.palettes &&
            typeof S.palettes.handleWindowClosed === "function") {
            S.palettes.handleWindowClosed(e.detail.id);
        }
    });

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", boot);
    } else {
        boot();
    }
})();
