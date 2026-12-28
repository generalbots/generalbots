(function () {
    'use strict';

    var DB = window.DB;

    var DBApp = window.DBApp = {};

    DBApp = Object.assign(DBApp, {
        refreshSchema: DB.loadSchema,

        filterTables: function (q) {
            var query = String(q || '').toLowerCase();
            var filtered = DB.tables.filter(function (t) {
                return t.name.toLowerCase().includes(query);
            });
            DB.renderTableList(filtered);
        },

        selectTable: function (name) {
            DB.currentPage = 0;
            DB.sortColumn = null;
            DB.loadTableData(name);
            document.querySelectorAll('.db-table-item').forEach(function (el) {
                el.classList.toggle('active', el.getAttribute('data-table') === name);
            });
        },

        switchView: function (view) {
            DB.currentView = view;
            DB.selected.clear();
            document.querySelectorAll('.db-view-tab').forEach(function (el) {
                el.classList.toggle('active', el.getAttribute('data-view') === view);
            });
            if (view === 'fields') {
                DB.renderFieldsView();
            } else {
                DB.renderGrid();
            }
        },

        prevPage: function () { if (DB.currentPage > 0) { DB.currentPage--; DB.loadTableData(DB.currentTable); } },
        nextPage: function () { DB.currentPage++; DB.loadTableData(DB.currentTable); },
        setPageSize: function (s) { DB.pageSize = parseInt(s, 10) || 50; DB.currentPage = 0; if (DB.currentTable) DB.loadTableData(DB.currentTable); },

        sortBy: function (col) {
            if (!DB.currentTable) return;
            if (DB.sortColumn === col) {
                DB.sortOrder = (DB.sortOrder === 'asc') ? 'desc' : 'asc';
            } else {
                DB.sortColumn = col;
                DB.sortOrder = 'asc';
            }
            DB.currentPage = 0;
            DB.loadTableData(DB.currentTable);
        },

        applyFilter: function (input) {
            if (!DB.currentTable) return;
            DB.filterAndReload(input.getAttribute('data-col'), input.value.trim());
        },

        toggleSelectAll: function (checkbox) {
            DB.selected.clear();
            if (checkbox.checked) {
                for (var i = 0; i < DB.rows.length; i++) DB.selected.add(i);
            }
            var cbs = document.querySelectorAll('.db-td-check input[type="checkbox"]');
            cbs.forEach(function (cb) { cb.checked = checkbox.checked; });
            document.querySelectorAll('.db-tr').forEach(function (tr) {
                tr.classList.toggle('db-selected', checkbox.checked);
            });
            DB.updateSelectionBar();
        },

        toggleRowSelect: function (row, checked) {
            if (checked) DB.selected.add(row);
            else DB.selected.delete(row);
            var tr = document.querySelector('tr[data-row="' + row + '"]');
            if (tr) tr.classList.toggle('db-selected', checked);
            DB.updateSelectionBar();
        },

        clearSelection: function () {
            DB.selected.clear();
            var selAll = document.getElementById('db-select-all');
            if (selAll) selAll.checked = false;
            document.querySelectorAll('.db-td-check input[type="checkbox"]').forEach(function (cb) { cb.checked = false; });
            document.querySelectorAll('.db-tr').forEach(function (tr) { tr.classList.remove('db-selected'); });
            DB.updateSelectionBar();
        },

        batchDeleteSelected: function () {
            if (!DB.selected.size) return;
            var msg = DB.t('db-confirm-delete-selected', 'Delete {count} selected row(s)?', { count: DB.selected.size });
            if (window.GBModal && window.GBModal.confirm) {
                window.GBModal.confirm(msg, DB.t('db-confirm-title', 'Confirm'), function () {
                    DB.deleteRows(Array.from(DB.selected));
                });
                return;
            }
            DB.deleteRows(Array.from(DB.selected));
        },

        editCell: function (col, row) {
            DB.activeCell = { row: row, colIdx: 0, col: col };
            DB.beginCellEdit(row, col);
        },

        editRow: DB.beginCellEdit,

        deleteRow: function (row) {
            var msg = DB.t('db-confirm-delete', 'Delete this row?');
            if (window.GBModal && window.GBModal.confirm) {
                window.GBModal.confirm(msg, DB.t('db-confirm-title', 'Confirm'), function () {
                    DB.deleteRows([row]);
                });
                return;
            }
            DB.deleteRows([row]);
        },

        addNewRow: function () {
            if (!DB.currentTable) return;
            var body = document.getElementById('db-row-edit-body');
            if (!body) return;
            var html = DB.columns.map(function (col) {
                var isBool = DB.typeOf(col.name).indexOf('bool') !== -1;
                if (DB.isPK(col.name) || col.default_value) {
                    return '<div class="db-form-group"><label>' + DB.sanitize(col.name)
                        + (DB.isPK(col.name) ? ' <span class="db-pk-badge">PK</span>' : ' <span class="db-default-hint">' + DB.sanitize(DB.t('db-auto', 'auto')) + '</span>')
                        + '</label><input type="text" class="db-input" disabled value="' + DB.sanitize(DB.t('db-auto-value', '(auto)')) + '"></div>';
                }
                var input = isBool
                    ? '<input type="checkbox" class="db-input db-bool-input">'
                    : '<input type="' + (DB.isNumericType(col.name) ? 'number' : 'text') + '" class="db-input" placeholder="' + DB.sanitize(col.name) + '">';
                return '<div class="db-form-group"><label>' + DB.sanitize(col.name) + '</label>' + input + '</div>';
            }).join('');
            body.innerHTML = html;
            var modal = document.getElementById('db-cell-edit-modal');
            modal.setAttribute('data-new', '1');
            modal.removeAttribute('data-row');
            modal.style.display = 'flex';
        },

        saveNewRow: async function () {
            var modal = document.getElementById('db-cell-edit-modal');
            var body = modal.querySelector('#db-row-edit-body');
            var obj = {};
            var groups = body.querySelectorAll('.db-form-group');
            for (var i = 0; i < groups.length; i++) {
                var col = DB.columns[i];
                if (DB.isPK(col.name) || col.default_value) continue;
                var input = groups[i].querySelector('input');
                var key = col.name;
                if (input.type === 'checkbox') obj[key] = input.checked;
                else if (DB.isNumericType(col.name)) {
                    var raw = input.value.trim();
                    obj[key] = raw === '' ? null : (isNaN(Number(raw)) ? raw : Number(raw));
                } else obj[key] = input.value;
            }
            if (!Object.keys(obj).length) {
                DB.toast(DB.t('db-no-editable-fields', 'No editable fields'));
                return;
            }
            try {
                await DB.fetchJson(DB.API + '/table/' + encodeURIComponent(DB.currentTable) + '/row', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify(obj)
                });
                modal.style.display = 'none';
                DB.loadTableData(DB.currentTable);
            } catch (e) {
                DB.toast(DB.t('db-error-create-row', 'Error creating row: {error}', { error: e.message }));
            }
        },

        showQueryBuilder: function () {
            var consoleEl = document.getElementById('db-sql-console');
            if (consoleEl) consoleEl.style.display = 'flex';
            var input = document.getElementById('db-sql-input');
            if (input) input.focus();
            if (DBApp.loadSavedQueries) DBApp.loadSavedQueries();
            if (DBApp.loadQueryHistory) DBApp.loadQueryHistory();
        },

        hideQueryBuilder: function () {
            var consoleEl = document.getElementById('db-sql-console');
            if (consoleEl) consoleEl.style.display = 'none';
        },

        executeQuery: async function () {
            var sqlInput = document.getElementById('db-sql-input');
            var sql = sqlInput ? sqlInput.value.trim() : '';
            if (!sql) return;
            var result = document.getElementById('db-sql-result');
            result.setAttribute('aria-busy', 'true');
            result.innerHTML = '<div class="db-loading" role="status">' + DB.sanitize(DB.t('db-executing', 'Executing...')) + '</div>';
            try {
                var data = await DB.fetchJson(DB.API + '/query', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ query: sql })
                });
                if (data.columns && data.rows) {
                    var html = '<table class="db-grid"><thead><tr>';
                    data.columns.forEach(function (c) { html += '<th>' + DB.sanitize(c) + '</th>'; });
                    html += '</tr></thead><tbody>';
                    data.rows.forEach(function (row) {
                        html += '<tr>';
                        data.columns.forEach(function (c) {
                            var v = row[c];
                            html += '<td>' + (v === null ? '<span class="db-null">' + DB.sanitize(DB.t('db-null', 'NULL')) + '</span>' : DB.sanitize(String(v))) + '</td>';
                        });
                        html += '</tr>';
                    });
                    html += '</tbody></table>';
                    result.innerHTML = '<div class="db-success" role="status">' + DB.sanitize(DB.t('database-query-returned', 'Query returned {count} row(s).', { count: data.rows.length })) + '</div>' + html;
                } else if (data.error) {
                    result.innerHTML = '<div class="db-error" role="alert">' + DB.sanitize(data.error) + '</div>';
                } else {
                    result.innerHTML = '<div class="db-success" role="status">' + DB.sanitize(DB.t('db-query-success', 'Query executed successfully')) + '</div>';
                }
            } catch (e) {
                var message = e.status === 401 || e.status === 403
                    ? DB.t('db-readonly-hint', 'Reads run in a read-only transaction. Row edits, imports and schema changes require an administrator.')
                    : e.message;
                result.innerHTML = '<div class="db-error" role="alert">' + DB.sanitize(message) + '</div>';
            } finally {
                result.setAttribute('aria-busy', 'false');
                if (DBApp.loadQueryHistory) DBApp.loadQueryHistory();
            }
        },

        explainQuery: function () {
            var sqlInput = document.getElementById('db-sql-input');
            var sql = sqlInput ? sqlInput.value.trim() : '';
            if (!sql) return;
            var upper = sql.toUpperCase();
            var statement = upper.indexOf('EXPLAIN') === 0 ? sql : 'EXPLAIN ' + sql;
            sqlInput.value = statement;
            DBApp.executeQuery();
        }
    });
})();
