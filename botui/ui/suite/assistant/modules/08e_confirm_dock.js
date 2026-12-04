"use strict";
(function () {
    var A = window.GBAssistant;

    function tr(ptT, enT) { return (A.locale || "").startsWith("pt") ? ptT : enT; }

    function focusComposer() {
        var composer = A.visibleComposer && A.visibleComposer();
        var input = composer && composer.querySelector("textarea");
        if (input) { input.focus(); }
    }

    function dockConfirms() {
        var composer = A.visibleComposer && A.visibleComposer();
        if (!composer || !composer.parentNode) { return; }
        document.querySelectorAll(".gb-confirm").forEach(function (card) {
            if (card.offsetParent !== null && card.nextElementSibling === composer) { return; }
            var hadFocus = card.contains(document.activeElement) ? document.activeElement : null;
            composer.parentNode.insertBefore(card, composer);
            if (hadFocus) { hadFocus.focus(); }
        });
    }
    A.dockConfirms = dockConfirms;

    ["showConversation", "showEmptyState"].forEach(function (name) {
        var base = A[name];
        if (typeof base !== "function") { return; }
        A[name] = function () {
            var out = base.apply(this, arguments);
            dockConfirms();
            return out;
        };
    });

    function openPick() {
        var card = document.querySelector('.gb-confirm[data-kind="pick"]');
        return card && card.isConnected ? card : null;
    }

    var held = null;

    function answered(card, go) {
        var send = go && held && held.card === card ? held.send : null;
        held = null;
        setTimeout(function () {
            focusComposer();
            if (send) { A.preSendGuard(function () { send(); focusComposer(); }); }
        }, 0);
    }

    function holdSend(card, onApproved) {
        held = { card: card, send: onApproved };
        dockConfirms();
        if (!card.querySelector(".gb-confirm-note")) {
            var note = document.createElement("p");
            note.className = "gb-confirm-note";
            note.setAttribute("role", "status");
            note.textContent = tr("Sua mensagem ainda não foi enviada: ao continuar, ela segue com o modelo escolhido.",
                "Your message has not been sent yet: if you continue, it goes with the engine you picked.");
            card.insertBefore(note, card.querySelector(".gb-confirm-actions"));
            card.querySelectorAll(".gb-confirm-actions button").forEach(function (btn) {
                btn.addEventListener("click", function () { answered(card, btn.classList.contains("gb-block-btn--acc")); });
            });
            card.addEventListener("keydown", function (e) {
                if (e.key === "Escape") { answered(card, false); }
            });
        }
        card.classList.remove("gb-confirm--ask");
        void card.offsetWidth;
        card.classList.add("gb-confirm--ask");
        (card.querySelector(".gb-block-btn--acc") || card).focus();
    }

    var baseGuard = A.preSendGuard;
    A.preSendGuard = function (onApproved) {
        var card = openPick();
        if (card) { holdSend(card, onApproved); return; }
        if (typeof baseGuard === "function") { baseGuard(onApproved); } else { onApproved(); }
    };
})();
