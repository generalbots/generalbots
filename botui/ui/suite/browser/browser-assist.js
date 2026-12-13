(function () {
    "use strict";

    var root = (document.currentScript && document.currentScript.closest &&
        document.currentScript.closest('[id^="window-body-"]')) || document;
    var api = root.__gbBrowserApi || window.GBBrowser;
    if (!api || root.__gbBrowserAssistBound) return;
    root.__gbBrowserAssistBound = true;

    function q(id) {
        return root === document ? document.getElementById(id) : root.querySelector("#" + id);
    }

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    var button = q("btn-assist");
    if (!window.GBAppAssist) {
        if (button) button.hidden = true;
        return;
    }

    var handle = window.GBAppAssist.mount(root, {
        app: "browser-ui",
        appName: t("app-browser-name", "Browser"),
        context: api.assistContext(),
        question: t("browser-assist-question",
            "Explain this Browser control or error, and what I can do next."),
        optIn: false,
        recheck: function () { return api.recheckAssist(); }
    });

    api.setAssistHandle(handle);
    api.openAssist = function () { handle.open(); };

    if (button) button.addEventListener("click", function () { handle.open(); });

    if (typeof api.onDispose === "function") {
        api.onDispose(function () {
            if (button) button.removeEventListener("click", handle.open);
            handle.close();
            api.setAssistHandle(null);
        });
    }
})();
