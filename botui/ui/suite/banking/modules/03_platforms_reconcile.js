
(function (app) {
'use strict';
Object.assign(app, {
    async loadPlatforms() {
        try {
            const data = await this.api('/api/banking/platforms');
            this.state.platforms = Array.isArray(data) ? data : (data.items || []);
            this.renderPlatforms();
        } catch (e) {
            const el = document.getElementById('platforms-grid');
            const message = this.errorText(e, 'banking-mvp-platform-load-failed', 'Failed to load platforms');
            if (el) el.innerHTML = '<div class="loading-row">' + this.esc(message) + '</div>';
        }
    },

    renderPlatforms() {
        const el = document.getElementById('platforms-grid');
        if (!el) return;
        const plats = this.state.platforms;
        if (!plats.length) { el.innerHTML = '<div class="empty-state"><p>' + this.esc(this.syncT('banking-platform-empty', 'No platforms configured')) + '</p></div>'; return; }
        const ordersLabel = window.gbT
            ? window.gbT('banking-view-orders', 'View platform orders')
            : 'View platform orders';
        el.innerHTML = plats.map(p => {
            const outcomeKey = this.syncOutcomeKey(p.sync_outcome);
            const outcome = this.syncOutcomeText(outcomeKey);
            const verified = p.last_verified_success
                ? this.fmtDate(p.last_verified_success)
                : this.syncT('banking-sync-never-verified', 'Not verified yet');
            const attempt = p.last_attempt ? this.fmtDate(p.last_attempt) : '—';
            const imported = p.last_imported_rows === null || p.last_imported_rows === undefined
                ? '—' : String(p.last_imported_rows);
            const reason = p.sync_error
                ? '<p class="banking-sync-detail" data-kind="error">' + this.esc(this.syncReasonText(p.sync_error)) + '</p>'
                : '';
            return `
            <div class="platform-card">
                <div class="platform-card-header">
                    <span class="platform-card-name">${this.esc(p.name)}</span>
                    <span class="badge ${p.status || 'unknown'}">${this.esc(p.status || '—')}</span>
                </div>
                <div class="platform-card-body">
                    <div class="platform-row"><span class="label">${this.esc(this.syncT('banking-sync-column-last-verified', 'Last verified sync'))}</span><span class="val">${this.esc(verified)}</span></div>
                    <div class="platform-row"><span class="label">${this.esc(this.syncT('banking-sync-column-last-attempt', 'Last attempt'))}</span><span class="val">${this.esc(attempt)}</span></div>
                    <div class="platform-row"><span class="label">${this.esc(this.syncT('banking-sync-column-state', 'Sync state'))}</span><span class="val"><span class="badge ${this.syncOutcomeClass(outcomeKey)}">${this.esc(outcome)}</span></span></div>
                    <div class="platform-row"><span class="label">${this.esc(this.syncT('banking-sync-column-imported-rows', 'Imported rows'))}</span><span class="val">${this.esc(imported)}</span></div>
                    <div class="platform-row"><span class="label">${this.esc(this.syncT('banking-platform-order-count', 'Order count'))}</span><span class="val">${p.order_count === null || p.order_count === undefined ? '—' : this.esc(p.order_count)}</span></div>
                    <div class="platform-row"><span class="label">${this.esc(this.syncT('banking-platform-revenue', 'Revenue'))}</span><span class="val">${this.fmtBRL(p.revenue)}</span></div>
                    <div class="platform-row"><span class="label">${this.esc(this.syncT('banking-platform-pending-orders', 'Pending orders'))}</span><span class="val">${p.pending_orders === null || p.pending_orders === undefined ? '—' : this.esc(p.pending_orders)}</span></div>
                    ${reason}
                </div>
                <div class="platform-actions">
                    <button onclick="BankingApp.syncPlatform('${p.id}')">${this.esc(this.syncT('banking-sync-now-action', 'Sync now'))}</button>
                    <button onclick="BankingApp.viewPlatformOrders('${p.id}')" title="${this.esc(ordersLabel)}" aria-label="${this.esc(ordersLabel)}">${this.esc(ordersLabel)}</button>
                </div>
            </div>`;
        }).join('');
    },

    async syncPlatform(id) {
        try {
            await this.api('/api/banking/platforms/' + id + '/sync', { method: 'PUT' });
            const message = this.syncT('banking-sync-platform-succeeded', 'Sync succeeded.');
            this.setSyncStatus('platforms-sync-status', message, 'success');
            this.toast(message);
        } catch (e) {
            const message = this.syncT('banking-sync-platform-failed', 'Sync failed: {reason}', {
                reason: this.syncReasonText(e && e.reason ? e.reason : '')
            });
            this.setSyncStatus('platforms-sync-status', message, 'error');
            this.toast(message);
        } finally {
            this.loadPlatforms();
        }
    },

    viewPlatformOrders(id) {
        // #3527: the scoped order view lives in modules/06_reconcile_compare.js.
        // There is no blocking toast and no redirect to an unscoped table.
        if (typeof this.openPlatformOrders === 'function') return this.openPlatformOrders(id);
        const panel = document.getElementById('banking-platform-orders');
        if (!panel) return;
        const message = window.gbT
            ? window.gbT('banking-order-unavailable', 'This platform does not expose a scoped order view. No unrelated transactions are shown.')
            : 'This platform does not expose a scoped order view. No unrelated transactions are shown.';
        panel.hidden = false;
        panel.setAttribute('data-state', 'unavailable');
        panel.innerHTML = '<p class="reconcile-compare-empty">' + this.esc(message) + '</p>';
    },

    async loadReconcile() {
        try {
            const data = await this.api('/api/banking/reconcile/pairs');
            const items = data.items || [];
            this.state.reconcilePairs = items;
            this.state.reconcileCounts = data.counts || null;
            this.renderReconcile();
        } catch (e) {
            const b = document.getElementById('bank-list'); const p = document.getElementById('plat-list');
            const message = this.errorText(e, 'banking-mvp-reconcile-load-failed', 'Failed to load reconciliation');
            if (b) b.innerHTML = '<div class="loading-row">' + this.esc(message) + '</div>';
            if (p) p.innerHTML = '<div class="loading-row">' + this.esc(message) + '</div>';
        }
    },

    reconcileReason(reason) {
        const known = {
            exact_reference: ['banking-reason-exact-reference', 'Exact reference match'],
            review_equal_amount: ['banking-reason-review-equal-amount', 'Equal amount — review required'],
            multiple_candidates: ['banking-reason-multiple-candidates', 'Multiple candidates — review required'],
            manual_confirmation: ['banking-compare-confirmed-state', 'Confirmed']
        };
        const pair = known[reason];
        if (!pair) return reason || '';
        return window.gbT ? (window.gbT(pair[0], pair[1]) || pair[1]) : pair[1];
    },

    renderReconcile() {
        const items = this.state.reconcilePairs || [];
        const bEl = document.getElementById('bank-unmatched-count');
        const pEl = document.getElementById('plat-unmatched-count');
        const counts = this.state.reconcileCounts;
        const unmatched = counts && counts.unmatched !== undefined
            ? counts.unmatched
            : items.filter(i => !i || !i.matched).length;
        const unmatchedLabel = window.gbT
            ? window.gbT('banking-unmatched-count', '{count} unmatched', { count: unmatched })
            : (unmatched + ' unmatched');
        if (bEl) bEl.textContent = unmatchedLabel;
        if (pEl) pEl.textContent = unmatchedLabel;
        const hasSide = items.some(i => i && (i.side === 'bank' || i.side === 'platform'));
        const referenceLabel = window.gbT ? window.gbT('banking-compare-reference', 'Source reference') : 'Source reference';
        const reasonLabel = window.gbT ? window.gbT('banking-compare-reason', 'Review reason') : 'Review reason';
        const reviewLabel = window.gbT ? window.gbT('banking-review-required', 'Review required') : 'Review required';
        const renderList = (containerId) => {
            const el = document.getElementById(containerId);
            if (!el) return;
            const isBank = containerId === 'bank-list';
            const sideItems = items.filter(i => {
                if (!i || i.matched) return false;
                if (!hasSide) return true;
                return isBank ? i.side === 'bank' : i.side === 'platform';
            });
            if (!sideItems.length) {
                const eligible = counts && counts.eligible !== undefined ? Number(counts.eligible) : null;
                const hasRowsForSide = hasSide
                    ? items.some(i => i && i.side === (isBank ? 'bank' : 'platform'))
                    : items.length > 0;
                const emptyMessage = eligible === 0
                    ? (window.gbT ? window.gbT('banking-reconcile-none', 'No transactions to reconcile') : 'No transactions to reconcile')
                    : (items.length === 0
                        ? (window.gbT ? window.gbT('banking-reconcile-unavailable', 'Reconciliation results are unavailable. Reload to verify matches.') : 'Reconciliation results are unavailable. Reload to verify matches.')
                        : (!hasRowsForSide
                            ? (window.gbT ? window.gbT('banking-reconcile-none', 'No transactions to reconcile') : 'No transactions to reconcile')
                            : (window.gbT ? window.gbT('banking-reconcile-all-matched', 'All matched!') : 'All matched!')));
                el.innerHTML = '<div class="empty-state"><p>' + this.esc(emptyMessage) + '</p></div>';
                return;
            }
            const selected = isBank ? this.state.selectedBank : this.state.selectedPlat;
            const type = isBank ? 'bank' : 'plat';
            el.innerHTML = sideItems.map(i => {
                const ref = i.external_reference || i.reference || '';
                const reason = i.match_reason || i.reason || '';
                return `
                <div class="reconcile-item${String(selected) === String(i.id) ? ' selected' : ''}" data-id="${i.id}" data-side="${type}" role="button" tabindex="0" aria-pressed="${String(selected) === String(i.id) ? 'true' : 'false'}" onclick="BankingApp.selectItem('${type}','${i.id}',this)">
                    <div class="reconcile-item-top">
                        <span class="reconcile-item-desc">${this.esc(i.description || i.order_id || '-')}</span>
                        <span class="reconcile-item-amount">${this.fmtBRL(parseFloat(i.amount)||0)}</span>
                    </div>
                    <div class="reconcile-item-bottom">
                        <span>${this.esc(i.date || '-')}</span>
                        <span>${this.esc(i.platform || i.source || '-')}</span>
                    </div>
                    ${ref ? `<span class="reconcile-item-ref">${this.esc(referenceLabel + ': ' + ref)}</span>` : ''}
                    ${reason ? `<span class="reconcile-item-reason">${this.esc(reasonLabel + ': ' + this.reconcileReason(reason))}</span>` : ''}
                    ${i.review_required ? `<span class="badge pending">${this.esc(reviewLabel)}</span>` : ''}
                </div>
            `;
            }).join('');
        };
        renderList('bank-list');
        renderList('plat-list');
    },

    selectItem(type, id, el) {
        const parent = el.closest('.reconcile-list');
        parent.querySelectorAll('.reconcile-item').forEach(i => i.classList.remove('selected'));
        el.classList.add('selected');
        if (type === 'bank') this.state.selectedBank = id;
        else this.state.selectedPlat = id;
    },

    async autoMatch() {
        const status = document.getElementById('reconcile-status');
        this.setSyncStatus(status, this.syncT('banking-mvp-reconcile-running', 'Running reconciliation…'), '');
        try {
            const result = await this.api('/api/banking/reconcile', { method: 'POST' });
            this.state.reconcileResult = result || null;
            const matched = Number(result && result.matched || 0);
            const unmatched = Number(result && result.unmatched || 0);
            const period = result && result.period ? String(result.period) : '';
            const lastRun = document.getElementById('reconcile-last-run');
            if (lastRun) {
                lastRun.textContent = [
                    period,
                    this.syncT('banking-mvp-reconcile-matched', '{matched} matched', { matched: String(matched) }),
                    this.syncT('banking-mvp-reconcile-unmatched', '{unmatched} unmatched', { unmatched: String(unmatched) })
                ].filter(Boolean).join(' · ');
            }
            const message = this.syncT(
                'banking-mvp-reconcile-succeeded',
                'Reconciliation finished: {matched} matched, {unmatched} unmatched.',
                { matched: String(matched), unmatched: String(unmatched) }
            );
            this.setSyncStatus(status, message, 'success');
            this.toast(message);
            this.loadReconcile();
            this.loadStats();
            if (typeof this.loadReports === 'function') this.loadReports();
        } catch (e) {
            const message = this.errorText(e, 'banking-mvp-reconcile-failed', 'Auto-match failed: {reason}', {
                reason: e && (e.reason || e.message) ? String(e.reason || e.message) : ''
            });
            this.setSyncStatus(status, message, 'error');
            this.toast(message);
        }
    },

    async manualMatch() {
        const { selectedBank, selectedPlat } = this.state;
        if (!selectedBank || !selectedPlat) {
            this.toast(this.syncT('banking-mvp-select-both', 'Select one item from each side'));
            return;
        }
        try {
            const res = await fetch('/api/banking/reconcile/match', {
                method: 'POST',
                headers: this.authHeaders({ 'Content-Type': 'application/json' }),
                body: JSON.stringify({ bank_id: selectedBank, platform_id: selectedPlat })
            });
            if (!res.ok) {
                const body = await res.json().catch(() => ({}));
                const err = new Error(body.error || ('HTTP ' + res.status));
                err.status = res.status;
                err.reason = body.reason || body.error || '';
                throw err;
            }
            this.state.selectedBank = null; this.state.selectedPlat = null;
            this.loadReconcile();
        } catch (e) {
            // Keep both sides selected so the user can retry the rejected match.
            const message = this.errorText(e, 'banking-mvp-match-failed', 'Match failed: {reason}', {
                reason: e && e.message ? e.message : ''
            });
            this.toast(message);
            this.renderReconcile();
        }
    }
});
})(window.BankingApp);
