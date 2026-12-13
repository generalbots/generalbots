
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
            if (el) el.innerHTML = '<div class="loading-row">Failed to load platforms</div>';
        }
    },

    renderPlatforms() {
        const el = document.getElementById('platforms-grid');
        if (!el) return;
        const plats = this.state.platforms;
        if (!plats.length) { el.innerHTML = '<div class="empty-state"><p>No platforms configured</p></div>'; return; }
        const ordersLabel = window.gbT
            ? window.gbT('banking-view-orders', 'View platform orders')
            : 'View platform orders';
        el.innerHTML = plats.map(p => `
            <div class="platform-card">
                <div class="platform-card-header">
                    <span class="platform-card-name">${this.esc(p.name)}</span>
                    <span class="badge ${p.status || 'unknown'}">${this.esc(p.status || '—')}</span>
                </div>
                <div class="platform-card-body">
                    <div class="platform-row"><span class="label">Last Sync</span><span class="val">${this.esc(p.last_sync || '—')}</span></div>
                    <div class="platform-row"><span class="label">Order Count</span><span class="val">${p.order_count === null || p.order_count === undefined ? '—' : this.esc(p.order_count)}</span></div>
                    <div class="platform-row"><span class="label">Revenue</span><span class="val">${this.fmtBRL(p.revenue)}</span></div>
                    <div class="platform-row"><span class="label">Pending Orders</span><span class="val">${p.pending_orders === null || p.pending_orders === undefined ? '—' : this.esc(p.pending_orders)}</span></div>
                </div>
                <div class="platform-actions">
                    <button onclick="BankingApp.syncPlatform('${p.id}')">Sync Now</button>
                    <button onclick="BankingApp.viewPlatformOrders('${p.id}')" title="${this.esc(ordersLabel)}" aria-label="${this.esc(ordersLabel)}">${this.esc(ordersLabel)}</button>
                </div>
            </div>
        `).join('');
    },

    async syncPlatform(id) {
        try { await this.api('/api/banking/platforms/' + id + '/sync', { method: 'PUT' }); this.loadPlatforms(); }
        catch (e) { this.toast('Sync failed: ' + e.message); }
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
            this.renderReconcile();
        } catch (e) {
            const b = document.getElementById('bank-list'); const p = document.getElementById('plat-list');
            if (b) b.innerHTML = '<div class="loading-row">Failed to load</div>';
            if (p) p.innerHTML = '<div class="loading-row">Failed to load</div>';
        }
    },

    renderReconcile() {
        const items = this.state.reconcilePairs;
        const bEl = document.getElementById('bank-unmatched-count');
        const pEl = document.getElementById('plat-unmatched-count');
        const unmatched = items.filter(i => !i || !i.matched).length;
        if (bEl) bEl.textContent = unmatched + ' unmatched';
        if (pEl) pEl.textContent = unmatched + ' unmatched';
        const renderList = (containerId) => {
            const el = document.getElementById(containerId);
            if (!el) return;
            const sideItems = items.filter(i => i && !i.matched);
            if (!sideItems.length) { el.innerHTML = '<div class="empty-state"><p>All matched!</p></div>'; return; }
            const isBank = containerId === 'bank-list';
            const selected = isBank ? this.state.selectedBank : this.state.selectedPlat;
            const type = isBank ? 'bank' : 'plat';
            el.innerHTML = sideItems.map(i => `
                <div class="reconcile-item${String(selected) === String(i.id) ? ' selected' : ''}" data-id="${i.id}" data-side="${type}" role="button" tabindex="0" aria-pressed="${String(selected) === String(i.id) ? 'true' : 'false'}" onclick="BankingApp.selectItem('${type}','${i.id}',this)">
                    <div class="reconcile-item-top">
                        <span class="reconcile-item-desc">${this.esc(i.description || i.order_id || '-')}</span>
                        <span class="reconcile-item-amount">${this.fmtBRL(parseFloat(i.amount)||0)}</span>
                    </div>
                    <div class="reconcile-item-bottom">
                        <span>${this.esc(i.date || '-')}</span>
                        <span>${this.esc(i.platform || i.source || '-')}</span>
                    </div>
                </div>
            `).join('');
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
        try { await this.api('/api/banking/reconcile', { method: 'POST' }); this.loadReconcile(); this.loadStats(); }
        catch (e) { this.toast('Auto-match failed: ' + e.message); }
    },

    async manualMatch() {
        const { selectedBank, selectedPlat } = this.state;
        if (!selectedBank || !selectedPlat) { this.toast('Select one item from each side'); return; }
        try {
            const res = await fetch('/api/banking/reconcile/match', {
                method: 'POST',
                headers: this.authHeaders({ 'Content-Type': 'application/json' }),
                body: JSON.stringify({ bank_id: selectedBank, platform_id: selectedPlat })
            });
            if (!res.ok) {
                const body = await res.json().catch(() => ({}));
                throw new Error(body.error || ('HTTP ' + res.status));
            }
            this.state.selectedBank = null; this.state.selectedPlat = null;
            this.loadReconcile();
        } catch (e) {
            // Keep both sides selected so the user can retry the rejected match.
            this.toast('Match failed: ' + e.message);
            this.renderReconcile();
        }
    }
});
})(window.BankingApp);
