(function () {
    'use strict';

    var DB = window.DB;

    DB.fetchJson = async function (url, opts) {
        var resp = await fetch(url, opts);
        if (!resp.ok) {
            var body = await resp.json().catch(function () { return {}; });
            var error = new Error(body.error || ('HTTP ' + resp.status));
            error.status = resp.status;
            if (body.code) error.code = body.code;
            throw error;
        }
        return resp.json();
    };

    DB.rowKeyReady = function () {
        if (!DB.pkColumn) return false;
        return !Array.isArray(DB.pkColumns) || DB.pkColumns.length === 1;
    };

    DB.loadSchema = async function () {
        var list = document.getElementById('db-table-list');
        if (list) list.setAttribute('aria-busy', 'true');
        try {
            var data = await DB.fetchJson(DB.API + '/schema');
            DB.tables = (data.tables || []).map(function (t) {
                return {
                    name: t.name || t.table_name || '',
                    columns: (t.columns || []).map(function (c) {
                        return {
                            name: c.name || c.column_name || '',
                            data_type: c.data_type || '',
                            nullable: c.nullable !== false,
                            is_pk: !!c.is_pk,
                            is_fk: !!c.is_fk,
                            default_value: c.default_value || null
                        };
                    }),
                    column_count: t.column_count || (t.columns ? t.columns.length : 0),
                    row_count: t.row_count != null ? t.row_count : null,
                    table_size: t.table_size || ''
                };
            });
            DB.renderTableList();
            DB.renderStartup();
        } catch (e) {
            if (list) list.innerHTML = '<div class="db-error" role="alert">Error loading schema: ' + DB.sanitize(e.message) + '</div>';
        } finally {
            if (list) list.setAttribute('aria-busy', 'false');
        }
    };

    function enrichColumns() {
        DB.columns = [];
        DB.typeMap = {};
        for (var i = 0; i < DB.tables.length; i++) {
            if (DB.tables[i].name === DB.currentTable) {
                DB.columns = DB.tables[i].columns || [];
                break;
            }
        }
        DB.columns.forEach(function (c) {
            DB.typeMap[c.name] = c.data_type || '';
        });
    }

    DB.loadSequence = 0;

    DB.loadTableData = async function (tableName) {
        // #3362 — selecting another table while this request is in flight must
        // not let the older response replace the newer grid. Only the latest
        // selection owns the rows, columns, keys and busy state.
        var sequence = ++DB.loadSequence;
        var changedTable = DB.currentTable !== tableName;
        var filters = document.getElementById('db-filters');
        if (changedTable) {
            DB.activeFilter = null;
            DB.chatContext = null;
            if (filters) filters.replaceChildren();
        }
        DB.currentTable = tableName;
        DB.currentView = 'grid';
        DB.selected.clear();
        DB.updateSelectionBar();
        DB.rowPks = [];
        DB.rows = [];
        enrichColumns();
        DB.activeCell = null;
        DB.widthKey = 'db-colwidths:' + tableName;
        DB.applyWidths();

        var tbl = document.getElementById('db-current-table');
        if (tbl) tbl.textContent = tableName;
        var tabs = document.getElementById('db-view-tabs');
        if (tabs) {
            tabs.style.display = 'flex';
            tabs.querySelectorAll('.db-view-tab').forEach(function (tab) {
                tab.classList.toggle('active', tab.getAttribute('data-view') === 'grid');
            });
        }
        var pag = document.getElementById('db-pagination');
        if (pag) pag.style.display = 'none';
        var count = document.getElementById('db-row-count');
        if (count) count.textContent = '';

        var url = DB.API + '/table/' + encodeURIComponent(tableName) + '/data?page=' + (DB.currentPage + 1) + '&page_size=' + DB.pageSize;
        if (DB.sortColumn) url += '&sort=' + encodeURIComponent(DB.sortColumn) + '&sort_order=' + DB.sortOrder;
        if (DB.activeFilter) {
            url += '&filter_col=' + encodeURIComponent(DB.activeFilter.column)
                + '&filter_op=' + DB.activeFilter.operator + '&filter_val=' + encodeURIComponent(DB.activeFilter.value);
        }

        var container = document.getElementById('db-grid-container');
        if (container) {
            container.setAttribute('aria-busy', 'true');
            container.innerHTML = '<div class="db-loading" role="status">' + (typeof window.gbT === "function" ? window.gbT("database-table-loading", "Loading table data...") : "Loading table data...") + '</div>';
        }
        try {
            var data = await DB.fetchJson(url);
            if (sequence !== DB.loadSequence) return;
            DB.columns = [];
            DB.rows = data.rows || [];
            DB.totalCount = data.total != null ? data.total : (data.total_rows != null ? data.total_rows : DB.rows.length);
            DB.pkColumn = data.pk_column || null;
            enrichColumns();
            DB.pkColumns = DB.columns.filter(function (c) { return !!c.is_pk; }).map(function (c) { return c.name; });
            if (DB.pkColumns.length === 1) DB.pkColumn = DB.pkColumns[0];
            else if (DB.pkColumns.length > 1) DB.pkColumn = null;
            else if (data.pk_column) DB.pkColumns = [data.pk_column];
            else DB.pkColumn = null;
            DB.rowPks = DB.rows.map(function (row) {
                return DB.pkColumn && row[DB.pkColumn] != null ? String(row[DB.pkColumn]) : null;
            });

            if (count && !DB.activeFilter) count.textContent = DB.totalCount + ' rows';
            if (DB.currentView === 'fields') DB.renderFieldsView();
            else DB.renderGrid();
            if (pag) pag.style.display = 'flex';
            DB.renderPagination();
            if (!filters || !filters.childElementCount) DB.renderFilters();
        } catch (e) {
            if (sequence !== DB.loadSequence) return;
            if (container) container.innerHTML = '<div class="db-empty-state" role="alert"><p>Error: ' + DB.sanitize(e.message) + '</p></div>';
        } finally {
            if (container && sequence === DB.loadSequence) container.setAttribute('aria-busy', 'false');
        }
    };

    DB.renderFilters = function () {
        var el = document.getElementById('db-filters');
        if (!el) return;
        if (!DB.columns.length) { el.style.display = 'none'; return; }
        el.style.display = 'flex';
        el.innerHTML = '<span class="db-filter-label">Filter:</span>'
            + DB.columns.map(function (col) {
                var name = col.name;
                return '<input type="text" class="db-filter-input" placeholder="' + DB.sanitize(name) + '" data-col="' + DB.sanitize(name) + '" oninput="DBApp.applyFilter(this)">';
            }).join('');
    };

    DB.filterAndReload = function (col, val) {
        // The API accepts one column at a time. Keep its input focused and
        // clear any previous column so the visible filters match the request.
        document.querySelectorAll('#db-filters input').forEach(function (input) {
            if (input.getAttribute('data-col') !== col) input.value = '';
        });
        var operator = /char|text|citext/.test(DB.typeOf(col)) ? 'ilike' : 'eq';
        DB.activeFilter = val ? { column: col, operator: operator, value: val } : null;
        DB.currentPage = 0;
        return DB.loadTableData(DB.currentTable);
    };

    DB.deleteRows = async function (indices) {
        var ids = [];
        indices.forEach(function (i) {
            if (DB.rowPks[i]) ids.push(DB.rowPks[i]);
        });
        if (!ids.length) return;
        try {
            await DB.fetchJson(DB.API + '/table/' + encodeURIComponent(DB.currentTable) + '/rows/batch-delete', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ ids: ids })
            });
            DB.selected.clear();
            DB.loadTableData(DB.currentTable);
        } catch (e) {
            var msg = 'Error deleting rows: ' + e.message;
            if (window.GBToasts && window.GBToasts.show) window.GBToasts.show('Database', msg, 'error');
            else if (window.GBModal && window.GBModal.alert) window.GBModal.alert(msg, 'Database');
        }
    };

    DB.saveCellValue = async function (col, rowIdx, rawValue) {
        var pk = DB.rowPks[rowIdx];
        if (!pk) {
            if (window.GBToasts && window.GBToasts.show) window.GBToasts.show('Database', 'No primary key available for this row', 'error');
            else if (window.GBModal && window.GBModal.alert) window.GBModal.alert('No primary key available for this row', 'Database');
            return;
        }
        var targetTable = DB.currentTable;
        var original = DB.rows[rowIdx] ? DB.rows[rowIdx][col] : null;
        var value = rawValue;
        if (DB.isNumericType(col)) {
            if (value === '' || value == null) {
                value = DB.isNullable(col) ? null : 0;
            } else {
                var n = Number(value);
                value = isNaN(n) ? value : n;
            }
        } else if (typeof value === 'string' && (value === 'true' || value === 'false') && DB.typeOf(col).indexOf('bool') !== -1) {
            value = value === 'true';
        }
        var expected = {};
        expected[col] = original;
        try {
            await DB.fetchJson(DB.API + '/table/' + encodeURIComponent(targetTable) + '/row/' + encodeURIComponent(pk), {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ column: col, value: value, expected: expected })
            });
            if (DB.currentTable === targetTable) DB.loadTableData(targetTable);
        } catch (e) {
            var msg = 'Error saving: ' + e.message;
            if (window.GBToasts && window.GBToasts.show) window.GBToasts.show('Database', msg, 'error');
            else if (window.GBModal && window.GBModal.alert) window.GBModal.alert(msg, 'Database');
            if (DB.currentTable === targetTable) DB.loadTableData(targetTable);
        }
    };

    DB.beginCellEdit = function (rowIdx, colName) {
        if (DB.isPK(colName)) return;
        if (!DB.rowKeyReady()) {
            var message = typeof window.gbT === 'function'
                ? window.gbT('db-composite-key-unsupported', 'This table has a composite primary key. Rows are read-only because the editor cannot identify one row safely.')
                : 'This table has a composite primary key. Rows are read-only because the editor cannot identify one row safely.';
            if (window.GBToasts && window.GBToasts.show) window.GBToasts.show('Database', message, 'error');
            return;
        }
        var container = document.getElementById('db-grid-container');
        var td = container.querySelector('td[data-row="' + rowIdx + '"][data-col="' + CSS.escape(colName) + '"]');
        if (!td) return;
        var raw = DB.rows[rowIdx] ? DB.rows[rowIdx][colName] : null;
        DB.editing = true;
        td.classList.add('db-editing');

        var isBool = DB.typeOf(colName).indexOf('bool') !== -1;
        var input;
        if (isBool) {
            input = document.createElement('input');
            input.type = 'checkbox';
            input.checked = !!raw;
            input.className = 'db-inline-check';
        } else {
            input = document.createElement('input');
            input.type = DB.isNumericType(colName) ? 'number' : 'text';
            input.className = 'db-inline-edit';
            input.value = raw == null ? '' : String(raw);
        }
        td.innerHTML = '';
        td.appendChild(input);
        input.focus();
        if (input.select) input.select();

        var finished = false;
        var commit = function (save) {
            if (finished) return;
            finished = true;
            DB.editing = false;
            var newVal = save ? (isBool ? input.checked : input.value) : raw;
            if (save && newVal !== raw) {
                DB.saveCellValue(colName, rowIdx, isBool ? newVal : (newVal == null ? null : String(newVal)));
            } else if (!save) {
                DB.loadTableData(DB.currentTable);
            } else {
                td.innerHTML = DB.formatCell(colName, newVal);
                td.classList.remove('db-editing');
            }
            DB.activeCell = { row: rowIdx, col: colName };
        };
        input.addEventListener('keydown', function (e) {
            e.stopPropagation();
            if (e.key === 'Enter') { e.preventDefault(); commit(true); }
            else if (e.key === 'Escape') { e.preventDefault(); commit(false); }
        });
        input.addEventListener('blur', function () { commit(true); });
    };

    DB.navigate = function (dr, dc) {
        if (!DB.activeCell || DB.currentView !== 'grid' || !DB.rows.length) return;
        // Row numbers and checkboxes precede the data cells in each DOM row.
        var index = DB.columns.findIndex(function (column) { return column.name === DB.activeCell.col; });
        if (index < 0) return;
        var r = Math.max(0, Math.min(DB.rows.length - 1, DB.activeCell.row + dr));
        var c = Math.max(0, Math.min(DB.columns.length - 1, index + dc));
        DB.activeCell = { row: r, colIdx: c, col: DB.columns[c].name };
        DB.highlightActiveCell();
        DB.scrollActiveIntoView();
    };

    DB.bindGrid = function () {
        var container = document.getElementById('db-grid-container');
        container.setAttribute('tabindex', '0');

        container.addEventListener('click', function (e) {
            var target = e.target;
            var act = target.getAttribute && target.getAttribute('data-act');
            if (!act) {
                var btn = target.closest('[data-act]');
                if (btn) { act = btn.getAttribute('data-act'); target = btn; }
            }
            if (act === 'sort') {
                var th = target.closest('.db-th');
                DBApp.sortBy(th.getAttribute('data-col'));
            } else if (act === 'edit') {
                DBApp.openRowEditor(parseInt(target.getAttribute('data-row'), 10));
            } else if (act === 'del') {
                DBApp.deleteRow(parseInt(target.getAttribute('data-row'), 10));
            } else if (act === 'add') {
                DBApp.addNewRow();
            } else {
                var startBtn = target.closest('[data-start]');
                if (startBtn) {
                    var s = startBtn.getAttribute('data-start');
                    if (s === 'new') DBApp.showNewTableModal();
                    else if (s === 'import') DBApp.importCSV();
                    else if (s === 'sql') DBApp.showQueryBuilder();
                    return;
                }
                var card = target.closest('.db-startup-table-card');
                if (card) {
                    DBApp.selectTable(card.getAttribute('data-table'));
                    return;
                }
                var cell = target.closest('td[data-col]');
                if (cell && !cell.classList.contains('db-td-actions')) {
                    DB.activeCell = {
                        row: parseInt(cell.getAttribute('data-row'), 10),
                        col: cell.getAttribute('data-col')
                    };
                    DB.highlightActiveCell();
                }
            }
        });

        container.addEventListener('change', function (e) {
            if (e.target && e.target.type === 'checkbox') {
                var selAll = document.getElementById('db-select-all');
                if (e.target === selAll) {
                    DBApp.toggleSelectAll(selAll);
                } else if (e.target.hasAttribute('data-row')) {
                    DBApp.toggleRowSelect(parseInt(e.target.getAttribute('data-row'), 10), e.target.checked);
                }
            }
        });

        container.addEventListener('dblclick', function (e) {
            var td = e.target.closest('td[data-col]');
            if (!td || DB.isPK(td.getAttribute('data-col'))) return;
            if (td.classList.contains('db-td-actions')) return;
            var colName = td.getAttribute('data-col');
            DB.activeCell = { row: parseInt(td.getAttribute('data-row'), 10), col: colName };
            DB.highlightActiveCell();
            DB.beginCellEdit(DB.activeCell.row, colName);
        });

        container.addEventListener('keydown', function (e) {
            if (DB.editing) return;
            var k = e.key;
            if (k === 'ArrowDown') { e.preventDefault(); DB.navigate(1, 0); }
            else if (k === 'ArrowUp') { e.preventDefault(); DB.navigate(-1, 0); }
            else if (k === 'ArrowRight') { e.preventDefault(); DB.navigate(0, 1); }
            else if (k === 'ArrowLeft') { e.preventDefault(); DB.navigate(0, -1); }
            else if (k === 'Enter' && DB.activeCell) {
                e.preventDefault();
                DB.beginCellEdit(DB.activeCell.row, DB.activeCell.col);
            } else if (k === 'Escape' && DB.activeCell) {
                e.preventDefault();
                DB.activeCell = null;
                DB.highlightActiveCell();
            }
        });

        container.addEventListener('mousedown', function (e) {
            var handle = e.target.closest('[data-act="resize"]');
            if (!handle) return;
            e.preventDefault();
            var col = handle.getAttribute('data-col');
            var startX = e.clientX;
            var startW = DB.widthFor(col);
            var onMove = function (ev) {
                var w = Math.max(60, Math.min(800, startW + (ev.clientX - startX)));
                DB.columnWidths[col] = w;
                var ths = document.querySelectorAll('th[data-col="' + CSS.escape(col) + '"]');
                var tds = document.querySelectorAll('td[data-col="' + CSS.escape(col) + '"]');
                ths.forEach(function (el) { el.style.width = w + 'px'; el.style.minWidth = w + 'px'; });
                tds.forEach(function (el) { el.style.width = w + 'px'; el.style.minWidth = w + 'px'; });
            };
            var onUp = function () {
                document.removeEventListener('mousemove', onMove);
                document.removeEventListener('mouseup', onUp);
                DB.persistWidths();
            };
            document.addEventListener('mousemove', onMove);
            document.addEventListener('mouseup', onUp);
        });
    };
})();
