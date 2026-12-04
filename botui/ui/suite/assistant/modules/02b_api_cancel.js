"use strict";
(function () {
    var A = window.GBAssistant;
    A.cancelGeneration = function () {
        if (!A.ws || A.ws.readyState !== 1) { return; }
        A.ws.send(JSON.stringify({
            type: "run_cancel",
            session_id: A.currentSessionId || A.sessionId || "",
        }));
        A._cancelledAt = Date.now();
        A.isStreaming = false;
        A.hideThinking();
        if (typeof A.onStreamEnd === "function") { A.onStreamEnd(); }
    };
})();
