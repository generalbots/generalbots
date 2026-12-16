(function () {
    'use strict';

    var DB = window.DB;

    var DBApp = window.DBApp = {};

    DBApp = Object.assign(DBApp, {
        refreshSchema: DB.loadSchema,

        filterTables: function (q) {
            var filtered = DB.tables.filter(function (t) {
                return t.name.toLowerCase().includes(q.toLowerCase());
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
            var msg = 'Delete ' + DB.selected.size + ' selected row(s)?';
            if (window.GBModal && window.GBModal.confirm) {
                window.GBModal.confirm(msg, 'Confirm', function () {
                    DB.deleteRows(Array.from(DB.selected));
                });
                return;
            }
        },

        editCell: function (col, row) {
            DB.activeCell = { row: row, colIdx: 0, col: col };
            DB.beginCellEdit(row, col);
        },

        editRow: DB.beginCellEdit,

        openRowEditor: function (row) {
            var modal = document.getElementById('db-cell-edit-modal');
            var body = document.getElementById('db-row-edit-body');
            if (!modal || !body) { DB.beginCellEdit(row, DB.columns[0].name); return; }
            var rowData = DB.rows[row];
            var html = DB.columns.map(function (col) {
                var val = rowData ? rowData[col.name] : null;
                var isBool = DB.typeOf(col.name).indexOf('bool') !== -1;
                var disabled = DB.isPK(col.name) ? ' disabled' : '';
                var input;
                if (isBool) {
                    input = '<input type="checkbox" class="db-input db-bool-input"' + (val ? ' checked' : '') + disabled + '>';
                } else if (DB.isNumericType(col.name)) {
                    input = '<input type="number" class="db-input" value="' + DB.sanitize(val == null ? '' : val) + '"' + disabled + '>';
                } else {
                    input = '<input type="text" class="db-input" value="' + DB.sanitize(val == null ? '' : String(val)) + '"' + disabled + '>';
                }
                return '<div class="db-form-group"><label>' + DB.sanitize(col.name)
                    + (DB.isPK(col.name) ? ' <span class="db-pk-badge">PK</span>' : '')
                    + '</label>' + input + '</div>';
            }).join('');
            body.innerHTML = html;
            modal.style.display = 'flex';
            modal.setAttribute('data-row', row);
        },

        hideCellEdit: function () {
            document.getElementById('db-cell-edit-modal').style.display = 'none';
        },

        saveRowEdit: async function () {
            var modal = document.getElementById('db-cell-edit-modal');
            var row = parseInt(modal.getAttribute('data-row'), 10);
            if (isNaN(row) || !DB.rows[row]) return;
            var groups = modal.querySelectorAll('#db-row-edit-body .db-form-group');
            for (var i = 0; i < groups.length; i++) {
                var col = DB.columns[i];
                if (DB.isPK(col.name)) continue;
                var input = groups[i].querySelector('input');
                var value;
                if (input.type === 'checkbox') {
                    value = input.checked;
                } else if (DB.isNumericType(col.name)) {
                    var raw = input.value.trim();
                    if (raw === '') value = DB.isNullable(col.name) ? null : 0;
                    else {
                        var n = Number(raw);
                        value = isNaN(n) ? raw : n;
                    }
                } else {
                    value = input.value;
                }
                await DB.saveCellValue(col.name, row, value);
            }
            modal.style.display = 'none';
            DB.loadTableData(DB.currentTable);
        },

        deleteRow: function (row) {
            if (window.GBModal && window.GBModal.confirm) {
                window.GBModal.confirm('Delete this row?', 'Confirm', function () {
                    DB.deleteRows([row]);
                });
                return;
            }
        },

        addNewRow: function () {
            if (!DB.currentTable) return;
            var body = document.getElementById('db-row-edit-body');
            var html = DB.columns.map(function (col) {
                var isBool = DB.typeOf(col.name).indexOf('bool') !== -1;
                if (DB.isPK(col.name) || col.default_value) {
                    return '<div class="db-form-group"><label>' + DB.sanitize(col.name)
                        + (DB.isPK(col.name) ? ' <span class="db-pk-badge">PK</span>' : ' <span class="db-default-hint">auto</span>')
                        + '</label><input type="text" class="db-input" disabled value="(auto)"></div>';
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
                if (window.GBModal && window.GBModal.alert) window.GBModal.alert('No editable fields', 'Database');
                else if (window.GBToasts && window.GBToasts.show) window.GBToasts.show('Database', 'No editable fields', 'error');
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
                var msg = 'Error creating row: ' + e.message;
                if (window.GBToasts && window.GBToasts.show) window.GBToasts.show('Database', msg, 'error');
                else if (window.GBModal && window.GBModal.alert) window.GBModal.alert(msg, 'Database');
            }
        },

        showQueryBuilder: function () {
            document.getElementById('db-sql-console').style.display = 'flex';
            document.getElementById('db-sql-input').focus();
        },

        hideQueryBuilder: function () {
            document.getElementById('db-sql-console').style.display = 'none';
        },

        executeQuery: async function () {
            var sql = document.getElementById('db-sql-input').value.trim();
            if (!sql) return;
            var result = document.getElementById('db-sql-result');
            result.setAttribute('aria-busy', 'true');
            result.innerHTML = '<div class="db-loading" role="status">Executing...</div>';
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
                            html += '<td>' + (v === null ? '<span class="db-null">NULL</span>' : DB.sanitize(String(v))) + '</td>';
                        });
                        html += '</tr>';
                    });
                    html += '</tbody></table>';
                    result.innerHTML = '<div class="db-success" role="status">' + (typeof window.gbT === "function" ? window.gbT("database-query-returned", "Query returned") : "Query returned") + ' ' + data.rows.length + ' row(s).</div>' + html;
                } else if (data.error) {
                    result.innerHTML = '<div class="db-error" role="alert">' + DB.sanitize(data.error) + '</div>';
                } else {
                    result.innerHTML = '<div class="db-success" role="status">Query executed successfully</div>';
                }
            } catch (e) {
                result.innerHTML = '<div class="db-error" role="alert">' + DB.sanitize(e.message) + '</div>';
            } finally {
                result.setAttribute('aria-busy', 'false');
            }
        },

        explainQuery: function () {
            var sql = document.getElementById('db-sql-input').value.trim();
            if (!sql) return;
            document.getElementById('db-sql-input').value = 'EXPLAIN ANALYZE ' + sql;
            DBApp.executeQuery();
        },

        exportTableCSV: async function () {
            var table = DB.currentTable;
            if (!table) return;
            try {
                var resp = await fetch(DB.API + '/table/' + encodeURIComponent(table) + '/export?format=csv');
                if (!resp.ok) throw new Error('HTTP ' + resp.status);
                var blob = await resp.blob();
                var url = URL.createObjectURL(blob);
                var a = document.createElement('a');
                a.href = url;
                a.download = table + '.csv';
                document.body.appendChild(a);
                a.click();
                a.remove();
                URL.revokeObjectURL(url);
            } catch (e) {
                var msg = 'Error exporting CSV: ' + e.message;
                if (window.GBToasts && window.GBToasts.show) window.GBToasts.show('Database', msg, 'error');
                else if (window.GBModal && window.GBModal.alert) window.GBModal.alert(msg, 'Database');
            }
        },

        importCSV: function () {
            if (!DB.currentTable) return;
            if (DB.importJob && DB.importJob.running) {
                document.getElementById('db-import-modal').style.display = 'flex';
                return;
            }
            if (!DB.importJob || DB.importJob.completed) {
                DB.importJob = { table: String(DB.currentTable), canceled: false, completed: false, running: false, accepted: 0, failed: 0, uncertain: 0, pending: 0, total: 0, rows: null };
            } else if (DB.importJob.table !== String(DB.currentTable)) {
                DB.importJob = { table: String(DB.currentTable), canceled: false, completed: false, running: false, accepted: 0, failed: 0, uncertain: 0, pending: 0, total: 0, rows: null };
            } else {
                DB.importJob.canceled = false;
            }
            var status = document.getElementById('db-import-status');
            if (status) status.textContent = '';
            var runButton = document.querySelector('.db-import-run');
            if (runButton) { runButton.disabled = false; runButton.textContent = window.gbT('database-import-start','Import'); }
            document.getElementById('db-import-modal').style.display = 'flex';
        },

        hideImportModal: function () {
            if (DB.importJob && !DB.importJob.completed) DB.importJob.canceled = true;
            document.getElementById('db-import-modal').style.display = 'none';
        },

        processImport: async function () {
            var file = document.getElementById('db-import-file').files[0];
            var job = DB.importJob;
            if (!file || !job || !job.table || job.canceled || job.running) return;
            job.running = true;
            var runButton = document.querySelector('.db-import-run');
            if (runButton) runButton.disabled = true;
            var status = document.getElementById('db-import-status');
            var fileKey = [file.name, file.size, file.lastModified].join(':');
            if (job.fileKey && job.fileKey !== fileKey) {
                job.accepted = 0;
                job.failed = 0;
                job.uncertain = 0;
                job.pending = 0;
                job.total = 0;
                job.rows = null;
                job.completed = false;
                job.canceled = false;
            }
            job.fileKey = fileKey;
            if (status) status.textContent = window.gbT('database-import-preparing','Preparing {file} for {table}…',{file:file.name,table:job.table});

            var updateProgress = function () {
                if (!status) return;
                var pending = job.rows ? job.rows.filter(function (item) { return item.state === 'pending' || item.state === 'failed'; }).length : job.pending;
                job.pending = pending;
                var text = window.gbT('database-import-summary','Import {file} into {table}: {accepted} accepted, {failed} failed, {pending} pending',{file:file.name,table:job.table,accepted:job.accepted,failed:job.failed,pending:job.pending});
                if (job.uncertain) text += ', ' + job.uncertain + ' with unknown outcome';
                status.textContent = text + '.';
            };
            var parseCsv = function (source) {
                var text = String(source || '').replace(/^\uFEFF/, '');
                var records = [], row = [], cell = '', quoted = false, afterQuote = false;
                for (var i = 0; i < text.length; i++) {
                    var ch = text[i];
                    if (quoted) {
                        if (ch === '"') {
                            if (text[i + 1] === '"') { cell += '"'; i += 1; }
                            else { quoted = false; afterQuote = true; }
                        } else cell += ch;
                    } else if (ch === '"' && cell === '') {
                        quoted = true;
                    } else if (ch === ',') {
                        if (afterQuote) afterQuote = false;
                        row.push(cell); cell = '';
                    } else if (ch === '\r' || ch === '\n') {
                        if (afterQuote) afterQuote = false;
                        if (ch === '\r' && text[i + 1] === '\n') i += 1;
                        row.push(cell); cell = '';
                        if (row.some(function (value) { return value !== ''; })) records.push(row);
                        row = [];
                    } else {
                        if (afterQuote && /\S/.test(ch)) throw new Error('Unexpected content after a quoted CSV field at character ' + i + '.');
                        cell += ch;
                    }
                }
                if (quoted) throw new Error('The CSV contains an unclosed quoted field.');
                if (cell !== '' || row.length) {
                    row.push(cell);
                    if (row.some(function (value) { return value !== ''; })) records.push(row);
                }
                return records;
            };
            var prepareRows = function (source) {
                var records = parseCsv(source);
                if (!records.length) throw new Error('The CSV is empty.');
                var headers = records[0].map(function (header) { return header; });
                var seen = {};
                headers.forEach(function (header) {
                    var key = String(header || '').trim();
                    if (!key) throw new Error('The CSV contains an empty header.');
                    if (seen[key]) throw new Error('The CSV contains duplicate header: ' + key + '.');
                    seen[key] = true;
                });
                var known = {};
                (DB.columns || []).forEach(function (column) { known[column.name] = true; });
                var unknown = headers.filter(function (header) { return Object.keys(known).length && !known[header]; });
                if (unknown.length) throw new Error('Unknown CSV column: ' + unknown[0] + '.');
                if (records.length === 1) return { headers: headers, rows: [] };
                return {
                    headers: headers,
                    rows: records.slice(1).map(function (values, rowIndex) {
                        if (values.length !== headers.length) {
                            throw new Error('CSV row ' + (rowIndex + 2) + ' has ' + values.length + ' columns; expected ' + headers.length + '.');
                        }
                        var row = {};
                        headers.forEach(function (header, idx) { row[header] = values[idx]; });
                        return { index: rowIndex, row: row, state: 'pending', error: '' };
                    })
                };
            };
            var reader = new FileReader();
            reader.onload = async function (e) {
                var isCurrentJob = function () { return DB.importJob === job; };
                try {
                    if (!job.rows) {
                        var prepared = prepareRows(e.target.result);
                        job.rows = prepared.rows;
                        job.total = job.rows.length;
                        job.accepted = 0;
                        job.failed = 0;
                        job.uncertain = 0;
                        job.pending = job.total;
                        if (!job.total) throw new Error('The CSV has no data rows.');
                    }
                    job.rows.forEach(function (item) {
                        if (item.state === 'failed') item.state = 'pending';
                    });
                    job.failed = 0;
                    job.pending = job.rows.filter(function (item) { return item.state === 'pending'; }).length;
                    updateProgress();
                    for (var i = 0; i < job.rows.length; i++) {
                        if (job.canceled || !isCurrentJob()) break;
                        var item = job.rows[i];
                        if (item.state !== 'pending') continue;
                        try {
                            await DB.fetchJson(DB.API + '/table/' + encodeURIComponent(job.table) + '/row', {
                                method: 'POST',
                                headers: { 'Content-Type': 'application/json' },
                                body: JSON.stringify(item.row)
                            });
                            item.state = 'accepted';
                            item.error = '';
                            job.accepted += 1;
                            job.pending -= 1;
                            updateProgress();
                        } catch (error) {
                            item.error = error.message || window.gbT('database-import-failed','Import failed');
                            if (/^HTTP\s|status\s*4\d\d|status\s*5\d\d/i.test(item.error)) {
                                item.state = 'failed';
                                job.failed += 1;
                            } else {
                                item.state = 'uncertain';
                                job.uncertain += 1;
                            }
                            updateProgress();
                            break;
                        }
                    }
                    if (!isCurrentJob()) return;
                    if (job.canceled) {
                        if (status) status.textContent = window.gbT('database-import-canceled','Import canceled: {accepted} accepted, {pending} pending in {table}.',{accepted:job.accepted,pending:job.pending,table:job.table});
                        return;
                    }
                    if (job.uncertain) {
                        if (status) status.textContent += ' Reconcile the unknown outcome before retrying.';
                        return;
                    }
                    if (job.pending || job.failed) {
                        if (runButton) runButton.textContent = window.gbT('database-import-retry','Retry remaining');
                        if (status) status.textContent += ' Correct the failed row or retry the remaining rows.';
                        return;
                    }
                    job.completed = true;
                    if (status) status.textContent = window.gbT('database-import-done-rows','Imported {count} rows into {table}.',{count:job.accepted,table:job.table});
                    DBApp.hideImportModal();
                    if (DB.currentTable === job.table) DB.loadTableData(job.table);
                } catch (error) {
                    if (isCurrentJob()) {
                        if (status) status.textContent = window.gbT('database-import-validation-stopped','Import validation stopped before writing: {error}',{error:error.message});
                        if (runButton) runButton.disabled = false;
                    }
                    return;
                } finally {
                    job.running = false;
                    if (runButton) runButton.disabled = false;
                }
            };
            reader.onerror = function () {
                job.running = false;
                if (DB.importJob !== job) return;
                if (runButton) runButton.disabled = false;
                if (status) status.textContent = window.gbT('database-import-csv-read-failed','Could not read the CSV file.');
            };
            reader.readAsText(file);
        },

        showNewTableModal: function () {
            document.getElementById('db-new-table-modal').style.display = 'flex';
        },

        hideNewTableModal: function () {
            document.getElementById('db-new-table-modal').style.display = 'none';
        },

        addColumnRow: function () {
            var container = document.getElementById('new-table-columns');
            var row = document.createElement('div');
            row.className = 'db-column-row';
            row.innerHTML = '<input type="text" placeholder="column_name" data-gb-field="Column Name" class="db-input">'
                + '<select class="db-select" data-gb-field="Column Type"><option>VARCHAR(255)</option><option>TEXT</option><option>INTEGER</option>'
                + '<option>BIGINT</option><option>DECIMAL</option><option>BOOLEAN</option>'
                + '<option>DATE</option><option>TIMESTAMPTZ</option><option>JSONB</option></select>'
                + '<label class="db-checkbox"><input type="checkbox"> PK</label>'
                + '<label class="db-checkbox"><input type="checkbox" checked> NOT NULL</label>'
                + '<button class="db-btn-icon" onclick="this.closest(\'.db-column-row\').remove()">&#10005;</button>';
            container.appendChild(row);
        },

        createTable: async function () {
            var name = document.getElementById('new-table-name').value.trim();
            if (!name) return;
            var colRows = document.querySelectorAll('#new-table-columns .db-column-row');
            var cols = [];
            colRows.forEach(function (row) {
                var inputs = row.querySelectorAll('input');
                var sel = row.querySelector('select');
                var colName = inputs[0].value.trim();
                var colType = sel.value;
                var pk = inputs[1] && inputs[1].checked;
                var nn = inputs[2] && inputs[2].checked;
                if (colName) cols.push({ name: colName, data_type: colType, primary_key: pk, not_null: nn, nullable: !nn });
            });
            if (!cols.length) return;
            try {
                await DB.fetchJson(DB.API + '/table', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ name: name, columns: cols })
                });
                DBApp.hideNewTableModal();
                DB.loadSchema();
            } catch (e) {
                var msg = 'Error creating table: ' + e.message;
                if (window.GBToasts && window.GBToasts.show) window.GBToasts.show('Database', msg, 'error');
                else if (window.GBModal && window.GBModal.alert) window.GBModal.alert(msg, 'Database');
            }
        }
    });
})();
