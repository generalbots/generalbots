(function (D) {
    "use strict";
    var M = D.__db;
    var D = window.VibeDialogs;
    function draftStore() {
        if (!M.state.drafts) M.state.drafts = {};
        return M.state.drafts;
    }
    function renderTableList() {
        var list = document.getElementById("vibeDbTableList");
        if (!list) return;
        if (!M.state.tables.length) {
            list.innerHTML = '<div class="vibe-empty">No tables found.</div>';
            var grid = document.getElementById("vibeDbGrid");
            if (grid) grid.innerHTML = '<div class="vibe-empty">The schema is empty.</div>';
            return;
        }
        list.innerHTML = "";
        M.state.tables.forEach(function (t) {
            var row = D.el("div", "vibe-list-item");
            if (M.state.mode === "table" && M.state.table && M.state.table.name === t.name) row.classList.add("active");
            row.innerHTML = "<span>🗄️ " + D.esc(t.name) + "</span>" +
                '<span class="meta">' + t.row_count + " rows</span>";
            row.addEventListener("click", function () {
                M.state.mode = "table";
                M.state.table = t;
                M.state.page = 1;
                M.state.ready = false;
                M.state.cols = [];
                M.state.rows = [];
                M.state.total = 0;
                M.state.pk = null;
                M.state.queryError = null;
                M.state.queryAffected = null;
                M.renderTableList();
                M.loadTableData();
            });
            list.appendChild(row);
        });
    }

    function tableContext() {
        return { projectId: M.projectId(), env: M.state.env, page: M.state.page };
    }

    function sameContext(ctx) {
        return M.projectId() === ctx.projectId && M.state.env === ctx.env &&
            (ctx.page == null || M.state.page === ctx.page);
    }

    function activeTable(name, ctx) {
        return M.state.mode === "table" && M.state.table && M.state.table.name === name && sameContext(ctx);
    }

    function pkValue(row) {
        var pk = M.state.pk && M.state.cols.indexOf(M.state.pk) >= 0 ? M.state.pk : (M.state.cols[0] || null);
        if (!pk) return "";
        var index = M.state.cols.indexOf(pk);
        var v = M.cellValue(row, pk, index);
        if (v == null && index !== 0) v = M.cellValue(row, M.state.cols[0], 0);
        return v != null ? String(v) : "";
    }

    function cellInput(row, col, current, rowIndex) {
        var input = document.createElement("input");
        input.type = "text";
        var tableName = M.state.table ? M.state.table.name : "";
        var ctx = tableContext();
        var pk = M.pkValue(row);
        var key = M.draftKey(tableName, ctx.env, ctx.projectId, pk, col);
        var draft = draftStore()[key];
        var display = current == null ? "" : String(current);
        input.value = draft === undefined ? display : draft;
        input.className = "vibe-input";
        input.style.width = "100%";
        input.style.boxSizing = "border-box";
        input.dataset.col = col;
        input.dataset.pk = pk;
        input.dataset.orig = current == null ? "" : String(current);
        input.dataset.origNull = current == null ? "1" : "0";
        input.placeholder = current == null ? "NULL" : "";
        input.dataset.table = tableName;
        input.dataset.env = ctx.env;
        input.dataset.project = ctx.projectId;
        input.dataset.index = String(rowIndex);
        input.dataset.page = String(ctx.page);
        input.dataset.mode = "table";
        input.disabled = !M.state.ready || M.state.mode !== "table";
        return input;
    }

    function persistCell(tableName, ctx, row, col, value) {
        var index = M.state.cols.indexOf(col);
        if (index < 0) return;
        if (Object.prototype.hasOwnProperty.call(row, col) || !Object.prototype.hasOwnProperty.call(row, "c" + (index + 1))) {
            row[col] = value;
        } else {
            row["c" + (index + 1)] = value;
        }
        void tableName;
        void ctx;
    }

    function saveCell(input) {
        var tableName = input.dataset.table;
        var ctx = { projectId: input.dataset.project || "", env: input.dataset.env || "" };
        var rawPage = input.dataset.page;
        ctx.page = rawPage === undefined || rawPage === null || String(rawPage).trim() === ""
            ? null
            : Number(rawPage);
        if (ctx.page !== null && (!isFinite(ctx.page) || Math.floor(ctx.page) !== ctx.page)) return;
        if (input.dataset.mode && input.dataset.mode !== "table") return;
        if (!tableName) return;
        var col = input.dataset.col;
        var pk = input.dataset.pk;
        var value = input.value;
        var unchanged = input.dataset.origNull === "1" ? value === "" : value === input.dataset.orig;
        if (unchanged) return;
        var key = M.draftKey(tableName, ctx.env, ctx.projectId, pk, col);
        if (!activeTable(tableName, ctx) || !M.state.ready) {
            if (value !== input.dataset.orig) draftStore()[key] = value;
            else delete draftStore()[key];
            return;
        }
        input.disabled = true;
        var req = {
            column: col,
            value: value === "" ? null : value,
        };
        var url = "/api/database/table/" + encodeURIComponent(tableName) + "/row/" + encodeURIComponent(pk);
        M.apiEnv(url, { method: "PUT", body: req }, ctx).then(function (data) {
            var status = document.getElementById("vibeDbTableLabel");
            var current = activeTable(tableName, ctx) && M.state.ready;
            if (data && data.success) {
                delete draftStore()[key];
                input.dataset.orig = value;
                if (!current) return;
                input.disabled = false;
                var row = M.state.rows.find(function (r) { return M.pkValue(r) === String(pk); });
                if (row) persistCell(tableName, ctx, row, col, value === "" ? null : value);
                if (status) {
                    status.textContent = M.envText("vibe-db-saved-cell", "saved {col} = {value}", { col: col, value: value.substring(0, 40) });
                    status.className = "vibe-status ok";
                }
                setTimeout(function () {
                    if (status && activeTable(tableName, ctx) && M.state.table) {
                        status.textContent = M.state.table.name + " — " + M.state.cols.length + " cols";
                        status.className = "vibe-status ok";
                    }
                }, 1800);
            } else {
                draftStore()[key] = value;
                if (!current) return;
                input.disabled = false;
                input.value = value;
                if (status) {
                    status.textContent = "save failed: " + ((data && data.error) || "error");
                    status.className = "vibe-status err";
                }
            }
        }).catch(function (err) {
            var status = document.getElementById("vibeDbTableLabel");
            draftStore()[key] = value;
            if (!activeTable(tableName, ctx) || !M.state.ready) return;
            input.disabled = false;
            input.value = value;
            if (status) {
                status.textContent = "save error: " + err;
                status.className = "vibe-status err";
            }
        });
    }

    function dbConfirm(message, title) {
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            return new Promise(function (resolve) {
                window.GBModal.confirm(String(message), title || "Confirm", function () { resolve(true); }, function () { resolve(false); });
            });
        }
        return Promise.resolve(false);
    }

    function dbPrompt(message, defaultValue, title) {
        if (window.GBModal && typeof window.GBModal.prompt === "function") {
            return new Promise(function (resolve) {
                window.GBModal.prompt(String(message), defaultValue == null ? "" : String(defaultValue), title || "Input", function (v) {
                    resolve(v == null ? null : String(v));
                });
            });
        }
        return Promise.resolve(null);
    }

    async function deleteRow(row) {
        if (M.state.mode !== "table" || !M.state.table || !M.state.ready) return;
        var tableName = M.state.table.name;
        var ctx = tableContext();
        var pk = M.pkValue(row);
        var ok = await dbConfirm("Delete row with " + (M.state.pk || "id") + " = " + pk + "?", "Delete row");
        if (!ok) return;
        if (!activeTable(tableName, ctx) || !M.state.ready) return;
        var url = "/api/database/table/" + encodeURIComponent(tableName) + "/row/" + encodeURIComponent(pk);
        M.apiEnv(url, { method: "DELETE" }, ctx).then(function (data) {
            if (!activeTable(tableName, ctx)) return;
            var status = document.getElementById("vibeDbTableLabel");
            if (data && data.success) {
                if (status) { status.textContent = "row deleted"; status.className = "vibe-status ok"; }
                M.loadTableData();
            } else if (status) {
                status.textContent = "delete failed: " + ((data && data.error) || "error");
                status.className = "vibe-status err";
            }
        }).catch(function (err) {
            if (!activeTable(tableName, ctx)) return;
            var status = document.getElementById("vibeDbTableLabel");
            if (status) { status.textContent = "delete error: " + err; status.className = "vibe-status err"; }
        });
    }

    async function insertRow() {
        if (M.state.mode !== "table" || !M.state.table || !M.state.ready) return;
        var tableName = M.state.table.name;
        var ctx = tableContext();
        var cols = M.state.cols.slice();
        var data = {};
        for (var i = 0; i < cols.length; i++) {
            var c = cols[i];
            if (!activeTable(tableName, ctx) || !M.state.ready) return;
            var v = await dbPrompt("Value for " + c + " (blank = NULL):", "", "Insert row");
            if (v === null) return;
            if (!activeTable(tableName, ctx) || !M.state.ready) return;
            if (v === "") {
                data[c] = null;
            } else {
                if (/^-?\d+(\.\d+)?$/.test(v) && String(parseFloat(v)) === v) data[c] = parseFloat(v);
                else if (v === "true") data[c] = true;
                else if (v === "false") data[c] = false;
                else data[c] = v;
            }
        }
        if (!activeTable(tableName, ctx) || !M.state.ready) return;
        var url = "/api/database/table/" + encodeURIComponent(tableName) + "/row";
        M.apiEnv(url, { method: "POST", body: { data: data } }, ctx).then(function (res) {
            if (!activeTable(tableName, ctx)) return;
            var status = document.getElementById("vibeDbTableLabel");
            if (res && res.success) {
                if (status) { status.textContent = "row inserted"; status.className = "vibe-status ok"; }
                M.loadTableData();
            } else if (status) {
                status.textContent = "insert failed: " + ((res && res.error) || "error");
                status.className = "vibe-status err";
            }
        }).catch(function (err) {
            if (!activeTable(tableName, ctx)) return;
            var status = document.getElementById("vibeDbTableLabel");
            if (status) { status.textContent = "insert error: " + err; status.className = "vibe-status err"; }
        });
    }

    function updateMutationControls() {
        var tableMode = M.state.mode === "table" && M.state.table && M.state.ready;
        var insert = document.getElementById("vibeDbInsertBtn");
        if (insert) insert.disabled = !tableMode;
        var pageExport = document.getElementById("vibeDbExportPageBtn");
        if (pageExport) pageExport.disabled = M.state.mode === "query" || (M.state.mode === "table" && !M.state.ready);
        var exportAll = document.getElementById("vibeDbExportBtn");
        if (exportAll) exportAll.disabled = M.state.mode === "table" ? !M.state.table : false;
    }

    M.renderTableList = renderTableList;
    M.pkValue = pkValue;
    M.cellInput = cellInput;
    M.saveCell = saveCell;
    M.deleteRow = deleteRow;
    M.insertRow = insertRow;
    M.updateMutationControls = updateMutationControls;
    M.tableContext = tableContext;
    M.activeTable = activeTable;
})(window.VibeDialogs);
