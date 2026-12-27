
(function (app) {
'use strict';
// #4414 — no report generator/artifact store is wired. Keep the report actions
// visibly unavailable without sending a request or showing a generated toast.
const REPORT_GENERATION_AVAILABLE = false;
Object.assign(app, {
    reportUnavailableReason() {
        return window.gbT ? window.gbT('banking-report-generation-unavailable', 'Report generation is unavailable in this build') : 'Report generation is unavailable in this build';
    },

    syncReportActions() {
        const unavailable = !REPORT_GENERATION_AVAILABLE;
        const reason = this.reportUnavailableReason();
        document.querySelectorAll('#reports-view .reports-toolbar button').forEach(btn => {
            btn.disabled = unavailable;
            btn.setAttribute('aria-disabled', unavailable ? 'true' : 'false');
            if (unavailable) btn.title = reason;
            else btn.removeAttribute('title');
        });
        let note = document.getElementById('banking-reports-unavailable');
        if (!unavailable) {
            if (note) note.remove();
            return;
        }
        if (!note) {
            const grid = document.getElementById('reports-grid');
            if (!grid || !grid.parentNode) return;
            note = document.createElement('p');
            note.id = 'banking-reports-unavailable';
            note.className = 'loading-row';
            note.setAttribute('role', 'status');
            note.setAttribute('aria-live', 'polite');
            grid.parentNode.insertBefore(note, grid);
        }
        note.textContent = reason;
        note.hidden = false;
    },

    async loadReports() {
        this.syncReportActions();
        try {
            const data = await this.api('/api/banking/reports');
            const reports = Array.isArray(data) ? data : (data.items || []);
            this.renderReports(reports);
        } catch (e) {
            const el = document.getElementById('reports-grid');
            const message = this.errorText(e, 'banking-mvp-report-load-failed', 'Failed to load reports');
            if (el) el.innerHTML = '<div class="loading-row">' + this.esc(message) + '</div>';
        }
    },

    reportKindLabel(kind) {
        if (kind === 'reconciliation') {
            return this.syncT('banking-mvp-report-kind-reconciliation', 'Reconciliation report');
        }
        return kind || '—';
    },

    renderReports(reports) {
        const el = document.getElementById('reports-grid');
        if (!el) return;
        if (!reports.length) {
            el.innerHTML = '<div class="empty-state"><p>' + this.esc(this.syncT('banking-mvp-reports-empty', 'No reports available')) + '</p></div>';
            return;
        }
        const kindLabel = this.syncT('banking-mvp-report-kind', 'Kind');
        const generatedLabel = this.syncT('banking-mvp-report-generated', 'Generated');
        const matchedLabel = this.syncT('banking-mvp-report-matched', 'Matched');
        const unmatchedLabel = this.syncT('banking-mvp-report-unmatched', 'Unmatched');
        const confirmedLabel = this.syncT('banking-mvp-report-confirmed', 'Confirmed amount');
        const suggestedLabel = this.syncT('banking-mvp-report-suggested', 'Suggested amount');
        const unmatchedAmountLabel = this.syncT('banking-mvp-report-unmatched-amount', 'Unmatched amount');
        const downloadLabel = this.syncT('banking-mvp-report-download', 'Download');
        el.innerHTML = reports.map(r => {
            const stats = [
                `<div class="report-stat"><span class="label">${this.esc(kindLabel)}</span><span class="val">${this.esc(this.reportKindLabel(r.kind))}</span></div>`,
                `<div class="report-stat"><span class="label">${this.esc(generatedLabel)}</span><span class="val">${this.esc(this.fmtDate(r.created_at))}</span></div>`
            ];
            if (r.matched !== undefined && r.matched !== null) {
                stats.push(`<div class="report-stat"><span class="label">${this.esc(matchedLabel)}</span><span class="val positive">${this.esc(r.matched)}</span></div>`);
            }
            if (r.unmatched !== undefined && r.unmatched !== null) {
                stats.push(`<div class="report-stat"><span class="label">${this.esc(unmatchedLabel)}</span><span class="val negative">${this.esc(r.unmatched)}</span></div>`);
            }
            if (r.confirmed_amount !== undefined && r.confirmed_amount !== null) {
                stats.push(`<div class="report-stat"><span class="label">${this.esc(confirmedLabel)}</span><span class="val">${this.fmtBRL(r.confirmed_amount)}</span></div>`);
            }
            if (r.suggested_amount !== undefined && r.suggested_amount !== null) {
                stats.push(`<div class="report-stat"><span class="label">${this.esc(suggestedLabel)}</span><span class="val">${this.fmtBRL(r.suggested_amount)}</span></div>`);
            }
            if (r.unmatched_amount !== undefined && r.unmatched_amount !== null) {
                stats.push(`<div class="report-stat"><span class="label">${this.esc(unmatchedAmountLabel)}</span><span class="val">${this.fmtBRL(r.unmatched_amount)}</span></div>`);
            }
            const download = r.url
                ? `<div class="report-card-actions"><a class="btn-secondary" href="${this.esc(r.url)}" download>${this.esc(downloadLabel)}</a></div>`
                : '';
            return `
            <div class="report-card">
                <div class="report-card-header">
                    <span class="report-card-title">${this.esc(r.name || r.title || r.period)}</span>
                    <span class="report-card-period">${this.esc(r.period || '')}</span>
                </div>
                <div class="report-card-stats">${stats.join('')}</div>
                ${download}
            </div>`;
        }).join('');
    },

    async generateReport(kind) {
        if (!REPORT_GENERATION_AVAILABLE) {
            this.syncReportActions();
            this.toast(this.reportUnavailableReason());
            return;
        }
        try {
            await this.api('/api/banking/reports/generate', { method: 'POST', body: JSON.stringify({ kind }) });
            this.toast(this.syncT('banking-mvp-report-generated', 'Report generated: {kind}', { kind: kind }));
            this.loadReports();
        } catch (e) {
            this.toast(this.errorText(e, 'banking-mvp-request-failed', 'Request failed (HTTP {status}).', { status: e && e.status ? String(e.status) : '?' }));
        }
    },

    async loadSettings() {
        try {
            this.state.settings = await this.api('/api/banking/settings');
            const s = this.state.settings;
            const set = (id, v) => { const el = document.getElementById(id); if (el) el.value = v; };
            set('setting-tolerance', s.tolerance_cents);
            set('setting-window', s.date_window_days);
            set('setting-auto-approve', s.auto_approve_under);
            set('setting-webhook', s.webhook);
            const notify = document.getElementById('setting-notify');
            if (notify) notify.checked = !!s.notify_on_unmatched;
        } catch (e) { this.toast(this.errorText(e, 'banking-mvp-settings-load-failed', 'Failed to load settings: {reason}', { reason: e && e.message ? e.message : '' })); }
    },

    async saveSettings(e) {
        if (e) e.preventDefault();
        const payload = {
            tolerance_cents: parseInt(document.getElementById('setting-tolerance').value, 10),
            date_window_days: parseInt(document.getElementById('setting-window').value, 10),
            auto_approve_under: document.getElementById('setting-auto-approve').value,
            notify_on_unmatched: document.getElementById('setting-notify').checked,
            webhook: document.getElementById('setting-webhook').value
        };
        try {
            this.state.settings = await this.api('/api/banking/settings', { method: 'PUT', body: JSON.stringify(payload) });
            this.toast(this.syncT('banking-mvp-settings-saved', 'Settings saved'));
        } catch (err) { this.toast(this.errorText(err, 'banking-mvp-settings-save-failed', 'Save failed: {reason}', { reason: err && err.message ? err.message : '' })); }
    },

    async resetSettings() {
        try {
            this.state.settings = await this.api('/api/banking/settings/reset', { method: 'POST' });
            this.loadSettings();
            this.toast(this.syncT('banking-mvp-settings-reset-done', 'Settings reset to defaults'));
        } catch (e) { this.toast(this.errorText(e, 'banking-mvp-settings-reset-failed', 'Reset failed: {reason}', { reason: e && e.message ? e.message : '' })); }
    },

    viewTransaction(id) {
        const tx = this.state.transactions.find(t => String(t.id) === String(id));
        const host = document.getElementById('tx-detail');
        if (!host) return;
        if (!tx) {
            host.hidden = false;
            host.innerHTML = '<p class="empty-state" role="status">' + this.esc(window.gbT ? window.gbT('banking-transaction-unavailable', 'This transaction is no longer available. Refresh the list to continue.') : 'This transaction is no longer available. Refresh the list to continue.') + '</p>';
            return;
        }
        const amount = parseFloat(tx.amount);
        const rows = [
            ['banking-transaction-id', 'Transaction', tx.id],
            ['banking-transaction-date', 'Date', tx.date || '—'],
            ['banking-transaction-description', 'Description', tx.description || '—'],
            ['banking-transaction-amount', 'Amount', this.fmtBRL(amount)],
            ['banking-transaction-platform', 'Platform', tx.platform || '—'],
            ['banking-transaction-status', 'Status', tx.status || (tx.matched ? 'matched' : 'unmatched')]
        ];
        host.hidden = false;
        host.innerHTML = '<div class="banking-transaction-detail" role="region" aria-live="polite">' +
            '<div class="banking-transaction-detail-head"><h4>' + this.esc(tx.description || tx.id) + '</h4>' +
            '<button type="button" class="btn-secondary" data-tx-close aria-label="' + this.esc(window.gbT ? window.gbT('action-close', 'Close') : 'Close') + '">×</button></div>' +
            '<dl>' + rows.map(row => '<div><dt>' + this.esc(window.gbT ? window.gbT(row[0], row[1]) : row[1]) + '</dt><dd>' + this.esc(row[2]) + '</dd></div>').join('') + '</dl></div>';
        const close = host.querySelector('[data-tx-close]');
        if (close) close.addEventListener('click', () => { host.hidden = true; host.innerHTML = ''; });
    },

    openModal(id) { const el = document.getElementById(id); if (el) el.style.display = 'flex'; },
    closeModal(id) { const el = document.getElementById(id); if (el) el.style.display = 'none'; },

    toast(msg) {
        let t = document.getElementById('banking-toast');
        if (!t) {
            t = document.createElement('div');
            t.id = 'banking-toast';
            t.style.cssText = 'position:fixed;bottom:24px;right:24px;background:var(--id-surface-solid);color:var(--id-text);border:1px solid var(--id-line);padding:10px 16px;border-radius: var(--id-radius-sm);z-index:var(--z-system);font-size: var(--id-text-xs);box-shadow:0 4px 12px var(--id-overlay)';
            document.body.appendChild(t);
        }
        t.setAttribute('role', 'status');
        t.setAttribute('aria-live', 'polite');
        t.setAttribute('aria-atomic', 'true');
        t.textContent = msg;
        t.style.display = 'block';
        clearTimeout(this._toastTimer);
        this._toastTimer = setTimeout(() => { t.style.display = 'none'; }, 2600);
    },

    fmtBRL(v) {
        if (v === null || v === undefined || v === '') return '—';
        const n = Number(v);
        if (!Number.isFinite(n)) return '—';
        try { return new Intl.NumberFormat('pt-BR', { style: 'currency', currency: 'BRL' }).format(n); }
        catch (error) { return n.toFixed(2); }
    },
    fmtDate(s) { if (!s) return '—'; try { return gbFormatDateTime(new Date(s), { locale: 'pt-BR' }); } catch { return s; } },
    esc(s) { const d = document.createElement('div'); d.textContent = s == null ? '' : String(s); return d.innerHTML; }
});

(function() {
    const cb = () => { app.syncReportActions(); app.init(); };
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', cb);
    else cb();
})();
})(window.BankingApp);
