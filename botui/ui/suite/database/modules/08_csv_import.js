(function () {
    'use strict';

    var DB = window.DB;
    var DBApp = window.DBApp = window.DBApp || {};

    function parseCsv(source) {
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
                if (afterQuote && /\S/.test(ch)) {
                    throw new Error(DB.t('database-import-csv-after-quote', 'Unexpected content after a quoted CSV field at character {position}.', { position: i }));
                }
                cell += ch;
            }
        }
        if (quoted) throw new Error(DB.t('database-import-csv-unclosed', 'The CSV contains an unclosed quoted field.'));
        if (cell !== '' || row.length) {
            row.push(cell);
            if (row.some(function (value) { return value !== ''; })) records.push(row);
        }
        return records;
    }

    function prepareRows(source) {
        var records = parseCsv(source);
        if (!records.length) throw new Error(DB.t('database-import-csv-empty', 'The CSV is empty.'));
        var headers = records[0].map(function (header) { return header; });
        var seen = {};
        headers.forEach(function (header) {
            var key = String(header || '').trim();
            if (!key) throw new Error(DB.t('database-import-csv-empty-header', 'The CSV contains an empty header.'));
            if (seen[key]) throw new Error(DB.t('database-import-csv-duplicate-header', 'The CSV contains duplicate header: {header}.', { header: key }));
            seen[key] = true;
        });
        var known = {};
        (DB.columns || []).forEach(function (column) { known[column.name] = true; });
        var unknown = headers.filter(function (header) { return Object.keys(known).length && !known[header]; });
        if (unknown.length) throw new Error(DB.t('database-import-csv-unknown-column', 'Unknown CSV column: {column}.', { column: unknown[0] }));
        if (records.length === 1) return { headers: headers, rows: [] };
        return {
            headers: headers,
            rows: records.slice(1).map(function (values, rowIndex) {
                if (values.length !== headers.length) {
                    throw new Error(DB.t('database-import-csv-row-columns', 'CSV row {row} has {actual} columns; expected {expected}.', {
                        row: rowIndex + 2,
                        actual: values.length,
                        expected: headers.length
                    }));
                }
                var row = {};
                headers.forEach(function (header, idx) { row[header] = values[idx]; });
                return { index: rowIndex, row: row, state: 'pending', error: '' };
            })
        };
    }

    Object.assign(DBApp, {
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
                DB.toast(DB.t('db-error-export-csv', 'Error exporting CSV: {error}', { error: e.message }));
            }
        },

        importCSV: function () {
            if (!DB.currentTable) return;
            var modal = document.getElementById('db-import-modal');
            if (DB.importJob && DB.importJob.running) {
                if (modal) modal.style.display = 'flex';
                return;
            }
            var fileInput = document.getElementById('db-import-file');
            var startsFreshJob = !DB.importJob || DB.importJob.completed ||
                DB.importJob.table !== String(DB.currentTable);
            if (startsFreshJob && fileInput) fileInput.value = '';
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
            if (runButton) {
                runButton.disabled = false;
                runButton.textContent = DB.t('database-import-start', 'Import');
            }
            if (modal) modal.style.display = 'flex';
        },

        hideImportModal: function () {
            if (DB.importJob && !DB.importJob.completed) DB.importJob.canceled = true;
            var modal = document.getElementById('db-import-modal');
            if (modal) modal.style.display = 'none';
        },

        processImport: async function () {
            var fileInput = document.getElementById('db-import-file');
            var file = fileInput && fileInput.files ? fileInput.files[0] : null;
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
            if (status) status.textContent = DB.t('database-import-preparing', 'Preparing {file} for {table}…', { file: file.name, table: job.table });

            var updateProgress = function () {
                if (!status) return;
                var pending = job.rows ? job.rows.filter(function (item) { return item.state === 'pending' || item.state === 'failed'; }).length : job.pending;
                job.pending = pending;
                var text = DB.t('database-import-summary', 'Import {file} into {table}: {accepted} accepted, {failed} failed, {pending} pending', {
                    file: file.name,
                    table: job.table,
                    accepted: job.accepted,
                    failed: job.failed,
                    pending: job.pending
                });
                if (job.uncertain) {
                    text += ', ' + DB.t('database-import-unknown-outcome', '{count} with unknown outcome', { count: job.uncertain });
                }
                status.textContent = text + '.';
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
                        if (!job.total) throw new Error(DB.t('database-import-csv-no-rows', 'The CSV has no data rows.'));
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
                            item.error = error.message || DB.t('database-import-failed', 'Import failed');
                            var httpFailure = typeof error.status === 'number' && error.status >= 400 && error.status < 600;
                            if (httpFailure) {
                                item.state = 'failed';
                                job.failed += 1;
                                if (error.status === 401 || error.status === 403) {
                                    item.error = DB.t('db-readonly-hint', 'Reads run in a read-only transaction. Row edits, imports and schema changes require an administrator.');
                                }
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
                        if (status) status.textContent = DB.t('database-import-canceled', 'Import canceled: {accepted} accepted, {pending} pending in {table}.', { accepted: job.accepted, pending: job.pending, table: job.table });
                        return;
                    }
                    if (job.uncertain) {
                        if (status) status.textContent += ' ' + DB.t('database-import-reconcile', 'Reconcile the unknown outcome before retrying.');
                        return;
                    }
                    if (job.pending || job.failed) {
                        if (runButton) runButton.textContent = DB.t('database-import-retry', 'Retry remaining');
                        if (status) status.textContent += ' ' + DB.t('database-import-retry-hint', 'Correct the failed row or retry the remaining rows.');
                        return;
                    }
                    job.completed = true;
                    if (status) status.textContent = DB.t('database-import-done-rows', 'Imported {count} rows into {table}.', { count: job.accepted, table: job.table });
                    DBApp.hideImportModal();
                    if (DB.currentTable === job.table) DB.loadTableData(job.table);
                } catch (error) {
                    if (isCurrentJob()) {
                        if (status) status.textContent = DB.t('database-import-validation-stopped', 'Import validation stopped before writing: {error}', { error: error.message });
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
                if (status) status.textContent = DB.t('database-import-csv-read-failed', 'Could not read the CSV file.');
            };
            reader.readAsText(file);
        }
    });
})();
