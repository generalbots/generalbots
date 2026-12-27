
(function (app) {
'use strict';
async function statementContentLooksLikePdf(blob) {
    if (!blob || typeof blob.slice !== 'function') return false;
    try {
        const head = new Uint8Array(await blob.slice(0, 5).arrayBuffer());
        return head.length >= 5 && head[0] === 0x25 && head[1] === 0x50 && head[2] === 0x44 && head[3] === 0x46 && head[4] === 0x2d;
    } catch (e) {
        return false;
    }
}
Object.assign(app, {
    async loadPix() {
        try { this.state.pix = await this.api('/api/banking/pix'); this.renderPix(); }
        catch (e) {
            const b = document.getElementById('pix-body');
            const message = this.errorText(e, 'banking-mvp-pix-load-failed', 'Failed to load PIX');
            if (b) b.innerHTML = '<tr><td colspan="7" class="loading-row">' + this.esc(message) + '</td></tr>';
        }
    },

    renderPix() {
        const b = document.getElementById('pix-body');
        if (!b) return;
        if (!this.state.pix.length) { b.innerHTML = '<tr><td colspan="7" class="loading-row">' + this.esc(this.syncT('banking-mvp-pix-empty', 'No PIX transactions.')) + '</td></tr>'; return; }
        b.innerHTML = this.state.pix.map(t => `
            <tr>
                <td>${this.esc(this.fmtDate(t.created_at))}</td>
                <td><span class="badge ${t.direction==='in'?'matched':'pending'}">${this.esc(t.direction==='in'?this.syncT('banking-mvp-pix-received','Received'):this.syncT('banking-mvp-pix-sent','Sent'))}</span></td>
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
        if (title) title.textContent = this.syncT('banking-transfer-title', 'New PIX transfer');
        this.openModal('bankingTransferModal');
    },

    showPixReceive() {
        this.state.transferDirection = 'in';
        const title = document.getElementById('bankingTransferTitle');
        if (title) title.textContent = this.syncT('banking-mvp-pix-receive-title', 'Receive via PIX');
        this.openModal('bankingTransferModal');
    },

    confirmTransfer() {
        const keyType = document.getElementById('transferKeyType').value;
        const key = document.getElementById('transferKey').value.trim();
        const amount = document.getElementById('transferAmount').value;
        const description = document.getElementById('transferDescription').value.trim();
        if (!key) { this.toast(this.syncT('banking-mvp-pix-key-required', 'Recipient key is required')); return; }
        if (!amount || parseFloat(amount) <= 0) { this.toast(this.syncT('banking-mvp-pix-amount-positive', 'Amount must be positive')); return; }
        const payload = { key_type: keyType, key_value: key, amount: amount, description: description };
        const url = this.state.transferDirection === 'in' ? '/api/banking/pix/receive' : '/api/banking/pix/transfer';
        fetch(url, {
            method: 'POST',
            headers: this.authHeaders({ 'Content-Type': 'application/json' }),
            body: JSON.stringify(payload)
        })
        .then(r => {
            if (!r.ok) {
                const err = new Error('HTTP ' + r.status);
                err.status = r.status;
                throw err;
            }
            return r.json();
        })
        .then(() => {
            this.closeTransferModal();
            this.toast(this.state.transferDirection === 'in'
                ? this.syncT('banking-mvp-pix-received', 'Received')
                : this.syncT('banking-mvp-pix-sent', 'Sent'));
            this.loadPix();
            this.loadStats();
        })
        .catch(err => this.toast(this.errorText(err, 'banking-mvp-pix-failed', 'Failed: {reason}', { reason: err && err.message ? err.message : '' })));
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
        } catch (e) { this.toast(this.errorText(e, 'banking-mvp-pix-export-failed', 'Export failed: {reason}', { reason: e && e.message ? e.message : '' })); }
    },

    async loadStatements() {
        const status = document.getElementById('statementsError');
        try {
            this.state.statements = await this.api('/api/banking/statements');
            this.renderStatements();
            if (status) { status.textContent = ''; status.removeAttribute('data-kind'); }
        } catch (e) {
            const message = window.gbT('banking-statements-load-failed', 'Failed to load statements');
            const b = document.getElementById('statements-body');
            if (b) b.innerHTML = '<tr><td colspan="7" class="loading-row">' + this.esc(message) + '</td></tr>';
            if (status) { status.textContent = message; status.setAttribute('data-kind', 'error'); }
        }
    },

    renderStatements() {
        const b = document.getElementById('statements-body');
        if (!b) return;
        if (!this.state.statements.length) {
            b.innerHTML = '<tr><td colspan="7" class="loading-row">' + this.esc(window.gbT('banking-statements-empty', 'No statements generated.')) + '</td></tr>';
            return;
        }
        const downloadText = window.gbT('action-download', 'Download');
        b.innerHTML = this.state.statements.map(s => {
            const downloadLabel = window.gbT('banking-statement-download-label', 'Download statement for {period}', { period: s.period });
            return `
            <tr>
                <td>${this.esc(s.period)}</td>
                <td class="banking-statement-account">${this.esc(s.account_label)}</td>
                <td>${this.fmtBRL(parseFloat(s.opening)||0)}</td>
                <td>${this.fmtBRL(parseFloat(s.closing)||0)}</td>
                <td>${this.esc(this.fmtDate(s.generated_at))}</td>
                <td>${this.esc((s.format || 'txt').toUpperCase())}</td>
                <td class="banking-statement-actions"><button type="button" class="btn-secondary banking-statement-download" onclick="BankingApp.downloadStatement('${this.esc(s.id)}')" aria-label="${this.esc(downloadLabel)}">${this.esc(downloadText)}</button></td>
            </tr>
        `;
        }).join('');
    },

    async downloadStatement(id) {
        const seq = (this._statementDownloadSeq = (this._statementDownloadSeq || 0) + 1);
        const account = typeof this.transactionAccount === 'function' ? this.transactionAccount() : '';
        try {
            const res = await fetch('/api/banking/statements/' + id + '/download', { headers: this.authHeaders() });
            if (!res.ok) throw new Error('HTTP ' + res.status);
            const blob = await res.blob();
            if (seq !== this._statementDownloadSeq) return;
            if (typeof this.transactionAccount === 'function' && this.transactionAccount() !== account) return;
            const contentType = ((res.headers && res.headers.get('content-type')) || blob.type || '').toLowerCase();
            const disposition = (res.headers && res.headers.get('content-disposition')) || '';
            const headerName = disposition.match(/filename\*?=(?:UTF-8''|\")?([^\";]+)/i);
            let fileName = '';
            if (headerName) {
                try { fileName = decodeURIComponent(headerName[1].trim()); }
                catch (error) { fileName = headerName[1].trim(); }
            }
            fileName = String(fileName).replace(/^.*[\\/]/, '').replace(/[\u0000-\u001f\u007f]/g, '').trim();
            const pdf = contentType.includes('application/pdf');
            const genuinePdf = pdf && await statementContentLooksLikePdf(blob);
            const extension = genuinePdf ? '.pdf' : '.txt';
            if (!fileName) {
                fileName = 'statement-' + id + extension;
            } else if (genuinePdf) {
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
            if (seq === this._statementDownloadSeq) this.toast(window.gbT('banking-statement-download-failed', 'Download failed: {error}', {error: e.message}));
        }
    },

    statementElements() {
        return {
            modal: document.getElementById('bankingStatementModal'),
            select: document.getElementById('statementAccount'),
            period: document.getElementById('statementPeriod'),
            format: document.getElementById('statementFormat'),
            status: document.getElementById('statementAccountStatus'),
            close: document.querySelector('#bankingStatementModal .banking-modal-header button'),
            submit: document.querySelector('#bankingStatementModal button[type="submit"]')
        };
    },

    readStatementDraft() {
        let draft = null;
        try {
            const raw = window.sessionStorage && window.sessionStorage.getItem('gb-banking-statement-draft');
            draft = raw ? JSON.parse(raw) : null;
        } catch (e) { draft = null; }
        if (!draft || typeof draft !== 'object') return;
        if (typeof draft.account === 'string') this.state.statementAccount = draft.account;
        if (typeof draft.period === 'string') this.state.statementPeriod = draft.period;
        if (draft.format === 'txt' || draft.format === 'text') this.state.statementFormat = draft.format;
    },

    saveStatementDraft() {
        const { select, period, format } = this.statementElements();
        if (select && !select.disabled) this.state.statementAccount = select.value || '';
        if (period) this.state.statementPeriod = period.value || '';
        if (format && (format.value === 'txt' || format.value === 'text')) this.state.statementFormat = format.value;
        try {
            if (window.sessionStorage) {
                window.sessionStorage.setItem('gb-banking-statement-draft', JSON.stringify({
                    account: this.state.statementAccount || '',
                    period: this.state.statementPeriod || '',
                    format: this.state.statementFormat || 'txt'
                }));
            }
        } catch (e) { /* storage unavailable */ }
    },

    restoreStatementFocus() {
        const trigger = this._statementTrigger;
        this._statementTrigger = null;
        const target = trigger && trigger.isConnected ? trigger : document.getElementById('banking-new-statement');
        if (!target || typeof target.focus !== 'function') return;
        try { target.focus({ preventScroll: true }); } catch (e) { target.focus(); }
    },

    bindStatementDialog() {
        if (this._statementDialogBound) return;
        const { modal, select, period, format } = this.statementElements();
        if (!modal || !select) return;
        this._statementDialogBound = true;
        this.readStatementDraft();
        [select, period, format].forEach(field => {
            if (!field) return;
            field.addEventListener('input', () => this.saveStatementDraft());
            field.addEventListener('change', () => this.saveStatementDraft());
        });
        modal.addEventListener('click', event => {
            if (event.target === modal) this.closeStatementModal();
        });
        document.addEventListener('keydown', event => {
            if (event.key !== 'Escape' || modal.style.display === 'none') return;
            event.preventDefault();
            this.closeStatementModal();
        });
        window.addEventListener('orientationchange', () => this.saveStatementDraft());
        if (window.visualViewport && window.visualViewport.addEventListener) {
            window.visualViewport.addEventListener('resize', () => {
                if (modal.style.display !== 'none' && modal.style.display) this.saveStatementDraft();
            });
        }
    },

    async showNewStatement(event) {
        const active = document.activeElement;
        const candidate = event && event.currentTarget && typeof event.currentTarget.focus === 'function'
            ? event.currentTarget
            : active;
        this._statementTrigger = candidate && candidate !== document.body
            ? candidate
            : document.getElementById('banking-new-statement');
        const loadSeq = (this._statementLoadSeq = (this._statementLoadSeq || 0) + 1);
        this._statementSubmitSeq = (this._statementSubmitSeq || 0) + 1;
        this._statementSubmitting = null;
        this.readStatementDraft();
        const { modal, select, period, format, status, close } = this.statementElements();
        if (!modal || !select) return;
        modal.style.display = 'flex';
        select.disabled = true;
        if (period) period.value = this.state.statementPeriod || '';
        if (format) format.value = this.state.statementFormat === 'text' ? 'text' : 'txt';
        if (status) {
            status.textContent = window.gbT('banking-accounts-loading','Loading accounts…');
            status.removeAttribute('data-kind');
        }
        try {
            const accounts = await this.ensureAccounts();
            if (loadSeq !== this._statementLoadSeq) return;
            if (!accounts.length) {
                select.innerHTML = '<option value="">' + window.gbT('banking-accounts-none-available','No accounts available') + '</option>';
                if (status) {
                    status.textContent = window.gbT('banking-statement-no-accounts','No accounts found. Add an account before creating a statement.');
                    status.setAttribute('data-kind', 'error');
                }
                if (close) close.focus();
                return;
            }
            select.innerHTML = '<option value="">' + window.gbT('banking-statement-account-select','Select an account') + '</option>' + accounts.map(account => {
                const label = [account.bank, account.agency, account.account_number].filter(Boolean).join(' · ');
                return '<option value="' + this.esc(account.id) + '">' + this.esc(label || account.id) + '</option>';
            }).join('');
            select.disabled = false;
            const remembered = accounts.some(account => String(account.id) === String(this.state.statementAccount));
            select.value = remembered ? String(this.state.statementAccount) : '';
            if (period) period.value = this.state.statementPeriod || '';
            if (format) format.value = this.state.statementFormat === 'text' ? 'text' : 'txt';
            if (status) {
                status.textContent = window.gbT('banking-statement-choose','Choose the account and statement period.');
                status.removeAttribute('data-kind');
            }
            select.focus();
        } catch (e) {
            if (loadSeq !== this._statementLoadSeq) return;
            select.innerHTML = '<option value="">' + window.gbT('banking-accounts-load-error','Accounts could not be loaded') + '</option>';
            if (status) {
                status.textContent = window.gbT('banking-accounts-close-retry','Could not load accounts. Close and retry.');
                status.setAttribute('data-kind', 'error');
            }
            if (close) close.focus();
        }
    },

    closeStatementModal() {
        this.saveStatementDraft();
        this._statementLoadSeq = (this._statementLoadSeq || 0) + 1;
        this._statementSubmitSeq = (this._statementSubmitSeq || 0) + 1;
        this._statementSubmitting = null;
        const { modal, status } = this.statementElements();
        const wasOpen = !!(modal && modal.style.display && modal.style.display !== 'none');
        if (status) {
            status.textContent = '';
            status.removeAttribute('data-kind');
        }
        this.closeModal('bankingStatementModal');
        if (wasOpen) this.restoreStatementFocus();
    },

    submitStatement(event) {
        event.preventDefault();
        this.saveStatementDraft();
        const { select, period: periodField, format: formatField, status } = this.statementElements();
        const accountId = select ? select.value : '';
        const period = periodField ? periodField.value.trim() : '';
        const format = formatField && formatField.value === 'text' ? 'text' : 'txt';
        if (!accountId || !period) { this.toast(window.gbT('banking-statement-account-required','Select an account and enter a period')); return; }
        const account = this.state.accounts.find(item => String(item.id) === String(accountId));
        if (!account) { this.toast(window.gbT('banking-account-gone','That account is no longer available. Choose again.')); return; }
        if (this._statementSubmitting) return;
        const seq = (this._statementSubmitSeq = (this._statementSubmitSeq || 0) + 1);
        this._statementSubmitting = seq;
        const accountLabel = [account.bank, account.account_number].filter(Boolean).join(' · ');
        if (status) {
            status.textContent = window.gbT('banking-statement-creating','Creating statement for {account}',{account: accountLabel + ' (' + period + ')'});
            status.removeAttribute('data-kind');
        }
        fetch('/api/banking/statements', {
            method: 'POST',
            headers: this.authHeaders({ 'Content-Type': 'application/json' }),
            body: JSON.stringify({ account_id: accountId, period: period, format: format })
        })
        .then(r => { if (!r.ok) throw new Error('HTTP ' + r.status); return r.json(); })
        .then(() => {
            if (seq !== this._statementSubmitSeq) return;
            this.closeStatementModal();
            this.toast(window.gbT('banking-statement-generated', 'Statement generated'));
            this.loadStatements();
        })
        .catch(err => {
            if (seq !== this._statementSubmitSeq) return;
            if (status) {
                status.textContent = window.gbT('banking-statement-failed', 'Statement could not be created.') + ' ' + err.message;
                status.setAttribute('data-kind', 'error');
                if (typeof status.scrollIntoView === 'function') status.scrollIntoView({ block: 'nearest' });
            }
            this.toast(window.gbT('banking-statement-create-failed', 'Failed to create statement: {error}', {error: err.message}));
        })
        .finally(() => { if (this._statementSubmitting === seq) this._statementSubmitting = null; });
    }
});
})(window.BankingApp);
