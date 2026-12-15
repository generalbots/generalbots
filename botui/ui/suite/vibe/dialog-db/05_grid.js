(function (D) {
    "use strict";
    var M = D.__db;
    var D = window.VibeDialogs;

    function sameContext(ctx) {
        return M.projectId() === ctx.projectId && M.state.env === ctx.env &&
            (ctx.page == null || M.state.page === ctx.page);
    }

    function activeLoad(req) {
        return req && req.seq === M.state.loadSeq &&
            M.state.mode === "table" &&
            M.state.table && M.state.table.name === req.table &&
            sameContext(req) &&
            M.state.page === req.page;
    }

    function activeQuery(req) {
        return req && req.seq === M.state.loadSeq &&
            req.querySeq === M.state.querySeq &&
            M.state.mode === "query" &&
            sameContext(req);
    }

    function queryLabel() {
        var heading = M.envText("vibe-db-query-heading", "Query result");
        if (M.state.queryError) return heading + " — " + M.envText("vibe-db-query-failed", "failed");
        if (M.state.queryAffected != null) {
            return heading + " — " + M.envText("vibe-db-affected-rows", "{count} rows affected", { count: M.state.queryAffected });
        }
        return heading + " — " + M.state.cols.length + " cols · " + M.state.queryDurationMs + " ms";
    }

    function renderGrid() {
        var grid = document.getElementById("vibeDbGrid");
        if (!grid) return;
        var table = document.getElementById("vibeDbTableLabel");
        var queryMode = M.state.mode === "query";
        if (table) {
            if (queryMode) {
                table.textContent = queryLabel();
                table.className = M.state.queryError ? "vibe-status err" : "vibe-status ok";
            } else if (M.state.table) {
                table.textContent = M.state.table.name + " — " + M.state.cols.length + " cols";
                table.className = "vibe-status ok";
            } else {
                table.textContent = window.gbT ? window.gbT("vibe-db-no-table", "no table selected") : "no table selected";
                table.className = "vibe-status info";
            }
        }
        if (queryMode && M.state.queryError) {
            grid.innerHTML = '<div class="vibe-empty" role="alert" aria-live="assertive">' +
                D.esc(M.envText("vibe-db-query-error", "Query error: {detail}", { detail: M.state.queryError })) + "</div>";
            return;
        }
        if (queryMode && M.state.queryAffected != null) {
            grid.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">' +
                D.esc(M.envText("vibe-db-affected-rows", "{count} rows affected", { count: M.state.queryAffected })) + "</div>";
            return;
        }
        if (!M.state.cols.length) {
            var emptyText = queryMode
                ? M.envText("vibe-db-query-empty", "Query returned no rows.")
                : "No data.";
            grid.innerHTML = '<div class="vibe-empty">' + D.esc(emptyText) + "</div>";
            return;
        }
        if (queryMode && !M.state.rows.length) {
            grid.innerHTML = '<div class="vibe-empty">' + D.esc(M.envText("vibe-db-query-empty", "Query returned no rows.")) + "</div>";
            return;
        }
        var canEdit = !queryMode && M.state.ready && M.state.table;
        var ctx = M.tableContext ? M.tableContext() : { projectId: M.projectId(), env: M.state.env };
        var tableName = M.state.table ? M.state.table.name : "";
        var html = '<table class="vibe-table"><thead><tr><th>#</th>';
        M.state.cols.forEach(function (c) {
            html += "<th>" + D.esc(c) + (!queryMode && M.state.pk === c ? " <span aria-hidden=\"true\">" +
                (window.GBIcons ? window.GBIcons.html("key", 12) : "") + "</span>" : "") + "</th>";
        });
        html += queryMode ? "</tr></thead><tbody>" : "<th></th></tr></thead><tbody>";
        M.state.rows.forEach(function (row, i) {
            html += "<tr><td>" + ((M.state.page - 1) * M.state.pageSize + i + 1) + "</td>";
            M.state.cols.forEach(function (c, index) {
                var v = M.cellValue(row, c, index);
                if (queryMode) {
                    html += "<td>" + D.esc(v == null ? "NULL" : String(v)) + "</td>";
                    return;
                }
                var pk = M.pkValue(row);
                var key = M.draftKey ? M.draftKey(tableName, ctx.env, ctx.projectId, pk, c) : "";
                var draft = M.state.drafts ? M.state.drafts[key] : undefined;
                var display = v == null ? "" : String(v);
                var value = draft === undefined ? display : draft;
                var orig = v == null ? "" : String(v);
                html += "<td><input class='vibe-input vibe-cell' data-col='" + D.esc(c) +
                    "' data-pk='" + D.esc(pk) +
                    "' data-orig='" + D.esc(orig).replace(/'/g, "&#39;") +
                    "' data-orig-null='" + (v == null ? "1" : "0") +
                    "' data-table='" + D.esc(tableName) +
                    "' data-env='" + D.esc(ctx.env) +
                    "' data-project='" + D.esc(ctx.projectId) +
                    "' data-page='" + D.esc(String(M.state.page)) +
                    "' data-mode='table' value='" + D.esc(value).replace(/'/g, "&#39;") + "' " +
                    (canEdit ? "" : "disabled ") +
                    "style='width:100%;box-sizing:border-box;padding:3px 6px;font-size: var(--id-text-xs);background:var(--bg,#0e0e1a);color:" +
                    (v == null ? "#666" : "var(--text,#ddd)") + ";border:1px solid transparent;border-radius: var(--id-radius-sm);' " +
                    "placeholder='" + (v == null ? "NULL" : "") + "' title='" + D.esc(v == null ? "NULL" : display).replace(/'/g, "&#39;") + "'></td>";
            });
            if (!queryMode) {
                html += "<td><button class='vibe-btn vibe-del-btn' title='Delete row' " + (canEdit ? "" : "disabled ") +
                    "style='padding:2px 7px;'>" + (window.GBIcons ? window.GBIcons.html("trash", 14) : "") + "</button></td>";
            }
            html += "</tr>";
        });
        html += "</tbody></table>";
        grid.innerHTML = html;

        grid.querySelectorAll(".vibe-cell").forEach(function (input) {
            input.addEventListener("keydown", function (e) {
                if (e.key === "Enter") { e.preventDefault(); M.saveCell(input); }
                if (e.key === "Escape") { input.value = input.dataset.orig; input.blur(); }
            });
            input.addEventListener("blur", function () {
                if (input.value !== input.dataset.orig) M.saveCell(input);
            });
        });
        if (!queryMode) {
            grid.querySelectorAll(".vibe-del-btn").forEach(function (btn, i) {
                btn.addEventListener("click", function () { M.deleteRow(M.state.rows[i]); });
            });
        }
    }

    function loadSchema(quiet) {
        if (!M.projectId()) {
            M.state.tables = [];
            M.state.table = null;
            M.state.mode = "table";
            M.state.ready = false;
            var list0 = document.getElementById("vibeDbTableList");
            if (list0) list0.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">Select a Vibe project to inspect its database.</div>';
            var grid0 = document.getElementById("vibeDbGrid");
            if (grid0) grid0.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">No project selected — open a project in Vibe first.</div>';
            return;
        }
        if (!quiet) {
            var list = document.getElementById("vibeDbTableList");
            if (list) list.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">Loading schema...</div>';
        }
        var seq = ++M.state.schemaSeq;
        var ctx = { projectId: M.projectId(), env: M.state.env };
        M.apiEnv("/api/database/schema", {}, ctx).then(function (data) {
            if (seq !== M.state.schemaSeq || !sameContext(ctx)) return;
            M.state.tables = (data && data.tables) || [];
            M.renderTableList();
            if (M.state.mode === "table" && M.state.table) M.loadTableData();
        }).catch(function (err) {
            if (seq !== M.state.schemaSeq || !sameContext(ctx)) return;
            var list = document.getElementById("vibeDbTableList");
            if (list) list.innerHTML = '<div class="vibe-empty" role="alert" aria-live="assertive">Schema error: ' + D.esc(err) + "</div>";
        });
    }

    function loadTableData() {
        if (!M.state.table || M.state.mode !== "table") return;
        var table = M.state.table;
        var ctx = { projectId: M.projectId(), env: M.state.env };
        var req = {
            seq: ++M.state.loadSeq,
            projectId: ctx.projectId,
            env: ctx.env,
            table: table.name,
            page: M.state.page,
            pageSize: M.state.pageSize,
        };
        M.state.activeLoad = req;
        M.state.ready = false;
        M.state.queryError = null;
        M.state.queryAffected = null;
        M.updateMutationControls();
        var label = document.getElementById("vibeDbTableLabel");
        if (label) {
            label.textContent = table.name + " — loading…";
            label.className = "vibe-status info";
        }
        var grid = document.getElementById("vibeDbGrid");
        if (grid) grid.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">Loading ' + D.esc(table.name) + "...</div>";
        M.apiEnv("/api/database/table/" + encodeURIComponent(table.name) + "/data?page=" +
            M.state.page + "&page_size=" + M.state.pageSize, {}, ctx).then(function (data) {
            if (!activeLoad(req)) return;
            if (!data || !data.columns) {
                M.state.cols = [];
                M.state.rows = [];
                M.state.total = 0;
                M.state.pk = null;
                M.state.ready = true;
                M.updateMutationControls();
                renderGrid();
                renderPager();
                return;
            }
            M.state.cols = data.columns || [];
            M.state.rows = data.rows || [];
            M.state.total = data.total_rows || 0;
            M.state.pk = data.pk_column || null;
            M.state.ready = true;
            M.updateMutationControls();
            renderGrid();
            renderPager();
        }).catch(function (err) {
            if (!activeLoad(req)) return;
            M.state.ready = false;
            M.updateMutationControls();
            if (grid) grid.innerHTML = '<div class="vibe-empty" role="alert" aria-live="assertive">Load error: ' + D.esc(err) + "</div>";
            renderPager();
        });
    }

    function renderPager() {
        var pager = document.getElementById("vibeDbPager");
        if (!pager) return;
        var info = document.getElementById("vibeDbPageInfo");
        var count = document.getElementById("vibeDbRowCount");
        var prev = document.getElementById("vibeDbPrev");
        var next = document.getElementById("vibeDbNext");
        if (M.state.mode === "query") {
            if (info) info.textContent = "—";
            if (count) {
                count.textContent = M.state.queryAffected != null
                    ? M.envText("vibe-db-affected-rows", "{count} rows affected", { count: M.state.queryAffected })
                    : M.state.rows.length + " rows";
            }
            if (prev) prev.disabled = true;
            if (next) next.disabled = true;
            return;
        }
        var pages = Math.max(1, Math.ceil(M.state.total / M.state.pageSize));
        if (info) info.textContent = "Page " + M.state.page + " of " + pages;
        if (count) count.textContent = M.state.total + " rows";
        if (prev) prev.disabled = !M.state.ready || M.state.page <= 1;
        if (next) next.disabled = !M.state.ready || M.state.page >= pages;
    }

    function runQuery() {
        var sql = document.getElementById("vibeDbSql");
        if (!sql || !sql.value.trim()) return;
        var text = sql.value.trim();
        var ctx = { projectId: M.projectId(), env: M.state.env };
        var req = { seq: ++M.state.loadSeq, querySeq: ++M.state.querySeq, projectId: ctx.projectId, env: ctx.env };
        M.state.mode = "query";
        M.state.table = null;
        M.state.activeQuery = req;
        M.state.ready = false;
        M.state.cols = [];
        M.state.rows = [];
        M.state.total = 0;
        M.state.pk = null;
        M.state.page = 1;
        M.state.queryError = null;
        M.state.queryAffected = null;
        M.state.queryDurationMs = 0;
        M.updateMutationControls();
        M.renderTableList();
        M.renderPager();
        var grid = document.getElementById("vibeDbGrid");
        if (grid) grid.innerHTML = '<div class="vibe-empty" role="status" aria-live="polite">Running query...</div>';
        var started = Date.now();
        M.apiEnv("/api/database/query", { method: "POST", body: { query: text } }, ctx).then(function (data) {
            if (!activeQuery(req)) return;
            M.state.queryDurationMs = Date.now() - started;
            var affected = data && (typeof data.affected_rows === "number" ? data.affected_rows
                : (typeof data.rows_affected === "number" ? data.rows_affected : null));
            if (!data || data.error || !Array.isArray(data.columns)) {
                if (affected != null) {
                    M.state.queryAffected = affected;
                    M.state.queryError = null;
                    M.state.ready = true;
                } else {
                    M.state.queryError = (data && (data.error || data.message)) || "invalid response";
                    M.state.ready = false;
                }
                M.updateMutationControls();
                renderGrid();
                M.renderPager();
                return;
            }
            M.state.cols = (data.columns || []).map(function (c) { return String(c); });
            M.state.rows = data.rows || [];
            M.state.total = M.state.rows.length;
            M.state.queryError = null;
            M.state.queryAffected = null;
            M.state.ready = true;
            M.updateMutationControls();
            renderGrid();
            M.renderPager();
        }).catch(function (err) {
            if (!activeQuery(req)) return;
            M.state.queryDurationMs = Date.now() - started;
            M.state.queryError = err && err.message ? err.message : String(err);
            M.state.ready = false;
            M.updateMutationControls();
            renderGrid();
            M.renderPager();
        });
    }

    function downloadCsv(text, filename) {
        var blob = new Blob([text], { type: "text/csv;charset=utf-8" });
        var urlApi = window.URL || window.webkitURL;
        var url = urlApi.createObjectURL(blob);
        var a = document.createElement("a");
        a.href = url;
        a.download = filename;
        if (document.body && document.body.appendChild) document.body.appendChild(a);
        a.click();
        if (a.remove) a.remove();
        setTimeout(function () { urlApi.revokeObjectURL(url); }, 0);
    }

    function fetchAllRows(tableName, ctx, columns) {
        var collected = [];
        var cols = columns && columns.length ? columns.slice() : [];
        var page = 1;
        function next() {
            return M.apiEnv("/api/database/table/" + encodeURIComponent(tableName) + "/data?page=" +
                page + "&page_size=1000", {}, ctx).then(function (data) {
                if (data && Array.isArray(data.columns) && data.columns.length) {
                    cols = data.columns.map(function (c) { return String(c); });
                }
                var rows = (data && data.rows) || [];
                collected = collected.concat(rows);
                var total = data && typeof data.total_rows === "number" ? data.total_rows : collected.length;
                if (!rows.length || collected.length >= total || page > 10000) {
                    return { columns: cols, rows: collected };
                }
                page += 1;
                return next();
            });
        }
        return next();
    }

    function setStatus(text, cls) {
        var status = document.getElementById("vibeDbTableLabel");
        if (!status) return;
        status.textContent = text;
        status.className = "vibe-status " + (cls || "info");
    }

    function exportCsv(scope) {
        scope = scope === "page" ? "page" : "all";
        if (M.state.mode === "query") {
            if (!M.state.cols.length) return;
            downloadCsv(M.buildCsv(M.state.cols, M.state.rows), "query.csv");
            return;
        }
        if (!M.state.table || !M.state.cols.length) return;
        var tableName = M.state.table.name;
        var ctx = { projectId: M.projectId(), env: M.state.env };
        var exportSeq = M.state.loadSeq;
        if (scope === "page") {
            downloadCsv(M.buildCsv(M.state.cols, M.state.rows), tableName + "-page-" + M.state.page + ".csv");
            return;
        }
        if (M.state.total <= M.state.rows.length) {
            downloadCsv(M.buildCsv(M.state.cols, M.state.rows), tableName + ".csv");
            return;
        }
        fetchAllRows(tableName, ctx, M.state.cols).then(function (result) {
            if (M.state.mode !== "table" || !M.state.table || M.state.table.name !== tableName ||
                !sameContext(ctx) || M.state.loadSeq !== exportSeq) return;
            downloadCsv(M.buildCsv(result.columns, result.rows), tableName + ".csv");
        }).catch(function (err) {
            if (M.state.mode === "table" && M.state.table && M.state.table.name === tableName &&
                sameContext(ctx) && M.state.loadSeq === exportSeq) {
                setStatus(M.envText("vibe-db-export-failed", "Export failed: {detail}", { detail: err && err.message ? err.message : String(err) }), "err");
            }
        });
    }

    M.renderGrid = renderGrid;
    M.loadSchema = loadSchema;
    M.loadTableData = loadTableData;
    M.renderPager = renderPager;
    M.runQuery = runQuery;
    M.exportCsv = exportCsv;
    M.activeLoad = activeLoad;
    M.activeQuery = activeQuery;
})(window.VibeDialogs);
