
(function (app) {
'use strict';
const t = app.t;

function validCsatRows(rows) {
    return (Array.isArray(rows) ? rows : []).filter(row => row && typeof row === 'object')
        .map(row => {
            const source = row.rating;
            if (typeof source !== 'number' && typeof source !== 'string') return null;
            if (typeof source === 'string' && !source.trim()) return null;
            const rating = Number(source);
            if (!Number.isInteger(rating) || rating < 1 || rating > 5) return null;
            return Object.assign({}, row, { rating });
        }).filter(Boolean);
}

Object.assign(app, {
    async loadAnalytics() {
        try {
            const data = await this.api('/api/handoff/analytics');
            this.state.analytics = Array.isArray(data) ? data : [];
            this.renderAnalytics();
        } catch (e) {
            if (e.status === 401) return;
            const host = document.getElementById('analytics-cards');
            if (host) {
                host.innerHTML = '<div class="empty-state" role="alert"><p>' +
                    this.esc(t('handoff-analytics-error', 'Analytics unavailable: {error}', { error: e.message })) + '</p></div>';
            }
        }
    },

    renderAnalytics() {
        const rows = this.state.analytics || [];
        const host = document.getElementById('analytics-cards');
        if (!host) return;
        if (!rows.length) {
            host.innerHTML = '<div class="empty-state"><p>' +
                this.esc(t('handoff-analytics-empty', 'No resolved conversations yet — analytics appears after the first transcript.')) + '</p></div>';
            return;
        }
        const totalTransfers = rows.reduce((sum, row) => sum + (row.total_transfers || 0), 0);
        const avgWait = rows.reduce((sum, row) => sum + (row.avg_wait_seconds || 0), 0) / rows.length;
        const avgHandle = rows.reduce((sum, row) => sum + (row.avg_handle_seconds || 0), 0) / rows.length;
        const satisfaction = rows[0] && rows[0].satisfaction_avg ? parseFloat(rows[0].satisfaction_avg) : 0;
        host.innerHTML = `
            <div class="analytics-card">
                <span class="analytics-card-title">${this.esc(t('handoff-analytics-transfers', 'Transfers (stored)'))}</span>
                <span class="analytics-card-value accent">${totalTransfers}</span>
                <span class="analytics-card-detail">${this.esc(t('handoff-analytics-periods', '{count} days with activity', { count: rows.length }))}</span>
            </div>
            <div class="analytics-card">
                <span class="analytics-card-title">${this.esc(t('handoff-analytics-avg-wait', 'Avg wait before an agent'))}</span>
                <span class="analytics-card-value">${this.fmtTime(avgWait)}</span>
            </div>
            <div class="analytics-card">
                <span class="analytics-card-title">${this.esc(t('handoff-analytics-avg-handle', 'Avg handling time'))}</span>
                <span class="analytics-card-value success">${this.fmtTime(avgHandle)}</span>
            </div>
            <div class="analytics-card">
                <span class="analytics-card-title">${this.esc(t('handoff-analytics-satisfaction', 'Satisfaction'))}</span>
                <span class="analytics-card-value">${satisfaction ? satisfaction.toFixed(1) : '—'}</span>
            </div>`;
    },

    async loadChannels() {
        try {
            const data = await this.api('/api/handoff/channels');
            this.state.channels = Array.isArray(data) ? data : [];
            this.renderChannels();
        } catch (e) {
            if (e.status === 401) return;
            this.state.channels = [];
            const grid = document.getElementById('channels-grid');
            if (grid) {
                grid.innerHTML = '<div class="empty-state" role="alert"><p>' +
                    this.esc(t('handoff-channels-error', 'Channels unavailable: {error}', { error: e.message })) + '</p></div>';
            }
        }
    },

    renderChannels() {
        const channels = this.state.channels || [];
        const grid = document.getElementById('channels-grid');
        if (!grid) return;
        if (!channels.length) {
            grid.innerHTML = '<div class="empty-state"><p>' +
                this.esc(t('handoff-channels-empty', 'No channels yet. A channel appears when a handoff arrives from chat.')) + '</p></div>';
            return;
        }
        grid.innerHTML = channels.map(ch => {
            const active = ch.status === 'active';
            return `
            <div class="channel-card">
                <div class="channel-card-header">
                    <span class="channel-card-name">${this.esc(ch.name || ch.kind || 'chat')}</span>
                    <span class="badge ${active ? 'connected' : 'disconnected'}">${this.esc(active ? t('handoff-channel-active', 'Active') : ch.status)}</span>
                </div>
                <div class="channel-card-body">
                    <div class="channel-row"><span class="ch-label">${this.esc(t('handoff-channel-waiting', 'Waiting'))}</span><span class="ch-val">${ch.pending || 0}</span></div>
                    <div class="channel-row"><span class="ch-label">${this.esc(t('handoff-channel-agents', 'Agents'))}</span><span class="ch-val">${ch.active_agents || 0}</span></div>
                    <div class="channel-row"><span class="ch-label">${this.esc(t('handoff-channel-kind', 'Kind'))}</span><span class="ch-val">${this.esc(ch.kind || 'chat')}</span></div>
                    <div class="channel-row"><span class="ch-label">${this.esc(t('handoff-channel-source', 'Source'))}</span><span class="ch-val">${this.esc(ch.derived ? t('handoff-channel-derived', 'from queue') : t('handoff-channel-configured', 'configured'))}</span></div>
                </div>
            </div>`;
        }).join('');
    },

    async loadCSAT() {
        try {
            const data = await this.api('/api/handoff/csat');
            this.state.csat = Array.isArray(data) ? data : [];
            this.renderCSAT();
            this.renderCsatTable();
        } catch (e) {
            if (e.status === 401) return;
            this.state.csat = [];
            const grid = document.getElementById('csat-grid');
            if (grid) {
                grid.innerHTML = '<div class="empty-state" role="alert"><p>' +
                    this.esc(t('handoff-csat-error', 'CSAT unavailable: {error}', { error: e.message })) + '</p></div>';
            }
        }
    },

    renderCSAT() {
        const ratings = validCsatRows(this.state.csat);
        const grid = document.getElementById('csat-grid');
        if (!grid) return;
        const total = ratings.length;
        const average = total ? ratings.reduce((sum, row) => sum + (row.rating || 0), 0) / total : 0;
        const solved = total ? ratings.filter(row => row.rating >= 4).length : 0;
        grid.innerHTML = `
            <div class="csat-score-card">
                <span class="csat-score-label">${this.esc(t('handoff-csat-overall', 'Overall score'))}</span>
                <div class="csat-score-value">${total ? average.toFixed(1) : '—'}</div>
                <span class="csat-score-label">${this.esc(t('handoff-csat-count', '{count} ratings', { count: total }))}</span>
            </div>
            <div class="csat-score-card">
                <span class="csat-score-label">${this.esc(t('handoff-csat-positive', 'Rated 4 or 5'))}</span>
                <div class="csat-score-value" style="color:var(--id-success)">${total ? Math.round(solved * 100 / total) + '%' : '—'}</div>
                <span class="csat-score-label">${this.esc(t('handoff-csat-helpfulness', 'Helpfulness'))}</span>
            </div>
            <div class="csat-score-card">
                <span class="csat-score-label">${this.esc(t('handoff-csat-responses', 'Responses'))}</span>
                <div class="csat-score-value" style="color:var(--id-accent-text)">${total}</div>
                <span class="csat-score-label">${this.esc(t('handoff-csat-collected', 'Collected at resolve'))}</span>
            </div>
            <div class="csat-ratings">
                <h3 class="csat-ratings-title">${this.esc(t('handoff-csat-recent', 'Recent ratings'))}</h3>
                ${!total ? '<div class="empty-state"><p>' + this.esc(t('handoff-csat-empty', 'No ratings yet')) + '</p></div>' : ratings.slice(0, 10).map(row => `
                    <div class="csat-rating-item">
                        <div class="csat-rating-stars">${this.renderStars(row.rating || 0)}</div>
                        <div class="csat-rating-body">
                            <span class="csat-rating-comment">${this.esc(row.comment || t('handoff-csat-no-comment', 'No comment'))}</span>
                            <span class="csat-rating-meta">${this.esc(row.customer || row.agent || '')} · ${this.esc((row.submitted_at || '').slice(0, 10))}</span>
                        </div>
                    </div>`).join('')}
            </div>`;
    },

    renderCsatTable() {
        const rows = validCsatRows(this.state.csat);
        const body = document.getElementById('csat-body');
        if (!body) return;
        body.innerHTML = rows.length ? rows.map(row => `
            <tr>
                <td>${this.esc((row.submitted_at || '').slice(0, 10))}</td>
                <td>${this.esc(row.customer || '—')}</td>
                <td>${this.esc(row.agent || '—')}</td>
                <td>${this.esc(row.channel || '—')}</td>
                <td>${row.rating || 0} / 5</td>
                <td>${this.esc(row.comment || t('handoff-csat-no-comment', 'No comment'))}</td>
            </tr>`).join('')
            : '<tr><td colspan="6" class="empty-state"><p>' + this.esc(t('handoff-csat-empty', 'No ratings yet')) + '</p></td></tr>';
    },

    renderStars(score) {
        return Array.from({ length: 5 }, (_, i) =>
            `<svg class="csat-star ${i < score ? '' : 'empty'}" width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/></svg>`
        ).join('');
    },

    async loadAnalyticsCharts() {
        try {
            const data = await this.api('/api/handoff/analytics');
            const rows = Array.isArray(data) ? data : [];
            const el = document.getElementById('analytics-charts');
            if (!el) return;
            if (!rows.length) {
                el.innerHTML = '<div class="empty-state"><p>' +
                    this.esc(t('handoff-analytics-empty', 'No resolved conversations yet — analytics appears after the first transcript.')) + '</p></div>';
                return;
            }
            el.innerHTML = rows.slice(0, 14).map(row => `
                <div class="analytics-card">
                    <span class="analytics-card-title">${this.esc(row.period)}</span>
                    <span class="analytics-card-value accent">${row.total_transfers || 0}</span>
                    <span class="analytics-card-detail">${this.esc(t('handoff-analytics-day-detail', 'wait {wait} · handle {handle}', { wait: this.fmtTime(row.avg_wait_seconds), handle: this.fmtTime(row.avg_handle_seconds) }))}</span>
                </div>`).join('');
        } catch (e) {
            if (e.status === 401) return;
            const el = document.getElementById('analytics-charts');
            if (el) el.innerHTML = '<div class="empty-state"><p>' + this.esc(t('handoff-analytics-error', 'Analytics unavailable: {error}', { error: e.message })) + '</p></div>';
        }
    }
});
})(window.HandoffApp);
