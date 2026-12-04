"use strict";

(function () {
    var A = window.GBAssistant;
    var I = window.GBIcon || function () { return ""; };
    function pt() { return A.locale && A.locale.startsWith("pt"); }
    function t(ptT, enT) { return pt() ? ptT : enT; }

    function msgIndex(el) {
        if (el.dataset && el.dataset.messageIndex != null) {
            return parseInt(el.dataset.messageIndex, 10);
        }
        var all = document.querySelectorAll("#gbMessages > .gb-msg-user, #gbMessages > .gb-msg-assistant");
        for (var i = 0; i < all.length; i++) {
            if (all[i] === el) { return i; }
        }
        return -1;
    }

    A.regenerateFrom = function (answerEl) {
        if (A.isStreaming || !answerEl) { return; }
        var userEl = answerEl.previousElementSibling;
        while (userEl && !userEl.classList.contains("gb-msg-user")) {
            userEl = userEl.previousElementSibling;
        }
        if (!userEl) { return; }
        var userText = (userEl.dataset.originalContent || userEl.textContent || "").trim();
        if (!userText) { return; }
        A.guardResend(function () {
            var idx = msgIndex(userEl);
            while (userEl.nextElementSibling) { userEl.nextElementSibling.remove(); }
            A.lastCompletedContent = "";
            A.lastCompletedTime = 0;
            A.showThinking();
            if (idx >= 0 && typeof A.truncateHistory === "function") {
                A.truncateHistory(A.currentSessionId || A.sessionId || "", idx).then(resendOrFail.bind(null, userText));
            } else {
                resendOrFail(userText);
            }
        });
    };

    function resendOrFail(text) {
        if (!A.sendMessage(text)) {
            A.hideThinking();
            if (typeof A.renderErrorCode === "function") { A.renderErrorCode("model_unreachable"); }
        }
    }

    A.guardResend = function (go) {
        if (typeof A.preSendGuard === "function") { A.preSendGuard(go); } else { go(); }
    };

    A.retryLast = function (errorEl) {
        var all = document.querySelectorAll("#gbMessages .gb-msg-user");
        var last = all.length ? all[all.length - 1] : null;
        var text = last ? (last.dataset.originalContent || "").trim() : "";
        if (!text) { return; }
        A.guardResend(function () {
            errorEl.remove();
            A.lastCompletedContent = "";
            A.lastCompletedTime = 0;
            A.showThinking();
            resendOrFail(text);
        });
    };

    A.addAssistantToolbar = function (el, content, retryable) {
        var tb = document.createElement("div");
        tb.className = "gb-msg-toolbar";

        if (content) {
            var cp = document.createElement("button");
            cp.type = "button";
            cp.className = "gb-msg-toolbar-btn";
            cp.title = t("Copiar", "Copy");
            cp.setAttribute("aria-label", t("Copiar", "Copy"));
            cp.innerHTML = I("copy", 14) + '<span class="gb-toolbar-label">' +
                A.escapeHtml(t("Copiar", "Copy")) + '</span>';
            (function (txt, btn) {
                btn.addEventListener("click", function () {
                    navigator.clipboard.writeText(txt).then(function () {
                        var lbl = btn.querySelector(".gb-toolbar-label");
                        if (lbl) {
                            lbl.textContent = t("Copiado", "Copied");
                            setTimeout(function () { lbl.textContent = t("Copiar", "Copy"); }, 1500);
                        }
                    }).catch(function () {   });
                });
            })(content, cp);
            tb.appendChild(cp);
        }

        var regen = document.createElement("button");
        regen.type = "button";
        regen.className = "gb-msg-toolbar-btn gb-regen-btn";
        regen.title = t("Regenerar", "Regenerate");
        regen.setAttribute("aria-label", t("Regenerar", "Regenerate"));
        regen.innerHTML = I("arrows-clockwise", 14) + '<span class="gb-toolbar-label">' +
            A.escapeHtml(t("Regenerar", "Regenerate")) + '</span>';
        regen.addEventListener("click", function () { A.regenerateFrom(el); });
        function regenTitle() {
            var older = el.matches(":has(~ .gb-msg-user)");
            var label = older ? A.t("assistant-regenerate-older", "Regenerate from here: the messages after it leave the conversation")
                : t("Regenerar", "Regenerate");
            regen.title = label;
            regen.setAttribute("aria-label", label);
        }
        regen.addEventListener("pointerenter", regenTitle);
        regen.addEventListener("focus", regenTitle);
        tb.appendChild(regen);

        el.appendChild(tb);

        if (typeof A.addFeedbackButtons === "function") {
            A.addFeedbackButtons(el, tb);
        }
    };

    A.addUserToolbar = function (el, content) {
        var tb = document.createElement("div");
        tb.className = "gb-msg-toolbar gb-msg-toolbar-user";

        if (content) {
            var cp = document.createElement("button");
            cp.className = "gb-msg-toolbar-btn";
            cp.title = t("Copiar", "Copy");
            cp.setAttribute("aria-label", t("Copiar", "Copy"));
            cp.innerHTML = I("copy", 14);
            (function (txt, btn) {
                btn.addEventListener("click", function () {
                    navigator.clipboard.writeText(txt).then(function () {
                        btn.title = t("Copiado", "Copied");
                        setTimeout(function () { btn.title = t("Copiar", "Copy"); }, 1500);
                    }).catch(function () {   });
                });
            })(content, cp);
            tb.appendChild(cp);
        }

        var ed = document.createElement("button");
        ed.className = "gb-msg-toolbar-btn";
        ed.title = t("Editar", "Edit");
        ed.setAttribute("aria-label", t("Editar", "Edit"));
        ed.innerHTML = I("pencil", 14);
        (function (msgEl) {
            ed.addEventListener("click", function () {
                if (A.isStreaming) { return; }
                startEdit(msgEl);
            });
        })(el);
        tb.appendChild(ed);

        el.appendChild(tb);
    };

    function startEdit(msgEl) {
        if (msgEl.querySelector(".gb-edit-area")) { return; }
        var bubble = msgEl.querySelector(".gb-msg-user-bubble");
        if (!bubble) { return; }
        var original = msgEl.dataset.originalContent || bubble.textContent || "";

        bubble.innerHTML = "";
        bubble.classList.add("gb-editing");

        var area = document.createElement("textarea");
        area.className = "gb-edit-area";
        area.value = original;
        area.rows = Math.min(Math.max(original.split("\n").length, 2), 8);
        bubble.appendChild(area);

        var bar = document.createElement("div");
        bar.className = "gb-edit-bar";

        var saveBtn = document.createElement("button");
        saveBtn.className = "gb-edit-save";
        saveBtn.textContent = A.t("assistant.save-send", "Save & send");
        bar.appendChild(saveBtn);

        var cancelBtn = document.createElement("button");
        cancelBtn.className = "gb-edit-cancel";
        cancelBtn.textContent = A.t("assistant.cancel", "Cancel");
        bar.appendChild(cancelBtn);

        bubble.appendChild(bar);
        area.focus();
        area.setSelectionRange(area.value.length, area.value.length);

        function cancel() {
            bubble.classList.remove("gb-editing");
            bubble.innerHTML = "";
            bubble.textContent = original;
        }
        function save() {
            var edited = area.value.trim();
            if (!edited) { cancel(); return; }
            A.guardResend(function () { resendEdited(edited); });
        }
        function resendEdited(edited) {
            var idx = msgIndex(msgEl);
            bubble.classList.remove("gb-editing");
            bubble.innerHTML = "";
            bubble.textContent = edited;
            msgEl.dataset.originalContent = edited;
            while (msgEl.nextElementSibling) {
                msgEl.nextElementSibling.remove();
            }
            A.lastCompletedContent = "";
            A.lastCompletedTime = 0;
            A.showThinking();
            if (idx >= 0 && typeof A.truncateHistory === "function") {
                A.truncateHistory(A.currentSessionId || A.sessionId || "", idx).then(resendOrFail.bind(null, edited));
            } else {
                resendOrFail(edited);
            }
        }

        saveBtn.addEventListener("click", save);
        cancelBtn.addEventListener("click", cancel);
        area.addEventListener("keydown", function (e) {
            if (e.key === "Escape") { e.preventDefault(); cancel(); }
            if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); save(); }
        });
    }

    A.editLastMessage = function () {
        var msgs = document.getElementById("gbMessages");
        if (!msgs) { return; }
        var userEls = msgs.querySelectorAll(".gb-msg-user");
        if (userEls.length === 0) { return; }
        var last = userEls[userEls.length - 1];
        if (!A.isStreaming) { startEdit(last); }
    };
})();
