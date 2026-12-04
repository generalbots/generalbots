(function () {
    "use strict";

    var CHANNEL = "vibe-specialists";
    var channel = null;

    try {
        channel = new BroadcastChannel(CHANNEL);
    } catch (e) {
        return;  
    }

    function currentProjectId() {
        return (typeof window.currentProjectId !== "undefined" && window.currentProjectId)
            ? String(window.currentProjectId)
            : null;
    }

    document.addEventListener("gb:vibe-project", function (e) {
        var id = e.detail && (e.detail.id || e.detail.project);
        if (!id) return;
        channel.postMessage({ type: "project", id: String(id) });
    });

    channel.onmessage = function (ev) {
        var msg = ev.data || {};
        if (msg.type !== "project" || !msg.id) return;
        if (msg.id === currentProjectId()) return;
        if (typeof currentProjectId !== "undefined") window.currentProjectId = msg.id;
        document.dispatchEvent(new CustomEvent("gb:vibe-project", { detail: { id: msg.id, project: msg.id } }));
    };
})();
