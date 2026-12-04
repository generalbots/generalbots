"use strict";
(function () {
    var A = window.GBAssistant;
    var KEY = "gb-external-ok";

    function accepted() {
        return typeof gbStoreGet === "function" ? gbStoreGet(KEY, []) : [];
    }

    function isLocal(model) {
        return !/^(sub|acct):/.test(model || "") &&
            A.engineMode !== "free" &&
            ((A.destination || {}).scope === "machine" || (A.destination || {}).scope === "network");
    }

    var realSend = A.sendMessage;
    var guardCleared = false;

    A.preSendGuard = function (onApproved) {
        var model = A.selectedModel || A.defaultModel || "";
        if (isLocal(model) || !A.externalTarget || !A.confirmExternal) {
            guardCleared = true;
            onApproved();
            return;
        }
        var list = accepted();
        A.externalTarget(model).then(function (target) {
            if (!target || !target.host || list.indexOf(target.host) >= 0) {
                guardCleared = true;
                onApproved();
                return;
            }
            var anchor = A.visibleComposer();
            A.confirmExternal(target, anchor, function () {
                guardCleared = true;
                onApproved();
            }, "send");
        });
    };

    A.sendMessage = function (text, files, messageType) {
        if (guardCleared) {
            guardCleared = false;
            return realSend.call(A, text, files, messageType);
        }
        var model = A.selectedModel || A.defaultModel || "";
        if (isLocal(model) || !A.externalTarget || !A.confirmExternal) {
            return realSend.call(A, text, files, messageType);
        }
        var list = accepted();
        var sent = false;
        A.externalTarget(model).then(function (target) {
            if (!target || !target.host || list.indexOf(target.host) >= 0) {
                sent = realSend.call(A, text, files, messageType);
                if (!sent) { A.hideThinking(); }
                return;
            }
            A.hideThinking();
            var anchor = A.visibleComposer();
            A.confirmExternal(target, anchor, function () {
                A.showThinking();
                sent = realSend.call(A, text, files, messageType);
                if (!sent) { A.hideThinking(); }
            }, "send");
        });
        return true;
    };
})();
