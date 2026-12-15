(function (D) {
    "use strict";
    var M = D.__db;
    var D = window.VibeDialogs;
    D.register("db", {
        build: function (body) {
            body.appendChild(M.sidebar());
            body.appendChild(M.main());
            M.refreshCtxChip();
            M.updateMutationControls();
            M.loadSchema(false);
            var prev = document.getElementById("vibeDbPrev");
            var next = document.getElementById("vibeDbNext");
            if (prev) prev.addEventListener("click", function () {
                if (M.state.page > 1) { M.state.page--; M.loadTableData(); }
            });
            if (next) next.addEventListener("click", function () {
                M.state.page++; M.loadTableData();
            });
        },
        teardown: function () {
            M.state = M.defaultState ? M.defaultState() : { tables: [], table: null, page: 1, pageSize: 100, cols: [], rows: [], pk: null, env: "production", mode: "table", ready: false, loadSeq: 0, schemaSeq: 0, querySeq: 0, queryDurationMs: 0, queryAffected: null, queryError: null, drafts: {} };
        },
    });
    document.addEventListener('gb:vibe-app-refresh', function () {
        M.loadSchema(false);
    });
})(window.VibeDialogs);
