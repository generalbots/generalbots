/* #4726 — cash-flow CSV import UI, validation and persisted import view. */
(function (app) {
'use strict';

function detectDelimiter(line) {
    let best = ',';
    let bestCount = -1;
    [',', ';', '\t'].forEach(candidate => {
        let count = 0;
        let quoted = false;
        for (let i = 0; i < line.length; i += 1) {
            const ch = line[i];
            if (ch === '"') quoted = !quoted;
            else if (!quoted && ch === candidate) count += 1;
        }
        if (count > bestCount) { best = candidate; bestCount = count; }
    });
    return best;
}

function splitRecords(text, delimiter) {
    const records = [];
    let row = [];
    let cell = '';
    let quoted = false;
    for (let i = 0; i < text.length; i += 1) {
        const ch = text[i];
        if (quoted) {
            if (ch === '"' && text[i + 1] === '"') { cell += '"'; i += 1; }
            else if (ch === '"') quoted = false;
            else cell += ch;
        } else if (ch === '"') {
            quoted = true;
        } else if (ch === delimiter) {
            row.push(cell.trim());
            cell = '';
        } else if (ch === '\n' || ch === '\r') {
            if (ch === '\r' && text[i + 1] === '\n') i += 1;
            row.push(cell.trim());
            if (row.some(value => value !== '')) records.push(row);
            row = [];
            cell = '';
        } else {
            cell += ch;
        }
    }
    row.push(cell.trim());
    if (row.some(value => value !== '')) records.push(row);
    return records;
}

function normalizeHeader(value) {
    return String(value || '')
        .replace(/^\uFEFF/, '')
        .trim()
        .toLowerCase()
        .normalize('NFD')
        .replace(/[\u0300-\u036f]/g, '');
}

function firstHeader(headers, aliases) {
    for (let i = 0; i < aliases.length; i += 1) {
        const idx = headers.indexOf(aliases[i]);
        if (idx !== -1) return idx;
    }
    return -1;
}

function parseCsvText(raw) {
    const text = String(raw || '').replace(/^\uFEFF/, '');
    const firstLine = text.split(/\r?\n/).find(line => line.trim() !== '') || '';
    const delimiter = detectDelimiter(firstLine);
    const records = splitRecords(text, delimiter);
    if (records.length < 2) return { rows: [], error: 'empty' };
    const headers = records[0].map(normalizeHeader);
    const dateIdx = firstHeader(headers, ['date', 'data', 'vencimento']);
    const amountIdx = firstHeader(headers, ['amount', 'valor']);
    if (dateIdx === -1 || amountIdx === -1) return { rows: [], error: 'columns' };
    const descriptionIdx = firstHeader(headers, ['description', 'descricao', 'historico', 'lancamento']);
    const typeIdx = firstHeader(headers, ['type', 'tipo']);
    const categoryIdx = firstHeader(headers, ['category', 'categoria']);
    const cell = (row, idx) => (idx === -1 || idx >= row.length ? '' : String(row[idx] || '').trim());
    const rows = [];
    for (let i = 1; i < records.length; i += 1) {
        const row = records[i];
        const date = cell(row, dateIdx);
        const amount = cell(row, amountIdx);
        if (!date || !amount) continue;
        const parsed = { date, description: cell(row, descriptionIdx), amount, type: cell(row, typeIdx) };
        const category = cell(row, categoryIdx);
        if (category) parsed.category = category;
        rows.push(parsed);
    }
    if (!rows.length) return { rows: [], error: 'empty' };
    return { rows, error: '' };
}

Object.assign(app, {
    parseCsvText(text) {
        return parseCsvText(text);
    },

    bindCsvImport() {
        if (this._csvImportBound) return;
        const input = document.getElementById('bankingCsvFile');
        if (!input) return;
        this._csvImportBound = true;
        input.addEventListener('change', () => {
            const file = input.files && input.files[0];
            if (!file) return;
            this.importCashflowFile(file).finally(() => {
                try { input.value = ''; } catch (e) { /* input reset unavailable */ }
            });
        });
    },

    setImportStatus(message, kind) {
        const node = document.getElementById('banking-import-status');
        if (!node) return;
        node.textContent = message || '';
        if (kind) node.setAttribute('data-kind', kind);
        else node.removeAttribute('data-kind');
    },

    async importCashflowFile(file) {
        if (this.state.csvImporting) return;
        this.state.csvImporting = true;
        this.setImportStatus(this.syncT('banking-mvp-import-reading', 'Reading CSV file…'), '');
        try {
            const text = await file.text();
            const parsed = parseCsvText(text);
            if (parsed.error === 'columns') {
                throw { key: 'banking-mvp-import-missing-columns', fallback: 'The CSV needs date and amount columns.' };
            }
            if (parsed.error === 'empty' || !parsed.rows.length) {
                throw { key: 'banking-mvp-import-no-rows', fallback: 'The CSV has no valid data rows.' };
            }
            this.setImportStatus(this.syncT('banking-mvp-import-running', 'Importing cash-flow rows…'), '');
            const result = await this.api('/api/banking/imports/cashflow', {
                method: 'POST',
                body: JSON.stringify({ rows: parsed.rows })
            });
            const imported = Number(result && result.imported || 0);
            const skipped = Number(result && result.skipped_invalid || 0);
            const period = result && result.period ? String(result.period) : '';
            let message = this.syncT('banking-mvp-import-success', 'Imported {imported} rows for {period}.', {
                imported: String(imported), period: period
            });
            if (skipped > 0) {
                message += ' ' + this.syncT('banking-mvp-import-skipped', '{count} invalid rows were skipped.', { count: String(skipped) });
            }
            this.setImportStatus(message, skipped > 0 ? 'warning' : 'success');
            this.toast(message);
            await this.loadCashflowImports();
        } catch (e) {
            const message = e && e.key
                ? this.syncT(e.key, e.fallback || '')
                : this.errorText(e, 'banking-mvp-import-failed', 'Import failed: {reason}', {
                    reason: e && (e.reason || e.message) ? String(e.reason || e.message) : ''
                });
            this.setImportStatus(message, 'error');
            this.toast(message);
        } finally {
            this.state.csvImporting = false;
        }
    },

    async loadCashflowImports() {
        if (typeof this.api !== 'function') return;
        try {
            const data = await this.api('/api/banking/diagnosis');
            this.state.cashflow = data && Array.isArray(data.detail) ? data.detail : [];
            this.state.cashflowSummary = data && data.summary ? data.summary : null;
            this.state.cashflowError = null;
        } catch (e) {
            this.state.cashflow = [];
            this.state.cashflowSummary = null;
            this.state.cashflowError = this.errorText(e, 'banking-mvp-cashflow-load-failed', 'Failed to load imported cash flow');
        }
        this.renderCashflowImports();
    },

    renderCashflowImports() {
        const body = document.getElementById('cashflow-body');
        const summary = document.getElementById('cashflow-summary');
        if (!body) return;
        const rows = this.state.cashflow || [];
        if (this.state.cashflowError) {
            if (summary) summary.textContent = '';
            body.innerHTML = '<tr><td colspan="5" class="loading-row">' + this.esc(this.state.cashflowError) + '</td></tr>';
            return;
        }
        if (summary) {
            const net = this.state.cashflowSummary && this.state.cashflowSummary.net !== undefined
                ? this.state.cashflowSummary.net : 0;
            summary.textContent = rows.length
                ? this.syncT('banking-mvp-cashflow-summary', '{count} entries · net {net}', {
                    count: String(rows.length), net: this.fmtBRL(net)
                })
                : '';
        }
        if (!rows.length) {
            body.innerHTML = '<tr><td colspan="5" class="loading-row">' + this.esc(this.syncT('banking-mvp-cashflow-empty', 'No cash-flow rows imported yet.')) + '</td></tr>';
            return;
        }
        const yes = this.syncT('banking-mvp-yes', 'Yes');
        const no = this.syncT('banking-mvp-no', 'No');
        body.innerHTML = rows.map(row => `
            <tr>
                <td>${this.esc(row.date || '-')}</td>
                <td>${this.esc(row.description || '-')}</td>
                <td style="font-weight:600;color:${Number(row.amount) < 0 ? 'var(--id-danger-icon)' : 'var(--id-success)'}">${this.fmtBRL(row.amount)}</td>
                <td>${this.esc(row.category || '-')}</td>
                <td><span class="badge ${row.reconciled ? 'matched' : 'pending'}">${this.esc(row.reconciled ? yes : no)}</span></td>
            </tr>
        `).join('');
    }
});
})(window.BankingApp);
