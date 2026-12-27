
if (window.GBAppLifecycle) GBAppLifecycle.begin("banking");
(function (app) {
'use strict';
if (typeof window.gbT !== 'function') {
    window.gbT = function (key, fallback, params) {
        var text = fallback === undefined || fallback === null ? key : String(fallback);
        if (!params || typeof params !== 'object') return text;
        return Object.keys(params).reduce(function (out, name) {
            var escaped = String(name).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
            var value = params[name] === undefined || params[name] === null ? '' : String(params[name]);
            return out.replace(new RegExp('\\{\\s*\\$?\\s*' + escaped + '\\s*\\}', 'g'), function () { return value; });
        }, text);
    };
}
Object.assign(app, {
    state: {
        transactions: [], platforms: [], reconcilePairs: [],
        accounts: [], accountsLoaded: false, accountsLoading: null, accountsError: null,
        pix: [], statements: [], settings: null,
        transactionQuery: '', transactionAccount: '', transactionRange: '',
        statementAccount: '', statementPeriod: '', statementFormat: 'txt',
        selectedBank: null, selectedPlat: null, transferDirection: 'out',
        cashflow: [], cashflowSummary: null, reconcileResult: null
    },

    syncDocumentLocale() {
        let locale = '';
        try {
            if (window.i18n && typeof window.i18n.getCurrentLocale === 'function') {
                locale = window.i18n.getCurrentLocale() || '';
            }
        } catch (e) { /* shared locale unavailable */ }
        if (!locale) {
            try { locale = localStorage.getItem('gb-locale') || ''; } catch (e) { /* storage unavailable */ }
        }
        if (!locale) locale = (window.navigator && window.navigator.language) || 'en';
        const root = document.documentElement;
        if (root) {
            root.setAttribute('lang', locale);
            root.setAttribute('dir', /^(ar|he|fa|ur)$/i.test(locale.split('-')[0]) ? 'rtl' : 'ltr');
        }
    },

    init() {
        this.syncDocumentLocale();
        window.addEventListener('localeChanged', () => this.syncDocumentLocale());
        const tabs = document.querySelectorAll('.banking-tab');
        tabs.forEach((tab, index) => {
            const panel = document.getElementById(tab.getAttribute('aria-controls'));
            if (panel) {
                tab.id = 'banking-tab-' + tab.dataset.view;
                panel.setAttribute('role', 'tabpanel');
                panel.setAttribute('aria-labelledby', tab.id);
            }
            tab.addEventListener('keydown', event => {
                if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
                let next;
                switch (event.key) {
                    case 'ArrowLeft': next = (index + tabs.length - 1) % tabs.length; break;
                    case 'ArrowRight': next = (index + 1) % tabs.length; break;
                    case 'Home': next = 0; break;
                    case 'End': next = tabs.length - 1; break;
                    default: return;
                }
                event.preventDefault();
                tabs[next].focus();
                if (next !== index) tabs[next].click();
            });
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
        if (typeof this.bindCsvImport === 'function') this.bindCsvImport();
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
        let csrf = '';
        try {
            if (window.GBSecurity && typeof window.GBSecurity.getCsrfToken === 'function') {
                csrf = window.GBSecurity.getCsrfToken() || '';
            }
        } catch (e) { /* shared security unavailable */ }
        if (!csrf) {
            const match = String(document.cookie || '').match(/(?:^|;\s*)csrf_token=([^;]+)/);
            if (match) csrf = decodeURIComponent(match[1]);
        }
        if (csrf && !headers['X-CSRF-Token'] && !headers['x-csrf-token']) {
            headers['X-CSRF-Token'] = csrf;
        }
        return headers;
    },

    async api(path, opts) {
        const headers = this.authHeaders(opts && opts.body ? { 'Content-Type': 'application/json' } : null);
        const res = await fetch(path, { headers, ...opts });
        if (!res.ok) {
            let reason = '';
            let outcome = '';
            try {
                const text = await res.text();
                if (text) {
                    try {
                        const payload = JSON.parse(text);
                        reason = String(payload.reason || payload.error_code || payload.error || '');
                        outcome = String(payload.outcome || '');
                    } catch (parseError) {
                        const raw = text.trim();
                        const code = /^([a-z][a-z0-9_]*_[a-z0-9_]+)(?::|$)/.exec(raw);
                        reason = code ? code[1] : raw;
                    }
                }
            } catch (readError) { /* error body unavailable */ }
            const err = new Error('API error: ' + res.status);
            err.status = res.status;
            err.reason = reason;
            err.outcome = outcome;
            throw err;
        }
        const ct = res.headers.get('content-type') || '';
        if (ct.includes('application/json')) return res.json();
        return res.text();
    },

    syncT(key, fallback, params) {
        if (typeof window.gbT === 'function') return window.gbT(key, fallback, params);
        const text = fallback === undefined || fallback === null ? key : String(fallback);
        if (!params || typeof params !== 'object') return text;
        return Object.keys(params).reduce((out, name) => {
            const escaped = String(name).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
            return out.replace(new RegExp('\\{\\s*\\$?\\s*' + escaped + '\\s*\\}', 'g'), () => String(params[name]));
        }, text);
    },

    errorText(error, fallbackKey, fallback, params) {
        const status = error && error.status;
        if (status === 401 || status === 403) {
            return this.syncT('banking-mvp-permission-denied', 'Your role cannot access this banking data.');
        }
        const reason = error && error.reason ? String(error.reason) : '';
        if (reason === 'invalid_reporting_timezone') {
            return this.syncT('banking-mvp-invalid-timezone', 'The account reporting timezone is invalid. Choose a valid IANA timezone.');
        }
        if (fallbackKey) return this.syncT(fallbackKey, fallback || 'Request failed.', params || {});
        if (status) return this.syncT('banking-mvp-request-failed', 'Request failed (HTTP {status}).', { status: String(status) });
        return reason || this.syncT('banking-mvp-request-failed', 'Request failed (HTTP {status}).', { status: '?' });
    },

    syncOutcomeKey(outcome) {
        const value = String(outcome || 'never_synced').trim().toLowerCase();
        return ['never_synced', 'in_progress', 'succeeded', 'failed', 'disconnected', 'unsupported'].includes(value)
            ? value : 'never_synced';
    },

    syncOutcomeText(outcome) {
        const key = this.syncOutcomeKey(outcome);
        const fallbacks = {
            never_synced: 'Never synced', in_progress: 'In progress', succeeded: 'Succeeded',
            failed: 'Failed', disconnected: 'Disconnected', unsupported: 'Unsupported'
        };
        return this.syncT('banking-sync-outcome-' + String(key).replace(/_/g, '-'), fallbacks[key]);
    },

    syncOutcomeClass(outcome) {
        const key = this.syncOutcomeKey(outcome);
        if (key === 'succeeded') return 'matched';
        if (key === 'in_progress') return 'syncing';
        if (key === 'failed' || key === 'disconnected') return 'unmatched';
        return 'pending';
    },

    syncReasonText(reason) {
        const raw = String(reason || '').trim();
        if (!raw) return this.syncT('banking-sync-reason-unknown', 'Sync could not be completed.');
        const fallbacks = {
            no_provider_configured: 'No bank provider is configured for this account.',
            connector_unavailable: 'This bank connector is not available in this build.',
            account_disconnected: 'The bank account is disconnected. Reconnect it before syncing.',
            provider_access_revoked: 'Provider access was revoked. Reconnect to import again.',
            provider_cancelled: 'The provider cancelled the import. The previous verified sync was kept.',
            provider_timeout: 'The provider timed out. The previous verified sync was kept.',
            provider_unavailable: 'The provider did not return a response. The previous verified sync was kept.',
            import_incomplete: 'The import stopped before all pages were received. The previous verified sync was kept.',
            import_failed: 'The import could not be saved. The previous verified sync was kept.',
            sync_in_progress: 'A sync is already in progress.',
            probe_not_import: 'A connectivity probe does not import data.',
            local_update_not_verified: 'A local update is not a verified bank import.'
        };
        const token = raw.split(':')[0].trim();
        if (Object.prototype.hasOwnProperty.call(fallbacks, token)) {
            return this.syncT('banking-sync-reason-' + String(token).replace(/_/g, '-'), fallbacks[token]);
        }
        if (/no bank connector is configured/i.test(raw)) {
            return this.syncT('banking-sync-reason-connector-unavailable', fallbacks.connector_unavailable);
        }
        return this.syncT('banking-sync-reason-unknown', 'Sync could not be completed.');
    },

    setSyncStatus(target, message, kind) {
        const el = typeof target === 'string' ? document.getElementById(target) : target;
        if (!el) return;
        el.textContent = message;
        if (kind) el.setAttribute('data-kind', kind);
        else el.removeAttribute('data-kind');
    },

    syncSummaryText(data) {
        const total = Number(data && data.total || 0);
        if (!total) return this.syncT('banking-sync-summary-empty', 'No accounts to sync.');
        const succeeded = Number(data.succeeded || 0);
        const failed = Number(data.failed || 0);
        const unsupported = Number(data.unsupported || 0);
        return this.syncT(
            'banking-sync-summary',
            'Sync finished: {succeeded} of {total} accounts succeeded, {failed} failed, {unsupported} unsupported.',
            { succeeded: String(succeeded), total: String(total), failed: String(failed), unsupported: String(unsupported) }
        );
    },

    refresh() {
        this.loadTransactions();
        this.loadPlatforms();
        this.loadReconcile();
        this.loadReports();
        this.loadStats();
        if (typeof this.loadCashflowImports === 'function') this.loadCashflowImports();
        const active = document.querySelector('.banking-tab.active');
        if (active) this.onTabShown(active.dataset.view);
    }
});
})(window.BankingApp = window.BankingApp || {});
