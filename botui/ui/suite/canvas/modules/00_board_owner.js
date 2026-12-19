(function () {
    "use strict";
    if (window.GBCanvasBoards) return;
    var boards = new Map();
    function scriptHost() {
        var script = document.currentScript;
        return script && script.closest ? script.closest('[id^="window-body-"]') : null;
    }
    function current() {
        var host = scriptHost();
        return host ? boards.get(host.id) : window._canvasApp;
    }
    function mount() {
        var host = scriptHost();
        if (!host) return (window._canvasApp = {});
        var previous = boards.get(host.id);
        if (previous) previous.disposeBoard();
        var id = host.id.slice("window-body-".length);
        var controller = new AbortController();
        var board = {
            signal: controller.signal,
            byId: function (name) { return host.querySelector("#" + name); },
            disposeBoard: dispose
        };
        var off;
        function focus(event) {
            if (event.detail && event.detail.id === id) window._canvasApp = board;
        }
        function dispose() {
            if (controller.signal.aborted) return;
            controller.abort();
            if (off) off();
            clearTimeout(board._bootTimer);
            if (board.releaseKeyboard) board.releaseKeyboard();
            boards.delete(host.id);
            if (window._canvasApp === board) {
                var active = window.WindowManager && window.WindowManager.activeWindowId;
                window._canvasApp = boards.get("window-body-" + active) || boards.values().next().value || null;
            }
        }
        boards.set(host.id, board);
        document.addEventListener("gb-window-focus", focus, { signal: board.signal });
        if (window.GBAppLifecycle && window.GBAppLifecycle.onDispose) {
            off = window.GBAppLifecycle.onDispose(id, dispose);
        }
        document.addEventListener("gb-window-close", function (event) {
            if (event.detail && event.detail.id === id) dispose();
        }, { signal: board.signal });
        if (!window._canvasApp || !window.WindowManager || window.WindowManager.activeWindowId === id) {
            window._canvasApp = board;
        }
        return board;
    }
    window.GBCanvasBoards = { current: current, mount: mount };
})();
