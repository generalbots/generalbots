
(function (app) {
'use strict';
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

    async loadStatements() {
        try { this.state.statements = await this.api('/api/banking/statements'); this.renderStatements(); }
        catch (e) {
            const b = document.getElementById('statements-body');
            if (b) b.innerHTML = '<tr><td colspan="7" class="loading-row">Failed to load statements</td></tr>';
        }
    },

    renderStatements() {
        const b = document.getElementById('statements-body');
        if (!b) return;
        if (!this.state.statements.length) { b.innerHTML = '<tr><td colspan="7" class="loading-row">No statements generated.</td></tr>'; return; }
        b.innerHTML = this.state.statements.map(s => `
            <tr>
                <td>${this.esc(s.period)}</td>
                <td>${this.esc(s.account_label)}</td>
                <td>${this.fmtBRL(parseFloat(s.opening)||0)}</td>
                <td>${this.fmtBRL(parseFloat(s.closing)||0)}</td>
                <td>${this.esc(this.fmtDate(s.generated_at))}</td>
                <td>${this.esc((s.format || 'txt').toUpperCase())}</td>
                <td><button class="btn-secondary" style="padding:4px 10px;font-size: var(--id-text-xs)" onclick="BankingApp.downloadStatement('${s.id}')">Download</button></td>
            </tr>
        `).join('');
    },

    async downloadStatement(id) {
        const seq = (this._statementDownloadSeq = (this._statementDownloadSeq || 0) + 1);
        try {
            const res = await fetch('/api/banking/statements/' + id + '/download', { headers: this.authHeaders() });
            if (!res.ok) throw new Error('HTTP ' + res.status);
            const blob = await res.blob();
            if (seq !== this._statementDownloadSeq) return;
            const contentType = ((res.headers && res.headers.get('content-type')) || blob.type || '').toLowerCase();
            const disposition = (res.headers && res.headers.get('content-disposition')) || '';
            const headerName = disposition.match(/filename\*?=(?:UTF-8''|\")?([^\";]+)/i);
            let fileName = '';
            if (headerName) {
                try { fileName = decodeURIComponent(headerName[1].trim()); }
                catch (error) { fileName = headerName[1].trim(); }
            }
            const pdf = contentType.includes('application/pdf');
            const extension = pdf ? '.pdf' : '.txt';
            if (!fileName) {
                fileName = 'statement-' + id + extension;
            } else if (pdf) {
                if (!/\.pdf$/i.test(fileName)) fileName = fileName.replace(/\.[^.\/]+$/, '') + '.pdf';
            } else if (/\.pdf$/i.test(fileName)) {
                fileName = fileName.replace(/\.pdf$/i, '.txt');
            } else if (!/\.[^.\/]+$/.test(fileName)) {
                fileName += '.txt';
            }
            const url = URL.createObjectURL(blob);
            const a = document.createElement('a');
            a.href = url; a.download = fileName;
            document.body.appendChild(a); a.click(); a.remove();
            URL.revokeObjectURL(url);
        } catch (e) {
            if (seq === this._statementDownloadSeq) this.toast('Download failed: ' + e.message);
        }
    },

    async showNewStatement() {
        this._statementSubmitSeq = (this._statementSubmitSeq || 0) + 1;
        const modal = document.getElementById('bankingStatementModal');
        const select = document.getElementById('statementAccount');
        const status = document.getElementById('statementAccountStatus');
        if (!modal || !select) return;
        modal.style.display = 'flex';
        select.disabled = true;
        if (status) status.textContent = window.gbT('banking-accounts-loading','Loading accounts…');
        try {
            const accounts = await this.ensureAccounts();
            if (!accounts.length) {
                select.innerHTML = '<option value="">' + window.gbT('banking-accounts-none-available','No accounts available') + '</option>';
                if (status) status.textContent = window.gbT('banking-statement-no-accounts','No accounts found. Add an account before creating a statement.');
                return;
            }
            select.innerHTML = '<option value="">' + window.gbT('banking-statement-account-select','Select an account') + '</option>' + accounts.map(account => {
                const label = [account.bank, account.agency, account.account_number].filter(Boolean).join(' · ');
                return '<option value="' + this.esc(account.id) + '">' + this.esc(label || account.id) + '</option>';
            }).join('');
            select.disabled = false;
            if (status) status.textContent = window.gbT('banking-statement-choose','Choose the account and statement period.');
            select.focus();
        } catch (e) {
            select.innerHTML = '<option value="">' + window.gbT('banking-accounts-load-error','Accounts could not be loaded') + '</option>';
            if (status) status.textContent = window.gbT('banking-accounts-close-retry','Could not load accounts. Close and retry.');
        }
    },

    closeStatementModal() {
        this._statementSubmitSeq = (this._statementSubmitSeq || 0) + 1;
        this.closeModal('bankingStatementModal');
    },

    submitStatement(event) {
        event.preventDefault();
        const accountId = document.getElementById('statementAccount').value;
        const period = document.getElementById('statementPeriod').value.trim();
        if (!accountId || !period) { this.toast(window.gbT('banking-statement-account-required','Select an account and enter a period')); return; }
        const account = this.state.accounts.find(item => String(item.id) === String(accountId));
        if (!account) { this.toast(window.gbT('banking-account-gone','That account is no longer available. Choose again.')); return; }
        if (this._statementSubmitting) return;
        this._statementSubmitting = true;
        const seq = (this._statementSubmitSeq = (this._statementSubmitSeq || 0) + 1);
        const status = document.getElementById('statementAccountStatus');
        if (status) status.textContent = window.gbT('banking-statement-creating','Creating statement for {account}',{account:''}) + [account.bank, account.account_number].filter(Boolean).join(' · ') + ' (' + period + ')…';
        fetch('/api/banking/statements', {
            method: 'POST',
            headers: this.authHeaders({ 'Content-Type': 'application/json' }),
            body: JSON.stringify({ account_id: accountId, period: period, format: 'txt' })
        })
        .then(r => { if (!r.ok) throw new Error('HTTP ' + r.status); return r.json(); })
        .then(() => {
            if (seq !== this._statementSubmitSeq) return;
            this.closeStatementModal();
            this.toast('Statement generated');
            this.loadStatements();
        })
        .catch(err => {
            if (seq !== this._statementSubmitSeq) return;
            if (status) status.textContent = window.gbT('banking-statement-failed', 'Statement could not be created.') + ' ' + err.message;
            this.toast('Failed: ' + err.message);
        })
        .finally(() => { this._statementSubmitting = false; });
    }
});
})(window.BankingApp);
