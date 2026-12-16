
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
            if (body) body.innerHTML = '<tr><td colspan="8" class="loading-row">Failed to load transactions</td></tr>';
        }
    },

    renderSummary() {
        const txs = this.state.transactions;
        const amountOf = value => {
            if (value === null || value === undefined || value === '') return null;
            const n = Number(value);
            return Number.isFinite(n) ? n : null;
        };
        const amounts = txs.map(t => amountOf(t.amount));
        const platformAmounts = txs.map(t => amountOf(t.platform_amount));
        const total = txs.length === 0 ? 0 : amounts.every(value => value !== null)
            ? amounts.reduce((sum, value) => sum + value, 0) : null;
        const matched = txs.filter(t => t.matched).length;
        const unmatched = txs.length - matched;
        const platformTotal = txs.length === 0 ? 0 : platformAmounts.every(value => value !== null)
            ? platformAmounts.reduce((sum, value) => sum + value, 0) : null;
        const el = document.getElementById('tx-summary');
        if (!el) return;
        el.innerHTML = `
            <div class="summary-card"><span class="label">Total Transactions</span><span class="value">${txs.length}</span></div>
            <div class="summary-card"><span class="label">Total Amount</span><span class="value">${this.fmtBRL(total)}</span></div>
            <div class="summary-card"><span class="label">Matched</span><span class="value positive">${matched}</span></div>
            <div class="summary-card"><span class="label">Unmatched</span><span class="value negative">${unmatched}</span></div>
            <div class="summary-card"><span class="label">Platform Total</span><span class="value accent">${this.fmtBRL(platformTotal)}</span></div>
        `;
    },

    renderTransactions() {
        const txs = this.state.transactions;
        const body = document.getElementById('tx-body');
        if (!body) return;
        if (!txs.length) { body.innerHTML = '<tr><td colspan="8" class="loading-row">No transactions found</td></tr>'; return; }
        body.innerHTML = txs.map(t => `
            <tr>
                <td><input type="checkbox" class="tx-check" value="${this.esc(t.id)}"></td>
                <td>${this.esc(t.date || '-')}</td>
                <td>${this.esc(t.description || '-')}</td>
                <td style="font-weight:600;color:${Number(t.amount)<0?'var(--id-danger-icon)':'var(--id-success)'}">${this.fmtBRL(t.amount)}</td>
                <td>${this.esc(t.platform || '-')}</td>
                <td><span class="badge ${t.matched?'matched':'unmatched'}">${t.matched?'Matched':'Unmatched'}</span></td>
                <td><span class="badge ${(t.status||'').toLowerCase()==='reconciled'?'matched':'pending'}">${this.esc(t.status||'pending')}</span></td>
                <td><button class="btn-secondary" style="padding:4px 10px;font-size: var(--id-text-xs)" onclick="BankingApp.viewTransaction('${t.id}')">View</button></td>
            </tr>
        `).join('');
    },

    filterTransactions(query) {
        const q = (query || '').toLowerCase();
        const filtered = this.state.transactions.filter(t =>
            (t.description || '').toLowerCase().includes(q) ||
            (t.platform || '').toLowerCase().includes(q) ||
            (t.date || '').toLowerCase().includes(q)
        );
        const tbody = document.getElementById('tx-body');
        if (!tbody) return;
        if (!filtered.length) { tbody.innerHTML = '<tr><td colspan="8" class="loading-row">No matches</td></tr>'; return; }
        tbody.innerHTML = filtered.map(t => `
            <tr>
                <td><input type="checkbox" class="tx-check" value="${this.esc(t.id)}"></td>
                <td>${this.esc(t.date || '-')}</td>
                <td>${this.esc(t.description || '-')}</td>
                <td style="font-weight:600;color:${Number(t.amount)<0?'var(--id-danger-icon)':'var(--id-success)'}">${this.fmtBRL(t.amount)}</td>
                <td>${this.esc(t.platform || '-')}</td>
                <td><span class="badge ${t.matched?'matched':'unmatched'}">${t.matched?'Matched':'Unmatched'}</span></td>
                <td><span class="badge ${(t.status||'').toLowerCase()==='reconciled'?'matched':'pending'}">${this.esc(t.status||'pending')}</span></td>
                <td><button class="btn-secondary" style="padding:4px 10px;font-size: var(--id-text-xs)" onclick="BankingApp.viewTransaction('${t.id}')">View</button></td>
            </tr>
        `).join('');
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
            if (b) b.innerHTML = '<tr><td colspan="8" class="loading-row">' + window.gbT("banking-accounts-load-failed", "Failed to load accounts. Retry.") + '</td></tr>';
            throw e;
        }).finally(() => { this.state.accountsLoading = null; });
        return this.state.accountsLoading;
    },

    async ensureAccounts() {
        if (this.state.accountsLoaded) return this.state.accounts;
        return this.loadAccounts();
    },

    renderAccounts() {
        const b = document.getElementById('accounts-body');
        if (!b) return;
        if (!this.state.accounts.length) { b.innerHTML = '<tr><td colspan="8" class="loading-row">' + window.gbT("banking-accounts-empty", "No accounts. Click \"+ Add account\".") + '</td></tr>'; return; }
        b.innerHTML = this.state.accounts.map(a => `
            <tr>
                <td>${this.esc(a.bank)}</td>
                <td>${this.esc(a.agency)}</td>
                <td>${this.esc(a.account_number)}</td>
                <td>${this.esc(a.account_type)}</td>
                <td>${this.fmtBRL(a.balance)}</td>
                <td>${this.esc(a.last_sync ? this.fmtDate(a.last_sync) : '-')}</td>
                <td><span class="badge ${a.status==='active'?'matched':'unmatched'}">${this.esc(a.status||'active')}</span></td>
                <td><button class="btn-secondary" style="padding:4px 10px;font-size: var(--id-text-xs)" onclick="BankingApp.syncAccount('${a.id}')">Sync</button></td>
            </tr>
        `).join('');
    },

    async syncAllAccounts() {
        try {
            await this.api('/api/banking/accounts/sync', { method: 'POST' });
            this.toast('All accounts synced');
            this.loadAccounts();
        } catch (e) { this.toast('Sync failed: ' + e.message); }
    },

    async syncAccount(id) {
        try {
            await this.api('/api/banking/accounts/' + id + '/sync', { method: 'PUT' });
            this.loadAccounts();
        } catch (e) { this.toast('Sync failed: ' + e.message); }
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
        if (!payload.bank) { this.toast('Bank name is required'); return; }
        try {
            await this.api('/api/banking/accounts', { method: 'POST', body: JSON.stringify(payload) });
            this.closeModal('bankingAccountModal');
            this.toast('Account added');
            this.loadAccounts();
        } catch (err) { this.toast('Failed: ' + err.message); }
    }
});
})(window.BankingApp);
