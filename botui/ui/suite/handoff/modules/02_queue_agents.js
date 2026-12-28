
(function (app) {
'use strict';
const t = app.t;
let queueLoadSequence = 0;

function waitSeconds(value) {
    const seconds = Number(value);
    return Number.isFinite(seconds) && seconds > 0 ? seconds : 0;
}

Object.assign(app, {
    async loadQueue() {
        const sequence = ++queueLoadSequence;
        try {
            const data = await this.api('/api/handoff/queue');
            if (sequence !== queueLoadSequence) return;
            if (!Array.isArray(data)) throw new Error(t('error-unknown', 'An unknown error occurred.'));
            this.state.queueError = false;
            this.state.queue = data;
            if (this.state.current) {
                const current = data.find(item => item.id === this.state.current.id);
                if (!current) this.closeConversation();
                else {
                    this.state.current = current;
                    this.renderConversationContext?.(current);
                }
            }
            this.renderQueue();
        } catch (e) {
            if (sequence !== queueLoadSequence) return;
            this.state.queueError = true;
            this.state.queue = [];
            if (this.state.current) this.closeConversation();
            const summary = document.getElementById('queue-summary');
            if (summary) summary.textContent = '';
            this.renderStats();
            if (e.status === 401) return;
            const list = document.getElementById('queue-list');
            if (list) {
                const detail = e.status === 403
                    ? t('error-permission-denied', "You don't have permission to perform this action.")
                    : e.message;
                list.innerHTML = '<div class="empty-state" role="alert"><p>' +
                    this.esc(t('handoff-queue-error', 'The queue could not be loaded: {error}', { error: detail })) +
                    '</p><button class="btn-sm" data-handoff-retry-queue>' + this.esc(t('action-retry', 'Retry')) + '</button></div>';
            }
        }
    },

    renderStats() {
        const queue = this.state.queue || [];
        const pending = queue.filter(q => q.status === 'queued' || q.status === 'pending' || q.status === 'requested');
        const active = queue.filter(q => q.status === 'assigned' || q.status === 'accepted');
        const available = (this.state.agents || []).filter(a => a.status === 'available');
        const avgWait = queue.length ? queue.reduce((sum, q) => sum + waitSeconds(q.wait_seconds), 0) / queue.length : 0;
        const set = (id, value) => { const el = document.getElementById(id); if (el) el.textContent = value; };
        set('stat-active', active.length);
        set('stat-queue', pending.length);
        set('stat-agents', available.length);
        set('stat-wait', Math.round(avgWait));
        if (this.state.sla) set('stat-csat', this.state.sla.csat_pct == null ? '—' : this.state.sla.csat_pct + '%');
    },

    renderQueue() {
        // Agent refreshes and filters must preserve the queue failure until retry.
        if (this.state.queueError) return;
        const queue = this._filteredQueue();
        const pending = queue.filter(q => q.status === 'queued' || q.status === 'pending' || q.status === 'requested');
        const avgWait = queue.length ? queue.reduce((sum, q) => sum + waitSeconds(q.wait_seconds), 0) / queue.length : 0;
        const longest = queue.reduce((max, q) => Math.max(max, waitSeconds(q.wait_seconds)), 0);
        const summary = document.getElementById('queue-summary');
        if (summary) {
            summary.innerHTML = `
                <div class="summary-card"><span class="label">${this.esc(t('handoff-summary-pending', 'Pending transfers'))}</span><span class="value accent">${pending.length}</span></div>
                <div class="summary-card"><span class="label">${this.esc(t('handoff-summary-total', 'Total in queue'))}</span><span class="value">${queue.length}</span></div>
                <div class="summary-card"><span class="label">${this.esc(t('handoff-summary-avg-wait', 'Avg wait time'))}</span><span class="value">${this.fmtTime(avgWait)}</span></div>
                <div class="summary-card"><span class="label">${this.esc(t('handoff-summary-longest', 'Longest wait'))}</span><span class="value warning">${this.fmtTime(longest)}</span></div>`;
        }
        this.renderStats();

        const container = document.getElementById('queue-list');
        if (!container) return;
        if (!queue.length) {
            container.innerHTML = '<div class="empty-state"><p>' +
                this.esc(t('handoff-queue-empty-title', 'No open handoffs')) + '</p><p>' +
                this.esc(t('handoff-queue-empty-desc', 'When a customer asks for a person in chat (TRANSFER TO HUMAN) or an agent escalates a conversation, it appears here.')) +
                '</p></div>';
            return;
        }

        container.innerHTML = queue.map(q => {
            const statusClass = q.status === 'assigned' || q.status === 'accepted' ? 'connected' : 'disconnected';
            const claimed = q.agent_name || q.agent_id;
            const claimLabel = claimed
                ? this.esc(t('handoff-claimed-by', 'Assigned to {agent}', { agent: q.agent_name || q.agent_id }))
                : this.esc(t('handoff-unassigned', 'Unassigned'));
            return `
                <div class="handoff-item" data-queue-id="${this.esc(q.id)}">
                    <div class="handoff-item-body">
                        <div class="handoff-item-header">
                            <span class="handoff-item-title">${this.esc(q.user_name || t('handoff-unknown-customer', 'Unknown customer'))}</span>
                            <span class="handoff-item-channel">${this.esc(q.channel || 'chat')}</span>
                            <span class="badge ${statusClass}">${this.esc(q.status)}</span>
                        </div>
                        <div class="handoff-item-preview">${this.esc(q.topic || q.last_message || t('handoff-no-topic', 'No topic recorded'))}</div>
                        <div class="handoff-item-meta">
                            <span>${this.esc(t('handoff-wait', 'Wait'))}: ${this.fmtTime(waitSeconds(q.wait_seconds))}</span>
                            <span>${this.esc(t('handoff-priority', 'Priority'))}: ${this.esc(q.priority || 'normal')}</span>
                            <span>${claimLabel}</span>
                            <span>${this.esc((q.created_at || '').slice(0, 16).replace('T', ' '))}</span>
                        </div>
                    </div>
                    <div class="handoff-item-actions">
                        <button class="btn-sm" data-handoff-claim="${this.esc(q.id)}">${this.esc(t('handoff-claim', 'Claim'))}</button>
                        <button class="btn-sm" data-handoff-open="${this.esc(q.id)}">${this.esc(t('handoff-open', 'Open'))}</button>
                        <button class="btn-sm" data-handoff-transfer="${this.esc(q.id)}">${this.esc(t('attendant-transfer', 'Transfer'))}</button>
                        <button class="btn-sm" data-handoff-resolve="${this.esc(q.id)}">${this.esc(t('handoff-resolve', 'Resolve'))}</button>
                    </div>
                </div>`;
        }).join('');
    },

    _filteredQueue() {
        const q = (document.getElementById('handoffSearch') || {}).value || '';
        const ch = (document.getElementById('handoffChannelFilter') || {}).value || '';
        const term = q.toLowerCase();
        return (this.state.queue || []).filter(item => {
            const haystack = ((item.user_name || '') + ' ' + (item.topic || '') + ' ' + (item.last_message || '')).toLowerCase();
            const matchesTerm = !term || haystack.includes(term);
            const matchesChannel = !ch || (item.channel || '') === ch;
            return matchesTerm && matchesChannel;
        });
    },

    applyQueueFilter() { this.renderQueue(); },

    async claim(id) {
        try {
            await this.api('/api/handoff/queue/' + encodeURIComponent(id) + '/claim', { method: 'POST', body: '{}' });
            this.showFeedback(t('handoff-claimed', 'Conversation claimed'), 'success');
            await Promise.all([this.loadQueue(), this.loadAgents()]);
        } catch (e) {
            if (e.status === 409) {
                await Promise.all([this.loadQueue(), this.loadAgents()]);
                const latest = (this.state.queue || []).find(row => row.id === id);
                if (latest && this.state.current && this.state.current.id === id) {
                    this.state.current = latest;
                    if (typeof this.renderConversationContext === 'function') {
                        this.renderConversationContext(latest);
                    }
                }
                this.showFeedback(t('handoff-no-control',
                    'Another agent owns this conversation. Controls stay read-only until it is transferred to you.'), 'error');
                return;
            }
            this.showFeedback(t('handoff-claim-failed', 'Claim failed: {error}', { error: e.message }), 'error');
        }
    },

    openTransfer(id) {
        this._currentTransferId = id;
        const select = document.getElementById('transferAgentSelect');
        if (select) {
            select.innerHTML = '<option value="">' + this.esc(t('handoff-select-agent', 'Select agent…')) + '</option>' +
                (this.state.agents || []).filter(a => a.status !== 'offline')
                    .map(a => `<option value="${this.esc(a.id)}">${this.esc(a.name)}${a.active_chats ? ' (' + a.active_chats + ')' : ''}</option>`).join('');
        }
        const modal = document.getElementById('handoffTransferModal');
        if (modal) modal.style.display = 'flex';
    },

    closeTransferModal() {
        const modal = document.getElementById('handoffTransferModal');
        if (modal) modal.style.display = 'none';
        this._currentTransferId = null;
    },

    async confirmTransfer() {
        const id = this._currentTransferId;
        const select = document.getElementById('transferAgentSelect');
        if (!id) { this.showFeedback(t('handoff-no-conversation', 'No conversation selected'), 'error'); return; }
        if (!select || !select.value) { this.showFeedback(t('handoff-select-agent', 'Select agent…'), 'error'); return; }
        const reason = document.getElementById('transferReasonSelect');
        const note = document.getElementById('transferNote');
        await this.transfer(id, select.value, reason ? reason.value : '', note ? note.value : '');
    },

    async transfer(id, agentId, reason, notes) {
        try {
            await this.api('/api/handoff/transfer/' + encodeURIComponent(id), {
                method: 'POST',
                body: JSON.stringify({ agent_id: agentId, reason: reason || '', notes: notes || '' })
            });
            this.closeTransferModal();
            this.showFeedback(t('handoff-transferred', 'Conversation assigned'), 'success');
            await Promise.all([this.loadQueue(), this.loadAgents()]);
        } catch (e) {
            this.showFeedback(t('handoff-transfer-failed', 'Transfer failed: {error}', { error: e.message }), 'error');
        }
    },

    async openConversation(id) {
        const panel = document.getElementById('handoffConversation');
        const item = (this.state.queue || []).find(q => q.id === id);
        if (!panel || !item) return false;
        // #4103 — a read that outlived its selection never paints the current conversation.
        const selection = { id, panel, read: 0 };
        Object.assign(this.state, { conversationSelection: selection, current: item, currentEvents: [] });
        panel.classList.remove('hidden');
        const title = document.getElementById('conversation-title');
        if (title) title.textContent = (item.user_name || t('handoff-conversation', 'Conversation')) + ' · ' + (item.channel || 'chat');
        const resolve = document.getElementById('conversation-resolve');
        if (resolve) resolve.dataset.queueId = id;
        this._renderResolveForm();
        if (this.renderConversationContext) this.renderConversationContext(this.state.current);
        const thread = document.getElementById('conversation-thread');
        if (thread) thread.innerHTML = '<div class="loading-row">' + this.esc(t('xrm-loading', 'Loading…')) + '</div>';
        const status = document.getElementById('conversation-status');
        if (status) status.textContent = '';
        return this._loadConversationThread(selection);
    },

    _isCurrentConversation(selection) {
        return !!selection && this.state.conversationSelection === selection && this.state.current?.id === selection.id &&
            !selection.panel.classList.contains('hidden') && document.getElementById('handoffConversation') === selection.panel;
    },

    async _loadConversationThread(selection) {
        if (!this._isCurrentConversation(selection)) return false;
        const read = ++selection.read, canRender = () => this._isCurrentConversation(selection) && read === selection.read;
        try {
            const data = await this.api('/api/handoff/queue/' + encodeURIComponent(selection.id) + '/messages');
            if (!canRender()) return false;
            this._renderThread(data);
            this.state.currentEvents = Array.isArray(data && data.events) ? data.events : [];
            if (this.appendConversationEvents) this.appendConversationEvents(this.state.currentEvents);
        } catch (e) {
            if (!canRender()) return false;
            const thread = document.getElementById('conversation-thread');
            if (thread) thread.innerHTML = '<div class="empty-state" role="alert"><p>' +
                this.esc(t('handoff-conversation-error', 'The conversation could not be loaded: {error}', { error: e.message })) + '</p></div>';
        }
        return true;
    },

    closeConversation() {
        Object.assign(this.state, { conversationSelection: null, current: null, currentEvents: [] });
        document.getElementById('handoffConversation')?.classList.add('hidden');
        const thread = document.getElementById('conversation-thread');
        if (thread) thread.textContent = '';
    },

    _renderThread(data) {
        const thread = document.getElementById('conversation-thread');
        if (!thread) return;
        if (!data || data.available === false) {
            thread.innerHTML = '<div class="empty-state"><p>' +
                this.esc((data && data.reason) || t('handoff-no-session', 'This handoff has no linked chat session.')) + '</p></div>';
            return;
        }
        const messages = data.messages || [];
        if (!messages.length) {
            thread.innerHTML = '<div class="empty-state"><p>' +
                this.esc(t('handoff-thread-empty', 'No messages were stored for this conversation yet.')) + '</p></div>';
            return;
        }
        thread.innerHTML = messages.map(m => `
            <div class="handoff-message handoff-message--${m.role <= 1 ? 'customer' : 'agent'}">
                <span class="handoff-message-author">${this.esc(m.role <= 1 ? t('handoff-customer', 'Customer') : t('handoff-agent', 'Agent'))}</span>
                <div class="handoff-message-body">${this.esc(m.content)}</div>
                <span class="handoff-message-time">${this.esc((m.created_at || '').slice(11, 16))}</span>
            </div>`).join('');
        thread.scrollTop = thread.scrollHeight;
    },

    async sendReply() {
        const selection = this.state.conversationSelection;
        const input = document.getElementById('conversation-reply');
        const text = input ? (input.value || '').trim() : '';
        if (!text || !this._isCurrentConversation(selection)) return;
        try {
            await this.api('/api/handoff/queue/' + encodeURIComponent(selection.id) + '/messages', { method: 'POST', body: JSON.stringify({ text: text }) });
            if (!this._isCurrentConversation(selection)) return;
            if (input.value.trim() === text) input.value = '';
            const status = document.getElementById('conversation-status');
            if (status) status.textContent = t('handoff-reply-sent', 'Reply stored in the conversation');
            await this._loadConversationThread(selection);
        } catch (e) {
            if (this._isCurrentConversation(selection)) this.showFeedback(t('handoff-reply-failed', 'Reply failed: {error}', { error: e.message }), 'error');
        }
    },

    _renderResolveForm() {
        const form = document.getElementById('conversation-resolve');
        const rating = document.getElementById('resolve-rating');
        if (rating && !rating.options.length) {
            const labels = [t('handoff-rating-none', 'No rating'), '1', '2', '3', '4', '5'];
            rating.innerHTML = labels.map((label, value) =>
                `<option value="${value === 0 ? '' : value}">${this.esc(label)}</option>`).join('');
        }
        if (form) form.classList.remove('hidden');
    },

    async resolveCurrent() {
        const form = document.getElementById('conversation-resolve');
        const selection = this.state.conversationSelection;
        const id = form && form.dataset.queueId;
        if (!this._isCurrentConversation(selection) || id !== selection.id) return;
        const outcomeField = document.getElementById('resolve-outcome');
        const notesField = document.getElementById('resolve-notes');
        const ratingField = document.getElementById('resolve-rating');
        const rating = ratingField && ratingField.value ? parseInt(ratingField.value, 10) : null;
        try {
            const result = await this.api('/api/handoff/queue/' + encodeURIComponent(id) + '/resolve', {
                method: 'POST',
                body: JSON.stringify({
                    outcome: outcomeField ? outcomeField.value : 'resolved',
                    notes: notesField ? notesField.value : '',
                    rating: rating
                })
            });
            const transcript = result && result.transcript;
            this.showFeedback(transcript
                ? t('handoff-resolved-transcript', 'Resolved — transcript {id} stored', { id: String(transcript.id).slice(0, 8) })
                : t('handoff-resolved', 'Conversation resolved'), 'success');
            if (this._isCurrentConversation(selection)) this.closeConversation();
            await Promise.all([this.loadQueue(), this.loadTranscripts(), this.loadSLA(), this.loadAgents()]);
        } catch (e) {
            this.showFeedback(t('handoff-resolve-failed', 'Resolve failed: {error}', { error: e.message }), 'error');
        }
    },

    async loadAgents() {
        try {
            const data = await this.api('/api/handoff/agents');
            this.state.agents = Array.isArray(data) ? data : [];
            this.renderAgents();
        } catch (e) {
            if (e.status === 401) return;
            // #3438 — a 403/5xx used to be rendered as "No agents in this
            // workspace yet", hiding a real service/permission failure.
            this.state.agents = [];
            const tbody = document.getElementById('agents-body');
            if (tbody) {
                tbody.innerHTML = '<tr><td colspan="8" class="empty-state" role="alert"><p>' +
                    this.esc(t('handoff-agents-error', 'Agents unavailable: {error}', { error: e.message })) +
                    '</p></td></tr>';
            }
            this.renderStats();
        }
    },

    renderAgents() {
        const agents = this.state.agents || [];
        const tbody = document.getElementById('agents-body');
        if (!tbody) return;
        if (!agents.length) {
            tbody.innerHTML = '<tr><td colspan="8" class="empty-state"><p>' +
                this.esc(t('handoff-agents-empty', 'No agents in this workspace yet.')) + '</p>' +
                '<button class="btn-primary btn-sm" data-handoff-join>' +
                this.esc(t('handoff-join-agent', 'Join as an agent')) + '</button></td></tr>';
            this.renderStats();
            return;
        }
        tbody.innerHTML = agents.map(a => `
            <tr>
                <td>${this.esc(a.name)}${a.is_self ? ' · ' + this.esc(t('handoff-you', 'you')) : ''}</td>
                <td><span class="badge ${a.status === 'available' ? 'connected' : 'disconnected'}">${this.esc(a.status)}</span></td>
                <td>${a.active_chats || 0}</td>
                <td>${a.handled_today || 0}</td>
                <td>${this.fmtTime(a.avg_handling_seconds)}</td>
                <td>${this.esc(a.csat || '0.0')}</td>
                <td>${this.esc(a.skills || '')}</td>
                <td>${a.is_self ? '' : `<button class="btn-sm" data-handoff-transfer-agent="${this.esc(a.id)}">${this.esc(t('attendant-transfer', 'Transfer'))}</button>`}</td>
            </tr>`).join('');
        this.renderStats();
    },

    async joinAsAgent() {
        try {
            await this.api('/api/handoff/agents/self', { method: 'POST', body: '{}' });
            this.showFeedback(t('handoff-agent-joined', 'You are now an agent'), 'success');
            await this.loadAgents();
        } catch (e) {
            this.showFeedback(t('handoff-agent-join-failed', 'Could not create the agent seat: {error}', { error: e.message }), 'error');
        }
    },

    inviteAgent() {
        if (!(window.GBModal && typeof window.GBModal.prompt === 'function')) return;
        const self = this;
        window.GBModal.prompt(t('handoff-agent-name', 'Agent name:')).then(function (name) {
            if (!name) return null;
            return window.GBModal.prompt(t('handoff-agent-email', 'Agent e-mail:'), '').then(function (email) {
                return window.GBModal.prompt(t('handoff-agent-skills', 'Skills (comma separated):'), '').then(function (skills) {
                    return self.api('/api/handoff/agents', {
                        method: 'POST',
                        body: JSON.stringify({ name: name, email: email || '', skills: skills || '' })
                    }).then(() => self.loadAgents())
                      .catch(e => self.showFeedback(t('handoff-agent-create-failed', 'Could not create the agent: {error}', { error: e.message }), 'error'));
                });
            });
        });
    },

    exportAgents() {
        const agents = this.state.agents || [];
        const header = ['name', 'email', 'status', 'active_chats', 'handled_today', 'avg_handling_seconds', 'csat', 'skills'];
        const rows = agents.map(a => [a.name, a.email, a.status, a.active_chats, a.handled_today, a.avg_handling_seconds, a.csat, a.skills]);
        const csv = [header, ...rows].map(r => r.map(v => '"' + String(v == null ? '' : v).replace(/"/g, '""') + '"').join(',')).join('\n');
        const blob = new Blob([csv], { type: 'text/csv;charset=utf-8' });
        const url = URL.createObjectURL(blob);
        const a = document.createElement('a');
        a.href = url; a.download = 'agents.csv'; a.click();
        URL.revokeObjectURL(url);
    },

    bindDelegates() {
        if (window.__handoffDelegatesBound) return;
        window.__handoffDelegatesBound = true;
        document.addEventListener('click', (event) => {
            const target = event.target;
            if (!target || !target.closest) return;
            const read = (attr) => {
                const el = target.closest('[' + attr + ']');
                return el ? el.getAttribute(attr) : null;
            };
            const claimId = read('data-handoff-claim');
            if (claimId) { event.preventDefault(); this.claim(claimId); return; }
            const openId = read('data-handoff-open');
            if (openId) { event.preventDefault(); this.openConversation(openId); return; }
            const transferId = read('data-handoff-transfer');
            if (transferId) { event.preventDefault(); this.openTransfer(transferId); return; }
            const transferAgentId = read('data-handoff-transfer-agent');
            if (transferAgentId) {
                event.preventDefault();
                if (!this.state.current) {
                    this.showFeedback(t('handoff-no-conversation', 'No conversation selected'), 'error');
                    return;
                }
                this.openTransfer(this.state.current.id);
                const target = document.getElementById('transferAgentSelect');
                if (target) {
                    target.value = transferAgentId;
                    target.dispatchEvent(new Event('change'));
                }
                return;
            }
            const resolveId = read('data-handoff-resolve');
            if (resolveId) {
                event.preventDefault();
                const opening = this.openConversation(resolveId);
                const selection = this.state.conversationSelection;
                opening.then((current) => {
                    if (!current || !this._isCurrentConversation(selection)) return;
                    const form = document.getElementById('conversation-resolve');
                    if (form && !form.hidden) form.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
                });
                return;
            }
            if (target.closest('[data-handoff-join]')) { event.preventDefault(); this.joinAsAgent(); return; }
            if (target.closest('[data-handoff-retry-queue]')) { event.preventDefault(); this.loadQueue(); return; }
            if (target.closest('[data-handoff-close-conversation]')) { event.preventDefault(); this.closeConversation(); return; }
        });
        document.addEventListener('submit', (event) => {
            const form = event.target;
            if (!form) return;
            if (form.id === 'conversation-reply-form') {
                event.preventDefault();
                this.sendReply();
            }
        });
    }
});
})(window.HandoffApp);
