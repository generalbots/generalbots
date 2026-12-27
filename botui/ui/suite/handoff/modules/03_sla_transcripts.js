
(function (app) {
'use strict';
const t = app.t;

Object.assign(app, {
    async loadSLA() {
        try {
            const sla = await this.api('/api/handoff/sla');
            this.state.sla = sla || {};
            this.renderSLA(this.state.sla);
            this.renderStats();
        } catch (e) {
            if (e.status === 401) return;
            const grid = document.getElementById('sla-grid');
            if (grid) {
                grid.innerHTML = '<div class="empty-state" role="alert"><p>' +
                    this.esc(t('handoff-sla-error', 'SLA unavailable: {error}', { error: e.message })) + '</p></div>';
            }
        }
    },

    _slaCard(title, value, target, detail) {
        const hasNumericValue = typeof value === 'number' ||
            (typeof value === 'string' && value.trim() !== '');
        const percentage = Number(value);
        if (!hasNumericValue || !Number.isFinite(percentage) || percentage < 0 || percentage > 100) {
            return `<article class="handoff-sla-card handoff-sla-card--warn">
                <h3>${this.esc(title)}</h3>
                <p class="handoff-sla-percentage">—</p>
                <small>${this.esc(t('handoff-sla-no-data', 'No resolved conversations yet'))}</small>
            </article>`;
        }
        const ok = percentage >= target;
        return `<article class="handoff-sla-card ${ok ? 'handoff-sla-card--ok' : 'handoff-sla-card--warn'}">
            <h3>${this.esc(title)}</h3>
            <p class="handoff-sla-percentage">${percentage}%</p>
            <small>${this.esc(detail || '')}</small>
        </article>`;
    },

    renderSLA(sla) {
        const grid = document.getElementById('sla-grid');
        if (!grid) return;
        grid.innerHTML =
            this._slaCard(t('handoff-sla-first-response', 'First response < 30s'), sla.first_response_pct, 95,
                t('handoff-sla-target', 'Target {target}%', { target: 95 })) +
            this._slaCard(t('handoff-sla-resolution', 'Resolution < 4h'), sla.resolution_pct, 90,
                t('handoff-sla-target', 'Target {target}%', { target: 90 })) +
            this._slaCard(t('handoff-sla-csat', 'CSAT > 4.0'), sla.csat_pct, 85,
                t('handoff-sla-target', 'Target {target}%', { target: 85 }));

        const body = document.getElementById('sla-breach-body');
        if (!body) return;
        const breaches = sla.breaches || [];
        body.innerHTML = breaches.length ? breaches.map(row => `
            <tr>
                <td>${this.esc(String(row.id).slice(0, 8))}</td>
                <td>${this.esc(row.user_name || '')}</td>
                <td>—</td>
                <td>${this.esc(row.channel || '')}</td>
                <td>${this.fmtTime(row.elapsed_seconds || 0)}</td>
                <td>${this.esc(t('handoff-sla-first-response-short', 'First response'))}</td>
                <td><span class="badge disconnected">${this.esc(t('handoff-sla-breached', 'Breached'))}</span></td>
            </tr>`).join('')
            : '<tr><td colspan="7" class="empty-state"><p>' + this.esc(t('handoff-sla-no-breaches', 'No active SLA breaches')) + '</p></td></tr>';
    },

    async loadTranscripts() {
        try {
            const data = await this.api('/api/handoff/transcripts');
            this.state.transcripts = Array.isArray(data) ? data : [];
            this.renderTranscripts(this.state.transcripts);
        } catch (e) {
            if (e.status === 401) return;
            this.state.transcripts = [];
            const body = document.getElementById('transcripts-body');
            if (body) {
                body.innerHTML = '<tr><td colspan="8" class="empty-state" role="alert"><p>' +
                    this.esc(t('handoff-transcripts-error', 'Transcripts unavailable: {error}', { error: e.message })) + '</p></td></tr>';
            }
        }
    },

    renderTranscripts(items) {
        const body = document.getElementById('transcripts-body');
        if (!body) return;
        if (!items.length) {
            body.innerHTML = '<tr><td colspan="8" class="empty-state"><p>' +
                this.esc(t('handoff-transcripts-empty', 'No transcripts yet. Resolve a conversation to store one.')) + '</p></td></tr>';
            return;
        }
        body.innerHTML = items.map(row => `
            <tr>
                <td>${this.esc((row.created_at || '').slice(0, 10))}</td>
                <td>${this.esc(row.customer || '')}</td>
                <td>${this.esc(row.agent || '')}</td>
                <td>${this.esc(row.channel || '')}</td>
                <td>${this.fmtTime(row.duration_seconds)}</td>
                <td>${row.messages || 0}</td>
                <td>${this.esc(row.outcome || '')}</td>
                <td><button class="btn-sm" data-transcript-view="${this.esc(row.id)}">${this.esc(t('action-view', 'View'))}</button></td>
            </tr>`).join('');
    },

    applyTranscriptFilter() {
        const term = ((document.getElementById('transcriptSearch') || {}).value || '').toLowerCase();
        const list = (this.state.transcripts || []).filter(row =>
            !term || [row.customer, row.agent, row.outcome, row.channel].join(' ').toLowerCase().includes(term));
        this.renderTranscripts(list);
    },

    async viewTranscript(id) {
        const modal = document.getElementById('handoffTranscriptModal');
        const title = document.getElementById('transcript-title');
        const meta = document.getElementById('transcript-meta');
        const thread = document.getElementById('transcript-thread');
        if (modal) modal.style.display = 'flex';
        if (title) title.textContent = t('handoff-transcript', 'Transcript');
        if (meta) meta.textContent = t('xrm-loading', 'Loading…');
        if (thread) thread.innerHTML = '';
        try {
            const row = await this.api('/api/handoff/transcripts/' + encodeURIComponent(id));
            if (meta) {
                meta.textContent = [row.customer, row.agent, row.channel,
                    this.fmtTime(row.duration_seconds), row.outcome].filter(Boolean).join(' · ');
            }
            const messages = Array.isArray(row.messages_json) ? row.messages_json : [];
            if (!thread) return;
            if (!messages.length) {
                thread.innerHTML = '<div class="empty-state"><p>' +
                    this.esc(t('handoff-transcript-empty', 'No message snapshot was stored for this transcript.')) + '</p></div>';
            } else {
                thread.innerHTML = messages.map(m => `
                    <div class="handoff-message handoff-message--${m.role <= 1 ? 'customer' : 'agent'}">
                        <span class="handoff-message-author">${this.esc(m.role <= 1 ? t('handoff-customer', 'Customer') : t('handoff-agent', 'Agent'))}</span>
                        <div class="handoff-message-body">${this.esc(m.content)}</div>
                        <span class="handoff-message-time">${this.esc((m.created_at || '').slice(11, 16))}</span>
                    </div>`).join('');
            }
            const events = (Array.isArray(row.events) ? row.events : []).filter(function (event) {
                return event && (event.kind === 'transferred' ||
                    (event.kind === 'assigned' && event.payload &&
                        Object.prototype.hasOwnProperty.call(event.payload, 'from_agent_id')));
            });
            events.forEach(function (event) {
                const payload = event.payload || {};
                const line = document.createElement('div');
                line.className = 'handoff-message handoff-timeline-event';
                line.setAttribute('data-transfer-event', String(event.id || ''));
                line.innerHTML = '<span class="handoff-message-author">' +
                    this.esc(t('handoff-timeline-transfer', 'Transfer event')) + '</span>' +
                    '<div class="handoff-message-body">' + this.esc(t('handoff-state-accepted', 'Accepted')) +
                    ' · ' + this.esc(payload.agent_name || payload.agent_id || '—') +
                    ' · ' + this.esc(row.channel || '') +
                    (payload.reason ? ' · ' + this.esc(payload.reason) : '') + '</div>' +
                    '<span class="handoff-message-time">' +
                    this.esc((event.created_at || '').slice(11, 16)) + '</span>';
                if (thread) thread.appendChild(line);
            }, this);
            if (row.notes) {
                const notes = document.createElement('p');
                notes.className = 'transcript-notes';
                notes.textContent = t('handoff-transcript-notes', 'Resolution notes') + ': ' + row.notes;
                thread.appendChild(notes);
            }
        } catch (e) {
            if (meta) meta.textContent = '';
            if (thread) thread.innerHTML = '<div class="empty-state" role="alert"><p>' +
                this.esc(t('handoff-transcript-error', 'Transcript unavailable: {error}', { error: e.message })) + '</p></div>';
        }
    },

    closeTranscript() {
        const modal = document.getElementById('handoffTranscriptModal');
        if (modal) modal.style.display = 'none';
    },

    async loadDeflection() {
        try {
            const data = await this.api('/api/handoff/deflection');
            const items = Array.isArray(data) ? data : [];
            const body = document.getElementById('deflection-body');
            if (!body) return;
            body.innerHTML = items.length ? items.map(row => `
                <tr>
                    <td>${this.esc(row.reason)}</td>
                    <td>${row.count || 0}</td>
                    <td>—</td>
                </tr>`).join('')
                : '<tr><td colspan="3" class="empty-state"><p>' + this.esc(t('handoff-deflection-empty', 'No deflection data')) + '</p></td></tr>';
        } catch (e) {
            if (e.status === 401) return;
            const body = document.getElementById('deflection-body');
            if (body) body.innerHTML = '<tr><td colspan="3" class="empty-state"><p>' + this.esc(t('handoff-deflection-error', 'Deflection data unavailable')) + '</p></td></tr>';
        }
    }
});

// Transcript list and modal are rendered with innerHTML, so delegate the
// clicks instead of re-binding after every refresh.
document.addEventListener('click', (event) => {
    const target = event.target;
    if (!target || !target.closest) return;
    const view = target.closest('[data-transcript-view]');
    if (view) {
        event.preventDefault();
        app.viewTranscript(view.getAttribute('data-transcript-view'));
        return;
    }
    if (target.closest('[data-transcript-close]')) {
        event.preventDefault();
        app.closeTranscript();
    }
});
})(window.HandoffApp);
