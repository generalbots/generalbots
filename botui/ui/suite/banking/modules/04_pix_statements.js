
(function (app) {
'use strict';

function t(key, fallback) {
    return typeof window.gbT === 'function' ? window.gbT(key, fallback) : fallback;
}

function statementCell(column, label, value) {
    const cell = document.createElement('td');
    cell.setAttribute('headers', 'statement-head-' + column);
    cell.setAttribute('role', 'cell');
    const mobileLabel = document.createElement('span');
    mobileLabel.className = 'banking-statement-label';
    mobileLabel.setAttribute('aria-hidden', 'true');
    mobileLabel.textContent = label;
    cell.append(mobileLabel, value);
    return cell;
}

function statementListStatus(message) {
    const status = document.getElementById('bankingStatementListStatus');
    if (status) status.textContent = message;
}

Object.assign(app, {
    async loadPix() {
        try { this.state.pix = await this.api('/api/banking/pix'); this.renderPix(); }
        catch (e) {
            const b = document.getElementById('pix-body');
            if (b) b.innerHTML = '<tr><td colspan="7" class="loading-row">Failed to load PIX</td></tr>';
        }
    },

    renderPix() {
        const b = document.getElementById('pix-body');
        if (!b) return;
        if (!this.state.pix.length) { b.innerHTML = '<tr><td colspan="7" class="loading-row">No PIX transactions.</td></tr>'; return; }
        b.innerHTML = this.state.pix.map(t => `
            <tr>
                <td>${this.esc(this.fmtDate(t.created_at))}</td>
                <td><span class="badge ${t.direction==='in'?'matched':'pending'}">${t.direction==='in'?'Received':'Sent'}</span></td>
                <td>${this.esc(t.counterparty || t.key_value)}</td>
                <td>${this.esc(t.key_type)}</td>
                <td>${this.fmtBRL(parseFloat(t.amount)||0)}</td>
                <td><span class="badge ${t.status==='completed'?'matched':'unmatched'}">${this.esc(t.status||'completed')}</span></td>
                <td>${this.esc(t.end_to_end_id || '-')}</td>
            </tr>
        `).join('');
    },

    showPixTransfer() {
        this.state.transferDirection = 'out';
        const title = document.getElementById('bankingTransferTitle');
        if (title) title.textContent = 'New PIX transfer';
        this.openModal('bankingTransferModal');
    },

    showPixReceive() {
        this.state.transferDirection = 'in';
        const title = document.getElementById('bankingTransferTitle');
        if (title) title.textContent = 'Receive via PIX';
        this.openModal('bankingTransferModal');
    },

    confirmTransfer() {
        const keyType = document.getElementById('transferKeyType').value;
        const key = document.getElementById('transferKey').value.trim();
        const amount = document.getElementById('transferAmount').value;
        const description = document.getElementById('transferDescription').value.trim();
        if (!key) { this.toast('Recipient key is required'); return; }
        if (!amount || parseFloat(amount) <= 0) { this.toast('Amount must be positive'); return; }
        const payload = { key_type: keyType, key_value: key, amount: amount, description: description };
        const url = this.state.transferDirection === 'in' ? '/api/banking/pix/receive' : '/api/banking/pix/transfer';
        fetch(url, {
            method: 'POST',
            headers: this.authHeaders({ 'Content-Type': 'application/json' }),
            body: JSON.stringify(payload)
        })
        .then(r => { if (!r.ok) throw new Error('HTTP ' + r.status); return r.json(); })
        .then(() => { this.closeTransferModal(); this.toast('PIX ' + (this.state.transferDirection === 'in' ? 'received' : 'sent')); this.loadPix(); this.loadStats(); })
        .catch(err => this.toast('Failed: ' + err.message));
    },

    closeTransferModal() { this.closeModal('bankingTransferModal'); },

    async exportPixHistory() {
        try {
            const res = await fetch('/api/banking/pix/export', { headers: this.authHeaders() });
            if (!res.ok) throw new Error('HTTP ' + res.status);
            const blob = await res.blob();
            const url = URL.createObjectURL(blob);
            const a = document.createElement('a');
            a.href = url;
            a.download = 'pix-history.csv';
            document.body.appendChild(a); a.click(); a.remove();
            URL.revokeObjectURL(url);
        } catch (e) { this.toast('Export failed: ' + e.message); }
    },

    async loadStatements(successMessage = '') {
        const load = Symbol();
        this.statementListRequest = load;
        statementListStatus(t('xrm-loading', 'Loading…'));
        try {
            const statements = await this.api('/api/banking/statements');
            if (this.statementListRequest !== load) return;
            this.state.statements = statements;
            this.renderStatements();
            statementListStatus(successMessage || (this.state.statements.length ? ''
                : t('banking-statement-empty', 'No statements generated.')));
        } catch {
            if (this.statementListRequest !== load) return;
            this.state.statements = [];
            this.renderStatements();
            statementListStatus(t('banking-statement-load-failed', 'Could not load statements. Reopen Statements to retry.'));
        }
    },

    renderStatements() {
        const body = document.getElementById('statements-body');
        const table = document.getElementById('bankingStatementTable');
        if (!body || !table) return;
        const rows = document.createDocumentFragment();
        for (const statement of this.state.statements) {
            const row = document.createElement('tr');
            row.setAttribute('role', 'row');
            const type = statement.kind === 'reconciled'
                ? t('banking-statement-reconciled', 'Reconciled history')
                : t('banking-statement-legacy-snapshot', 'Legacy balance snapshot');
            const amount = value => statement.currency ? value + ' ' + statement.currency : value;
            const download = document.createElement('button');
            download.type = 'button';
            download.className = 'btn-secondary';
            download.textContent = t('action-download', 'Download');
            download.addEventListener('click', () => this.downloadStatement(statement.id));
            row.append(
                statementCell('period', t('banking-statement-period', 'Statement period'), statement.period),
                statementCell('account', t('banking-statement-account', 'Account'), statement.account_label),
                statementCell('opening', t('banking-statement-opening', 'Opening balance'), amount(statement.opening)),
                statementCell('closing', t('banking-statement-closing', 'Closing balance'), amount(statement.closing)),
                statementCell('generated', t('banking-statement-generated', 'Generated'), this.fmtDate(statement.generated_at)),
                statementCell('type', t('banking-statement-type', 'Type'), type),
                statementCell('file', t('banking-statement-file', 'File'), download)
            );
            rows.appendChild(row);
        }
        body.replaceChildren(rows);
        table.hidden = !this.state.statements.length;
    },

    async downloadStatement(id) {
        try {
            const locale = window.i18n?.getLocale?.();
            const headers = this.authHeaders(locale ? { 'X-Locale': locale } : null);
            const res = await fetch('/api/banking/statements/' + encodeURIComponent(id) + '/download', { headers });
            if (!res.ok) throw new Error('HTTP ' + res.status);
            const blob = await res.blob();
            const contentType = (res.headers.get('content-type') || '').toLowerCase();
            const disposition = res.headers.get('content-disposition') || '';
            const headerName = disposition.match(/filename\*?=(?:UTF-8''|\")?([^\";]+)/i);
            let fileName = headerName ? decodeURIComponent(headerName[1].trim()) : '';
            if (!fileName || (/\.pdf$/i.test(fileName) && !contentType.includes('application/pdf'))) {
                fileName = 'statement-' + id + (contentType.includes('application/pdf') ? '.pdf' : '.txt');
            }
            const url = URL.createObjectURL(blob);
            const a = document.createElement('a');
            a.href = url; a.download = fileName;
            document.body.appendChild(a); a.click(); a.remove();
            URL.revokeObjectURL(url);
            statementListStatus('');
        } catch {
            statementListStatus(t('banking-statement-download-failed', 'Could not download the statement. Try again.'));
        }
    },

    async showNewStatement() {
        const modal = document.getElementById('bankingStatementModal');
        const select = document.getElementById('statementAccount');
        const period = document.getElementById('statementPeriod');
        const status = document.getElementById('statementAccountStatus');
        const submit = document.getElementById('bankingCreateStatement');
        if (!modal || modal.open || !select || !period || !status || !submit) return;
        const load = Symbol();
        this.statementAccountsRequest = load;
        const now = new Date();
        period.max = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), 0)).toISOString().slice(0, 7);
        select.disabled = true;
        submit.disabled = true;
        select.replaceChildren();
        status.textContent = t('xrm-loading', 'Loading…');
        modal.showModal();
        try {
            const accounts = await this.ensureAccounts();
            if (!modal.open || this.statementAccountsRequest !== load) return;
            if (!accounts.length) {
                status.textContent = t('banking-statement-no-accounts', 'Add an account before creating a statement.');
                return;
            }
            select.add(new Option(t('banking-statement-choose-account', 'Select an account'), ''));
            for (const account of accounts) {
                const label = [account.bank, account.agency, account.account_number].filter(Boolean).join(' · ');
                select.add(new Option(label || account.id, account.id));
            }
            select.disabled = false;
            submit.disabled = false;
            status.textContent = t('banking-statement-closed-month', 'Choose a closed calendar month in UTC.');
            if (document.activeElement === modal.querySelector('[autofocus]')) select.focus();
        } catch {
            if (modal.open && this.statementAccountsRequest === load) {
                status.textContent = t('banking-statement-accounts-failed', 'Could not load accounts. Close and try again.');
            }
        }
    },

    closeStatementModal() { document.getElementById('bankingStatementModal')?.close(); },

    async submitStatement(event) {
        event.preventDefault();
        const select = document.getElementById('statementAccount');
        const period = document.getElementById('statementPeriod');
        const status = document.getElementById('statementAccountStatus');
        const submit = document.getElementById('bankingCreateStatement');
        const open = document.getElementById('bankingNewStatement');
        if (submit.disabled || !select.value) return;
        if (!/^\d{4}-\d{2}$/.test(period.value)) {
            status.textContent = t('banking-statement-invalid-period', 'Enter a closed UTC month in YYYY-MM format.');
            period.focus();
            return;
        }
        submit.disabled = true;
        open.disabled = true;
        status.textContent = t('banking-statement-creating', 'Creating statement…');
        try {
            const response = await fetch('/api/banking/statements', {
                method: 'POST',
                headers: this.authHeaders({ 'Content-Type': 'application/json' }),
                body: JSON.stringify({ account_id: select.value, period: period.value, format: 'txt' })
            });
            if (response.ok) {
                status.textContent = '';
                open.disabled = false;
                this.closeStatementModal();
                if (open.offsetWidth) open.focus();
                this.loadStatements(t('banking-statement-created', 'Statement generated.'));
            } else if (response.status === 409) {
                status.textContent = t('banking-statement-missing-history', 'This month has no complete bank history. Ask an administrator to import the bank’s monthly records, then try again.');
            } else if (response.status === 404) {
                this.state.accountsLoaded = false;
                status.textContent = t('banking-statement-missing-account', 'The selected account is unavailable. Close and select an account again.');
            } else if (response.status === 400) {
                status.textContent = t('banking-statement-invalid-period', 'Enter a closed UTC month in YYYY-MM format.');
                period.focus();
            } else {
                throw new Error(String(response.status));
            }
        } catch {
            status.textContent = t('banking-statement-create-failed', 'Could not create the statement. Try again.');
        } finally {
            submit.disabled = false;
            open.disabled = false;
            if (!document.getElementById('bankingStatementModal')?.open && status.textContent) {
                statementListStatus(status.textContent);
            }
        }
    }
});
})(window.BankingApp);
