(function (D) {
    "use strict";
    var M = D.__db;
    var D = window.VibeDialogs;
    function refreshCtxChip() {
        var chip = document.getElementById("vibeDbCtx");
        if (!chip) return;
        var pid = M.projectId();
        if (!pid) {
            chip.textContent = "⛔ no project selected";
            chip.className = "vibe-status err";
            return;
        }
        chip.textContent = "🗄️ " + M.dbName();
        chip.className = "vibe-status ok";
    }

    document.addEventListener("gb:vibe-project", function () {
        M.refreshCtxChip();
        M.state.table = null;
        M.state.page = 1;
        M.loadSchema(false);
    });

    M.refreshCtxChip = refreshCtxChip;
})(window.VibeDialogs);
