(function () {
    "use strict";
    var C = window.GBCanvasBoards ? window.GBCanvasBoards.current() : window._canvasApp;
    if (!C) return;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback) : fallback;
        Object.keys(params || {}).forEach(function (name) {
            text = text.split("{" + name + "}").join(String(params[name]));
        });
        return text;
    }

    function selected() {
        if (C.selectedList) return C.selectedList();
        return C.selectedElements ? Array.from(C.selectedElements).filter(function (el) {
            return C.elements.indexOf(el) !== -1;
        }) : [];
    }

    function editable() {
        return selected().filter(function (el) {
            return !(C.isElementLocked && C.isElementLocked(el));
        });
    }

    function contextForChat() {
        var list = selected();
        if (!list.length) return t("canvas-context-none", "No element selected");
        var groups = {};
        list.forEach(function (el) { if (el.group) groups[el.group] = true; });
        var groupIds = Object.keys(groups);
        var types = list.map(function (el) { return el.type; });
        return t("canvas-context-line", "Canvas {target} · revision {rev} · {count} element(s): {types}", {
            target: groupIds.length ? (t("canvas-group", "Group") + " " + groupIds[0]) : (list[0].type + " " + list[0].id),
            rev: C.historyIndex,
            count: list.length,
            types: types.join(", ")
        });
    }

    function openChat(question) {
        if (!window.GBEntityChat || !window.GBEntityChat.mount) return;
        var config = {
            id: "canvas",
            title: t("canvas-explain-group", "Explain this group"),
            entity: { type: "app", id: "canvas", name: "Canvas" },
            question: question || t("canvas-chat-group-q", "Explain this group and how it was assembled."),
            recheck: function () {
                if (!selected().length) {
                    return { allowed: false, message: t("canvas-select-group", "Select a group or element first.") };
                }
                return { allowed: true };
            }
        };
        Object.defineProperty(config, "context", { get: contextForChat });
        C.chatHandle = window.GBEntityChat.mount(config);
    }

    function updateChat() {
        if (!C.chatHandle || !C.chatHandle.update) return;
        var list = selected();
        C.chatHandle.update({
            entity: { name: list.length ? (t("canvas-group", "Group") + " · " + list.length) : "Canvas" },
            context: "selection"
        });
    }

    C.openChat = openChat;
    C.updateChat = updateChat;

    C.updateSelectionToolbar = function updateSelectionToolbar() {
        var toolbar = C.byId("canvas-selection-toolbar");
        if (!toolbar) return;
        var count = selected().length;
        var editableCount = editable().length;
        toolbar.hidden = count === 0;
        var label = C.byId("canvas-selection-count");
        if (label) label.textContent = count + " " + t("canvas-selected", "selected");
        toolbar.querySelectorAll("[data-group-action]").forEach(function (button) {
            var action = button.getAttribute("data-group-action");
            var disabled = false;
            if (action === "group") disabled = editableCount < 2;
            else if (action === "chat") disabled = count === 0;
            else disabled = editableCount === 0;
            button.disabled = disabled;
        });
    };

    C.moveSelectedLayer = function moveSelectedLayer(direction) {
        var list = editable();
        if (!list.length) return;
        if (direction > 0) {
            for (var i = C.elements.length - 2; i >= 0; i--) {
                if (list.indexOf(C.elements[i]) !== -1 && list.indexOf(C.elements[i + 1]) === -1) {
                    var item = C.elements.splice(i, 1)[0];
                    C.elements.splice(i + 1, 0, item);
                }
            }
        } else {
            for (var j = 1; j < C.elements.length; j++) {
                if (list.indexOf(C.elements[j]) !== -1 && list.indexOf(C.elements[j - 1]) === -1) {
                    var moved = C.elements.splice(j, 1)[0];
                    C.elements.splice(j - 1, 0, moved);
                }
            }
        }
        C.saveHistory();
        C.redraw();
        C.renderLayers();
    };

    C.canvasChatReady = true;
    C.updateSelectionToolbar();
    C.renderLayers();

    function init() {
        if (!C.byId("canvas-app-root")) return;
        if (C._selectionInit) return;
        C._selectionInit = true;
        C.updateSelectionToolbar();
        C.renderLayers();
        var toolbar = C.byId("canvas-selection-toolbar");
        if (toolbar) {
            toolbar.addEventListener("click", function (e) {
                var button = e.target.closest("[data-group-action]");
                if (!button) return;
                var action = button.getAttribute("data-group-action");
                if (action === "group") C.groupSelection();
                else if (action === "ungroup") C.ungroupSelection();
                else if (action === "duplicate") C.duplicateSelection();
                else if (action === "delete") C.deleteSelected();
                else if (action === "front") C.bringToFront();
                else if (action === "back") C.sendToBack();
                else if (action === "lock") C.toggleLockSelected();
                else if (action === "chat") {
                    if (C.openChat) C.openChat(t("canvas-chat-group-q", "Explain this group and how it was assembled."));
                }
            });
        }
    }

    C.selectionInit = init;
    if (document.readyState !== "loading") init();
    document.addEventListener("htmx:afterSwap", init, { signal: C.signal });
})();
