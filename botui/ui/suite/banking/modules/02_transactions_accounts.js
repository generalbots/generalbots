
(function (app) {
'use strict';
Object.assign(app, {
    async loadTransactions() {
        try {
            const data = await this.api('/api/banking/transactions');
            this.state.transactions = Array.isArray(data) ? data : (data.items || []);
            this.renderSummary();
            this.renderTransactions();
        } catch (e) {
            const body = document.getElementById('tx-body');
            const message = this.errorText(e, 'banking-mvp-transactions-load-failed', 'Failed to load transactions');
            if (body) body.innerHTML = '<tr><td colspan="8" class="loading-row">' + this.esc(message) + '</td></tr>';
        }
    },

    ranges: {
        startOfToday() {
            const now = new Date();
            return new Date(now.getFullYear(), now.getMonth(), now.getDate());
        },
        bounds(range) {
            const start = new Date(this.startOfToday());
            const end = new Date(this.startOfToday());
            end.setDate(end.getDate() + 1);
            if (range === '7d') start.setDate(start.getDate() - 6);
            else if (range === '30d') start.setDate(start.getDate() - 29);
            else if (range === '90d') start.setDate(start.getDate() - 89);
            else if (range === 'mtd') start.setDate(1);
            else if (range === 'ytd') { start.setMonth(0); start.setDate(1); }
            else if (range === 'custom') {
                const from = document.getElementById('bankingDateFrom');
                const to = document.getElementById('bankingDateTo');
                const fromDate = from && from.value ? new Date(from.value + 'T00:00:00') : null;
                const toDate = to && to.value ? new Date(to.value + 'T00:00:00') : null;
                if (toDate && !isNaN(toDate.getTime())) {
                    end.setTime(toDate.getTime());
                    end.setDate(end.getDate() + 1);
                }
                if (fromDate && !isNaN(fromDate.getTime())) return { from: fromDate, to: end };
                return { from: null, to: end };
            } else {
                return null;
            }
            return { from: start, to: end };
        }
    },

    transactionQuery() {
        return String(this.state.transactionQuery || '').toLowerCase();
    },

    transactionAccount() {
        return String(this.state.transactionAccount || '');
    },

    transactionRange() {
        const select = document.getElementById('bankingDateRange');
        const range = this.state.transactionRange || (select ? select.value : '');
        return String(range || '');
    },

    transactionDate(raw) {
        const text = String(raw || '').trim();
        const dateOnly = /^(\d{4})-(\d{2})-(\d{2})$/.exec(text);
        if (dateOnly) return new Date(Number(dateOnly[1]), Number(dateOnly[2]) - 1, Number(dateOnly[3]));
        return new Date(text);
    },

    transactionInRange(tx, range) {
        const bounds = this.ranges.bounds(range);
        if (!bounds) return true;
        const raw = tx.date || tx.created_at || '';
        if (!raw) return false;
        const date = this.transactionDate(raw);
        if (isNaN(date.getTime())) return false;
        if (bounds.from && date < bounds.from) return false;
        if (bounds.to && date >= bounds.to) return false;
        return true;
    },

    filteredTransactions() {
        const query = this.transactionQuery();
        const account = this.transactionAccount();
        const range = this.transactionRange();
        return (this.state.transactions || []).filter(t => {
            if (query) {
                const haystack = [t.description || '', t.platform || '', t.date || t.created_at || '']
                    .join(' ').toLowerCase();
                if (!haystack.includes(query)) return false;
            }
            if (account && String(t.account_id || '') !== account) return false;
            if (range && !this.transactionInRange(t, range)) return false;
            return true;
        });
    },

    renderAccountFilter() {
        const select = document.getElementById('bankingAccountFilter');
        if (!select) return;
        const current = String(this.state.transactionAccount || '');
        const accounts = this.state.accounts || [];
        const allLabel = window.gbT ? window.gbT('banking-all-accounts', 'All accounts') : 'All accounts';
        select.innerHTML = '<option value="">' + this.esc(allLabel) + '</option>' + accounts.map(account => {
            const label = [account.bank, account.account_number].filter(Boolean).join(' · ');
            return '<option value="' + this.esc(account.id) + '">' + this.esc(label || account.id) + '</option>';
        }).join('');
        select.value = current;
    },

    renderSummary(txs) {
        const list = txs || this.filteredTransactions();
        const amountOf = value => {
            if (value === null || value === undefined || value === '') return null;
            const n = Number(value);
            return Number.isFinite(n) ? n : null;
        };
        const amounts = list.map(t => amountOf(t.amount));
        const platformAmounts = list.map(t => amountOf(t.platform_amount));
        const total = list.length === 0 ? 0 : amounts.every(value => value !== null)
            ? amounts.reduce((sum, value) => sum + value, 0) : null;
        const matched = list.filter(t => t.matched).length;
        const unmatched = list.length - matched;
        const platformTotal = list.length === 0 ? 0 : platformAmounts.every(value => value !== null)
            ? platformAmounts.reduce((sum, value) => sum + value, 0) : null;
        const el = document.getElementById('tx-summary');
        if (!el) return;
        el.innerHTML = `
            <div class="summary-card"><span class="label">${this.esc(this.syncT('banking-mvp-summary-total', 'Total Transactions'))}</span><span class="value">${list.length}</span></div>
            <div class="summary-card"><span class="label">${this.esc(this.syncT('banking-mvp-summary-amount', 'Total Amount'))}</span><span class="value">${this.fmtBRL(total)}</span></div>
            <div class="summary-card"><span class="label">${this.esc(this.syncT('banking-compare-matched', 'Matched'))}</span><span class="value positive">${matched}</span></div>
            <div class="summary-card"><span class="label">${this.esc(this.syncT('banking-compare-unmatched', 'Unmatched'))}</span><span class="value negative">${unmatched}</span></div>
            <div class="summary-card"><span class="label">${this.esc(this.syncT('banking-mvp-summary-platform-total', 'Platform Total'))}</span><span class="value accent">${this.fmtBRL(platformTotal)}</span></div>
        `;
    },

    renderTransactionRows(txs, emptyMessage) {
        const body = document.getElementById('tx-body');
        if (!body) return;
        if (!txs.length) { body.innerHTML = '<tr><td colspan="8" class="loading-row">' + emptyMessage + '</td></tr>'; return; }
        body.innerHTML = txs.map(t => `
            <tr>
                <td><input type="checkbox" class="tx-check" value="${this.esc(t.id)}"></td>
                <td>${this.esc(t.date || t.created_at || '-')}</td>
                <td>${this.esc(t.description || '-')}</td>
                <td style="font-weight:600;color:${Number(t.amount)<0?'var(--id-danger-icon)':'var(--id-success)'}">${this.fmtBRL(t.amount)}</td>
                <td>${this.esc(t.platform || '-')}</td>
                <td><span class="badge ${t.matched?'matched':'unmatched'}">${this.esc(t.matched?this.syncT('banking-compare-matched','Matched'):this.syncT('banking-compare-unmatched','Unmatched'))}</span></td>
                <td><span class="badge ${(t.status||'').toLowerCase()==='reconciled'?'matched':'pending'}">${this.esc(t.status||'pending')}</span></td>
                <td><button class="btn-secondary" style="padding:4px 10px;font-size: var(--id-text-xs)" onclick="BankingApp.viewTransaction('${t.id}')">${this.esc(this.syncT('banking-mvp-view', 'View'))}</button></td>
            </tr>
        `).join('');
    },

    renderTransactions() {
        const txs = this.filteredTransactions();
        const filtered = Boolean(this.transactionQuery() || this.transactionAccount() || this.transactionRange());
        const message = filtered
            ? this.syncT('banking-mvp-empty-filtered', 'No matches')
            : this.syncT('banking-mvp-empty-transactions', 'No transactions found');
        this.renderTransactionRows(txs, this.esc(message));
    },

    filterTransactions(query) {
        this.state.transactionQuery = String(query || '');
        this.renderSummary();
        this.renderTransactions();
    },

    async loadStats() {
        const set = (id, v) => { const el = document.getElementById(id); if (el) el.textContent = v; };
        try {
            const s = await this.api('/api/banking/stats');
            set('stat-total-in', this.fmtBRL(s.total_in));
            set('stat-total-out', this.fmtBRL(s.total_out));
            set('stat-net', this.fmtBRL(s.net));
            set('stat-pending', s.pending === null || s.pending === undefined ? '—' : String(s.pending));
            const rate = Number(s.match_rate);
            set('stat-match-rate', Number.isFinite(rate) ? rate.toFixed(1) + '%' : '—');
        } catch (e) {
            ['stat-total-in', 'stat-total-out', 'stat-net', 'stat-pending', 'stat-match-rate']
                .forEach(id => set(id, '—'));
        }
    },

    async loadAccounts() {
        if (this.state.accountsLoading) return this.state.accountsLoading;
        this.state.accountsLoading = this.api('/api/banking/accounts').then(accounts => {
            this.state.accounts = Array.isArray(accounts) ? accounts : [];
            this.state.accountsLoaded = true;
            this.state.accountsError = null;
            this.renderAccounts();
            return this.state.accounts;
        }).catch(e => {
            this.state.accountsError = e;
            const b = document.getElementById('accounts-body');
            const message = this.errorText(e, 'banking-accounts-load-failed', 'Failed to load accounts. Retry.');
            if (b) b.innerHTML = '<tr><td colspan="10" class="loading-row">' + this.esc(message) + '</td></tr>';
            throw e;
        }).finally(() => { this.state.accountsLoading = null; });
        return this.state.accountsLoading;
    },

    async ensureAccounts() {
        if (this.state.accountsLoaded) return this.state.accounts;
        return this.loadAccounts();
    },

    renderAccounts() {
        this.renderAccountFilter();
        const b = document.getElementById('accounts-body');
        if (!b) return;
        if (!this.state.accounts.length) {
            b.innerHTML = '<tr><td colspan="10" class="loading-row">' + this.esc(this.syncT("banking-accounts-empty", "No accounts. Click \"+ Add account\".")) + '</td></tr>';
            return;
        }
        const syncLabel = this.syncT('banking-sync-action', 'Sync');
        b.innerHTML = this.state.accounts.map(a => {
            const outcomeKey = this.syncOutcomeKey(a.sync_outcome);
            const outcome = this.syncOutcomeText(outcomeKey);
            const verified = a.last_verified_success
                ? this.fmtDate(a.last_verified_success)
                : this.syncT('banking-sync-never-verified', 'Not verified yet');
            const imported = a.last_imported_rows === null || a.last_imported_rows === undefined
                ? '—' : String(a.last_imported_rows);
            const attempt = a.last_attempt
                ? '<span class="banking-sync-detail">' + this.esc(this.syncT('banking-sync-last-attempt', 'Last attempt: {when}', { when: this.fmtDate(a.last_attempt) })) + '</span>'
                : '';
            const reason = a.sync_error
                ? '<span class="banking-sync-detail" data-kind="error">' + this.esc(this.syncReasonText(a.sync_error)) + '</span>'
                : '';
            const accountLabel = [a.bank, a.account_number].filter(Boolean).join(' · ') || a.id;
            return `
            <tr>
                <td>${this.esc(a.bank)}</td>
                <td>${this.esc(a.agency)}</td>
                <td>${this.esc(a.account_number)}</td>
                <td>${this.esc(a.account_type)}</td>
                <td>${this.fmtBRL(a.balance)}</td>
                <td>${this.esc(verified)}</td>
                <td>${this.esc(imported)}</td>
                <td><span class="badge ${this.syncOutcomeClass(outcomeKey)}">${this.esc(outcome)}</span>${attempt}${reason}</td>
                <td><span class="badge ${a.status==='active'?'matched':'unmatched'}">${this.esc(a.status||'active')}</span></td>
                <td><button class="btn-secondary" style="padding:4px 10px;font-size: var(--id-text-xs)" aria-label="${this.esc(this.syncT('banking-sync-action-label', 'Sync account {account}', { account: accountLabel }))}" onclick="BankingApp.syncAccount('${a.id}')">${this.esc(syncLabel)}</button></td>
            </tr>`;
        }).join('');
    },

    async syncAllAccounts() {
        try {
            const data = await this.api('/api/banking/accounts/sync', { method: 'POST' });
            const message = this.syncSummaryText(data || {});
            const kind = data && data.success ? 'success' : (Number(data && data.succeeded || 0) > 0 ? 'warning' : 'error');
            this.setSyncStatus('accounts-sync-status', message, kind);
            this.toast(message);
        } catch (e) {
            const message = this.syncT('banking-sync-single-failed', 'Sync failed: {reason}', {
                reason: this.syncReasonText(e && e.reason ? e.reason : '')
            });
            this.setSyncStatus('accounts-sync-status', message, 'error');
            this.toast(message);
        } finally {
            this.loadAccounts().catch(() => {});
        }
    },

    async syncAccount(id) {
        try {
            const result = await this.api('/api/banking/accounts/' + id + '/sync', { method: 'PUT' });
            const rows = Number(result && result.imported_rows || 0);
            const message = rows > 0
                ? this.syncT('banking-sync-single-succeeded', 'Sync succeeded: {rows} rows imported.', { rows: String(rows) })
                : this.syncT('banking-sync-single-empty', 'Sync succeeded: no new rows.');
            this.setSyncStatus('accounts-sync-status', message, 'success');
            this.toast(message);
        } catch (e) {
            const message = this.syncT('banking-sync-single-failed', 'Sync failed: {reason}', {
                reason: this.syncReasonText(e && e.reason ? e.reason : '')
            });
            this.setSyncStatus('accounts-sync-status', message, 'error');
            this.toast(message);
        } finally {
            this.loadAccounts().catch(() => {});
        }
    },

    showAddAccount() {
        this.openModal('bankingAccountModal');
    },

    async submitAccount(e) {
        e.preventDefault();
        const payload = {
            bank: document.getElementById('accountBank').value.trim(),
            agency: document.getElementById('accountAgency').value.trim(),
            account_number: document.getElementById('accountNumber').value.trim(),
            account_type: document.getElementById('accountType').value,
            balance: document.getElementById('accountBalance').value || '0',
            currency: document.getElementById('accountCurrency').value || 'BRL'
        };
        if (!payload.bank) { this.toast(this.syncT('banking-mvp-bank-required', 'Bank name is required')); return; }
        try {
            await this.api('/api/banking/accounts', { method: 'POST', body: JSON.stringify(payload) });
            this.closeModal('bankingAccountModal');
            this.toast(this.syncT('banking-mvp-account-added', 'Account added'));
            this.loadAccounts();
        } catch (err) {
            this.toast(this.errorText(err, 'banking-mvp-add-failed', 'Failed: {reason}', { reason: err && err.message ? err.message : '' }));
        }
    }
});
})(window.BankingApp);
