(function (D) {
    "use strict";
    var M = D.__db;
    var D = window.VibeDialogs;

    // Catalogue lookup with the English fallback, same contract as the rest of
    // the suite JS (`window.gbT`).
    function envText(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function databaseEnvOption(value, key, fallback) {
        var option = D.el("option", "", envText(key, fallback));
        option.value = value;
        return option;
    }

    function sidebar() {
        var box = document.createElement("div");
        box.className = "vibe-dialog-sidebar";

        var envWrap = D.el("div", "vibe-sql-bar");
        envWrap.style.padding = "6px";
        var envSel = D.el("select", "vibe-input");
        envSel.id = "vibeDbEnvSel";
        envSel.style.width = "100%";
        envSel.appendChild(databaseEnvOption("production", "vibe-db-env-production", "production"));
        envSel.appendChild(databaseEnvOption("dev", "vibe-db-env-dev", "dev (_dev twin)"));
        try {
            var savedEnv = localStorage.getItem("gb-vibe-db-env");
            if (savedEnv === "dev" || savedEnv === "production") {
                M.state.env = savedEnv;
                envSel.value = savedEnv;
            }
        } catch (e) { window.gbLogError ? gbLogError(e, "sidebar") : console.error("sidebar", e); }
        envSel.addEventListener("change", function () {
            M.state.env = envSel.value;
            M.state.table = null;
            M.state.page = 1;
            try { localStorage.setItem("gb-vibe-db-env", M.state.env); } catch (e) { window.gbLogError ? gbLogError(e, "sidebar") : console.error("sidebar", e); }
            M.refreshCtxChip();
            var label = document.getElementById("vibeDbTableLabel");
            if (label) label.textContent = M.state.env === "dev" ? "dev database (_dev twin)" : "production database";
            M.loadSchema(false);
        });
        envWrap.appendChild(envSel);

        var list = D.el("div", "vibe-list");
        list.id = "vibeDbTableList";
        list.innerHTML = '<div class="vibe-empty">Loading schema...</div>';

        var foot = D.el("div", "vibe-sql-bar");
        var sql = D.el("textarea", "vibe-textarea");
        sql.id = "vibeDbSql";
        sql.placeholder = "SELECT * FROM table ...";
        sql.rows = 3;
        var run = D.el("button", "vibe-btn primary", "Run");
        run.addEventListener("click", M.runQuery);
        foot.appendChild(sql);
        foot.appendChild(run);

        box.appendChild(envWrap);
        box.appendChild(list);
        box.appendChild(foot);
        return box;
    }

    function main() {
        var box = document.createElement("div");
        box.className = "vibe-dialog-main";

        var toolbar = D.el("div", "vibe-dialog-toolbar");
        var label = D.el("span", "vibe-status info", "no table selected");
        label.id = "vibeDbTableLabel";
        label.setAttribute("role", "status");
        label.setAttribute("aria-live", "polite");
        var ctx = D.el("span", "vibe-status info");
        ctx.id = "vibeDbCtx";
        ctx.style.marginLeft = "10px";
        ctx.innerHTML = (window.GBIcons ? window.GBIcons.html("ban", 14) + " " : "") + "no project selected";
        var refresh = D.el("button", "vibe-btn");
        refresh.innerHTML = (window.GBIcons ? window.GBIcons.html("refresh", 14) + " " : "") + "Refresh";
        refresh.addEventListener("click", function () { M.loadSchema(true); });
        var insert = D.el("button", "vibe-btn");
        insert.id = "vibeDbInsertBtn";
        insert.innerHTML = (window.GBIcons ? window.GBIcons.html("plus", 14) + " " : "") + "Insert Row";
        insert.disabled = true;
        insert.addEventListener("click", M.insertRow);
        var spacer = D.el("span");
        spacer.style.flex = "1";
        var pageExportBtn = D.el("button", "vibe-btn", envText("vibe-db-export-page", "Export current page"));
        pageExportBtn.id = "vibeDbExportPageBtn";
        pageExportBtn.addEventListener("click", function () { M.exportCsv("page"); });
        var exportBtn = D.el("button", "vibe-btn", envText("vibe-db-export-all", "Export CSV"));
        exportBtn.id = "vibeDbExportBtn";
        exportBtn.addEventListener("click", function () { M.exportCsv("all"); });
        toolbar.appendChild(label);
        toolbar.appendChild(ctx);
        toolbar.appendChild(spacer);
        toolbar.appendChild(insert);
        toolbar.appendChild(refresh);
        toolbar.appendChild(pageExportBtn);
        toolbar.appendChild(exportBtn);

        var gridWrap = D.el("div", "vibe-grid");
        gridWrap.id = "vibeDbGrid";
        gridWrap.innerHTML = '<div class="vibe-empty">Select a table from the schema list.</div>';

        var pager = D.el("div", "vibe-browser-status");
        pager.id = "vibeDbPager";
        pager.innerHTML = '<span id="vibeDbRowCount">—</span><span style="flex:1"></span>' +
            '<button class="vibe-btn" id="vibeDbPrev">' + (window.GBIcons ? window.GBIcons.html("chevronLeft", 14) : "") + ' Prev</button>' +
            '<span id="vibeDbPageInfo">Page 1</span>' +
            '<button class="vibe-btn" id="vibeDbNext">Next ' + (window.GBIcons ? window.GBIcons.html("chevronRight", 14) : "") + '</button>';

        box.appendChild(toolbar);
        box.appendChild(gridWrap);
        box.appendChild(pager);
        return box;
    }

    M.sidebar = sidebar;
    M.main = main;
})(window.VibeDialogs);
