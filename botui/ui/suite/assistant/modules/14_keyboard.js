"use strict";
(function () {
    var A = window.GBAssistant;

    function isMod(e) {
        return e.ctrlKey || e.metaKey;
    }

    function zoomDirection(e) {
        if (e.key === "=" || e.key === "+" || e.code === "NumpadAdd") return 1;
        if (e.key === "-" || e.code === "NumpadSubtract") return -1;
        if (e.key === "0" || e.code === "Numpad0") return 0;
        return null;
    }

    var LAYERS = 'dialog[open], [role="dialog"], [role="alertdialog"], [role="menu"], ' +
        ".gb-model-menu, .gb-user-menu, .gb-drv-ctx, .gb-attach-panel, .gb-lightbox, .gb-quota-drawer";
    function topLayer() {
        var open = Array.prototype.filter.call(document.querySelectorAll(LAYERS), function (el) {
            return !el.hidden && el.getClientRects().length > 0;
        });
        return open[open.length - 1] || null;
    }

    function closeTopLayer(e) {
        var layer = topLayer();
        if (!layer) return false;
        if (layer.tagName === "DIALOG") { e.preventDefault(); layer.close(); }
        else if (layer.classList.contains("gb-user-menu")) { e.preventDefault(); document.dispatchEvent(new MouseEvent("click")); }
        return true;
    }

    document.addEventListener("keydown", function (e) {
        var tag = (e.target.tagName || "").toLowerCase();
        var isInput = tag === "input" || tag === "textarea" || e.target.isContentEditable;

        if (window.GBKeyboard && !window.GBKeyboard.commandAllowed(e, { dialog: true, editor: true })) { return; }

        if (isMod(e) && e.shiftKey && e.key.toUpperCase() === "O") {
            e.preventDefault();
            var btn = document.getElementById("gbNewChat");
            if (btn) { btn.click(); }
            return;
        }
        if (isMod(e) && !e.shiftKey && e.key.toLowerCase() === "n") {
            if (!isInput) {
                e.preventDefault();
                var newBtn = document.getElementById("gbNewChat");
                if (newBtn) { newBtn.click(); }
            }
            return;
        }

        if (isMod(e) && !e.shiftKey && e.key.toLowerCase() === "k") {
            e.preventDefault();
            var search = document.getElementById("gbSearchInput");
            if (search) {
                var sidebar = document.getElementById("gb-sidebar");
                if (sidebar && sidebar.classList.contains("collapsed")) {
                    var toggle = document.getElementById("gbSidebarToggle");
                    if (toggle) { toggle.click(); }
                }
                search.focus();
                search.select();
            }
            return;
        }

        if (isMod(e) && !e.shiftKey && e.key.toLowerCase() === "b") {
            e.preventDefault();
            var sideToggle = document.getElementById("gbSidebarToggle");
            if (sideToggle) { sideToggle.click(); }
            return;
        }

        var zoomKey = isMod(e) && !e.altKey && window.GBZoom ? zoomDirection(e) : null;
        if (zoomKey !== null) {
            e.preventDefault();
            if (zoomKey === 0) { window.GBZoom.reset(); } else { window.GBZoom.step(zoomKey); }
            return;
        }

        if (isMod(e) && e.key === ",") {
            e.preventDefault();
            if (A.currentView === "settings") {
                A.switchView("chat");
            } else {
                A.switchView("settings");
            }
            return;
        }

        if (e.key === "Escape") {
            if (e.defaultPrevented || closeTopLayer(e)) { return; }
            if (A.isStreaming) {
                e.preventDefault();
                A.cancelGeneration();
                return;
            }
            if (A.currentView === "drive" || A.currentView === "settings" || A.currentView === "machine") {
                e.preventDefault();
                A.switchView("chat");
                return;
            }
            return;
        }

        if (e.key === "ArrowUp" && !e.shiftKey && !isMod(e) && isInput) {
            var input = e.target;
            var val = (input.value || "").trim();
            if (val === "" && typeof A.editLastMessage === "function") {
                e.preventDefault();
                A.editLastMessage();
            }
        }
    });

    A.focusComposer = function () {
        var inp = document.getElementById("gbInputDock") ||
                  document.getElementById("gbInputEmpty");
        if (inp) { inp.focus(); }
    };
})();
