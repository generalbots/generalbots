
if (window.GBAppLifecycle) GBAppLifecycle.begin("banking");
(function (app) {
'use strict';
Object.assign(app, {
    state: {
        transactions: [], platforms: [], reconcilePairs: [],
        accounts: [], accountsLoaded: false, accountsLoading: null, accountsError: null,
        pix: [], statements: [], settings: null,
        transactionQuery: '', transactionAccount: '', transactionRange: '',
        statementAccount: '', statementPeriod: '', statementFormat: 'txt',
        selectedBank: null, selectedPlat: null, transferDirection: 'out'
    },

    init() {
        const tabs = document.querySelectorAll('.banking-tab');
        tabs.forEach(tab => {
            tab.addEventListener('click', () => {
                tabs.forEach(t => {
                    t.classList.remove('active');
                    t.setAttribute('aria-selected', 'false');
                    t.tabIndex = -1;
                });
                document.querySelectorAll('.banking-view').forEach(v => v.classList.remove('active'));
                tab.classList.add('active');
                tab.setAttribute('aria-selected', 'true');
                tab.tabIndex = 0;
                const view = document.getElementById(tab.dataset.view + '-view');
                if (view) view.classList.add('active');
                this.onTabShown(tab.dataset.view);
            });
        });
        const search = document.getElementById('bankingSearch');
        if (search) search.addEventListener('input', e => this.filterTransactions(e.target.value));
        const range = document.getElementById('bankingDateRange');
        if (range) range.addEventListener('change', e => {
            this.state.transactionRange = e.target.value;
            this.syncTransactionRangeInputs();
            this.renderSummary();
            this.renderTransactions();
        });
        ['bankingDateFrom', 'bankingDateTo'].forEach(id => {
            const input = document.getElementById(id);
            if (input) input.addEventListener('change', () => {
                this.state.transactionRange = 'custom';
                this.renderSummary();
                this.renderTransactions();
            });
        });
        const accountFilter = document.getElementById('bankingAccountFilter');
        if (accountFilter) accountFilter.addEventListener('change', e => {
            this.state.transactionAccount = e.target.value;
            this._statementDownloadSeq = (this._statementDownloadSeq || 0) + 1;
            this.renderSummary();
            this.renderTransactions();
        });
        this.syncTransactionRangeInputs();
        this.renderAccountFilter();
        if (typeof this.bindStatementDialog === 'function') this.bindStatementDialog();
        if (accountFilter) this.loadAccounts().then(() => this.renderAccountFilter()).catch(() => {});
        this.refresh();
        const params = window.__gbAppParams__ || {};
        if (params.transaction_id) {
            const target = params.transaction_id;
            let tries = 0;
            const tryOpen = () => {
                if (this.state.transactions.length && this.viewTransaction) {
                    this.viewTransaction(target);
                } else if (tries++ < 20) {
                    setTimeout(tryOpen, 500);
                }
            };
            setTimeout(tryOpen, 600);
        }
    },

    syncTransactionRangeInputs() {
        const select = document.getElementById('bankingDateRange');
        const range = String(this.state.transactionRange || (select ? select.value : '') || '');
        const custom = range === 'custom';
        ['bankingDateFrom', 'bankingDateTo'].forEach(id => {
            const input = document.getElementById(id);
            if (!input) return;
            input.hidden = !custom;
            input.disabled = !custom;
        });
    },

    onTabShown(view) {
        if (view === 'accounts') this.loadAccounts().catch(() => {});
        else if (view === 'pix') this.loadPix();
        else if (view === 'statements') this.loadStatements();
        else if (view === 'settings') this.loadSettings();
        else if (view === 'transactions') this.loadTransactions();
        else if (view === 'platforms') this.loadPlatforms();
        else if (view === 'reconcile') this.loadReconcile();
        else if (view === 'reports') this.loadReports();
    },

    authToken() {
        if (window.GBSecurity && typeof window.GBSecurity.getToken === 'function') {
            try {
                const live = window.GBSecurity.getToken();
                if (live) return live;
            } catch (e) { /* shared session unavailable */ }
        }
        if (window.GBSession && typeof window.GBSession.token === 'function') {
            try {
                const live = window.GBSession.token();
                if (live) return live;
            } catch (e) { /* core session unavailable */ }
        }
        return null;
    },

    authHeaders(extra) {
        const headers = Object.assign({}, extra || {});
        const token = this.authToken();
        if (token) headers.Authorization = 'Bearer ' + token;
        return headers;
    },

    async api(path, opts) {
        const headers = this.authHeaders(opts && opts.body ? { 'Content-Type': 'application/json' } : null);
        const res = await fetch(path, { headers, ...opts });
        if (!res.ok) throw new Error('API error: ' + res.status);
        const ct = res.headers.get('content-type') || '';
        if (ct.includes('application/json')) return res.json();
        return res.text();
    },

    refresh() {
        this.loadTransactions();
        this.loadPlatforms();
        this.loadReconcile();
        this.loadReports();
        this.loadStats();
        const active = document.querySelector('.banking-tab.active');
        if (active) this.onTabShown(active.dataset.view);
    }
});
})(window.BankingApp = window.BankingApp || {});
