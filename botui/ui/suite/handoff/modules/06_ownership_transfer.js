/* #3530 — ownership preview and one transfer event without losing the place. */
(function (app) {
    'use strict';
    if (!app) return;

    function t(key, fallback, params) {
        return app.t(key, fallback, params);
    }

    function selfAgent() {
        return (app.state.agents || []).filter(function (agent) { return agent.is_self; })[0] || null;
    }

    function ownerOf(item) {
        return (item && (item.agent_id || item.agent_name)) || '';
    }

    function canControl(item) {
        if (!item) return false;
        var owner = ownerOf(item);
        if (!owner) return true;
        var self = selfAgent();
        return !!(self && (String(item.agent_id || '') === String(self.id || '') ||
            (self.name && item.agent_name === self.name)));
    }

    function badgeFor(status) {
        var value = String(status || '').toLowerCase();
        if (value === 'proposed') return 'proposed';
        if (value === 'pending') return 'pending';
        if (value === 'accepted' || value === 'assigned' || value === 'connected') return 'accepted';
        return 'unassigned';
    }

    var baseRenderQueue = app.renderQueue;
    app.renderQueue = function () {
        baseRenderQueue.call(this);
        var self = selfAgent();
        (this.state.queue || []).forEach(function (item) {
            var node = document.querySelector('[data-queue-id="' + String(item.id).replace(/"/g, '') + '"]');
            if (!node) return;
            node.setAttribute('data-owner-state', canControl(item) ? 'mine' : 'other');
            node.setAttribute('data-transfer-state', badgeFor(item.status));
            var badge = node.querySelector('.badge');
            if (badge) {
                badge.className = 'badge ' + (badgeFor(item.status) === 'accepted' ? 'connected' : 'disconnected');
            }
            var meta = node.querySelector('.handoff-item-meta');
            if (meta && !meta.querySelector('[data-owner-age]')) {
                var owner = item.agent_name || item.agent_id || t('handoff-unassigned', 'Unassigned');
                var span = document.createElement('span');
                span.setAttribute('data-owner-age', 'true');
                span.textContent = t('handoff-owner-age', 'Queue age and ownership') + ': ' +
                    app.fmtTime(item.wait_seconds || 0) + ' · ' + owner;
                meta.appendChild(span);
            }
            if (!canControl(item)) {
                node.querySelectorAll('[data-handoff-claim],[data-handoff-transfer],[data-handoff-resolve]')
                    .forEach(function (control) { control.hidden = true; });
                var actions = node.querySelector('.handoff-item-actions');
                if (actions && !actions.querySelector('[data-readonly-note]')) {
                    var note = document.createElement('span');
                    note.setAttribute('data-readonly-note', 'true');
                    note.className = 'handoff-readonly-note';
                    note.textContent = t('handoff-no-control',
                        'Another agent owns this conversation. Controls stay read-only until it is transferred to you.');
                    actions.appendChild(note);
                }
            }
        });
    };

    function contextAvailability(item) {
        var self = selfAgent();
        if (canControl(item)) return t('handoff-can-control', 'You own this conversation and can reply, transfer or resolve it.');
        if (self && self.status) return t('handoff-owned-by', 'Owned by {agent}', { agent: item.agent_name || item.agent_id || '—' });
        return t('handoff-no-control', 'Another agent owns this conversation.');
    }

    function renderConversationContext(item) {
        var age = document.getElementById('handoff-context-age');
        var owner = document.getElementById('handoff-context-owner');
        var availability = document.getElementById('handoff-context-availability');
        var control = document.getElementById('handoff-context-control');
        if (age) age.textContent = item ? app.fmtTime(item.wait_seconds || 0) : '—';
        if (owner) owner.textContent = item ? (item.agent_name || item.agent_id || t('handoff-unassigned', 'Unassigned')) : '—';
        if (availability) {
            var self = selfAgent();
            availability.textContent = item
                ? (self && self.status ? self.status : t('handoff-availability', 'Availability'))
                : '—';
        }
        if (control) control.textContent = item ? contextAvailability(item) : '';
    }

    var baseOpenConversation = app.openConversation;
    app.openConversation = async function (id) {
        await baseOpenConversation.call(this, id);
        renderConversationContext(this.state.current);
        if (this.state.current && this.state.current.id === id) {
            appendLastTransfer(this.state.current);
            var resolve = document.getElementById('conversation-resolve');
            if (resolve) resolve.hidden = !canControl(this.state.current);
            var reply = document.getElementById('conversation-reply-form');
            if (reply) reply.hidden = !canControl(this.state.current);
        }
    };

    function appendLastTransfer(item) {
        var transfer = app.state.lastTransfer;
        if (!transfer || String(transfer.queueId) !== String(item.id)) return;
        appendTimeline(transfer);
    }

    function appendTimeline(transfer) {
        var thread = document.getElementById('conversation-thread');
        if (!thread || thread.querySelector('[data-transfer-event="' + transfer.key + '"]')) return;
        var event = document.createElement('div');
        event.className = 'handoff-message handoff-timeline-event';
        event.setAttribute('data-transfer-event', transfer.key);
        event.innerHTML = '<span class="handoff-message-author">' +
            app.esc(t('handoff-timeline-transfer', 'Transfer event')) + '</span>' +
            '<div class="handoff-message-body">' + app.esc(t('handoff-state-accepted', 'Accepted')) +
            ' · ' + app.esc(transfer.agentName) + ' · ' + app.esc(transfer.channel || '') +
            (transfer.reason ? ' · ' + app.esc(transfer.reason) : '') + '</div>' +
            '<span class="handoff-message-time">' + new Date().toLocaleTimeString() + '</span>';
        thread.appendChild(event);
        thread.scrollTop = thread.scrollHeight;
    }

    function reasonLabel(select) {
        if (!select || !select.selectedOptions || !select.selectedOptions[0]) return '—';
        return select.selectedOptions[0].textContent;
    }

    function renderTransferPreview(state) {
        var recipient = document.getElementById('transfer-preview-recipient');
        var channel = document.getElementById('transfer-preview-channel');
        var reason = document.getElementById('transfer-preview-reason');
        var status = document.getElementById('transfer-preview-state');
        var note = document.getElementById('transfer-preview-status');
        var select = document.getElementById('transferAgentSelect');
        var reasonSelect = document.getElementById('transferReasonSelect');
        var item = (app.state.queue || []).filter(function (row) {
            return String(row.id) === String(app._currentTransferId);
        })[0];
        if (recipient) recipient.textContent = select && select.selectedOptions[0] && select.value
            ? select.selectedOptions[0].textContent : '—';
        if (channel) channel.textContent = item && item.channel ? item.channel : '—';
        if (reason) reason.textContent = reasonLabel(reasonSelect);
        if (status) {
            status.setAttribute('data-state', state || 'proposed');
            status.textContent = t(state === 'accepted' ? 'handoff-state-accepted'
                : state === 'pending' ? 'handoff-state-pending' : 'handoff-state-proposed',
                state === 'accepted' ? 'Accepted' : state === 'pending' ? 'Pending' : 'Proposed');
        }
        if (note && !note.textContent) {
            note.textContent = state === 'pending'
                ? t('handoff-state-pending', 'Pending') : '';
        }
    }

    var baseOpenTransfer = app.openTransfer;
    app.openTransfer = function (id) {
        baseOpenTransfer.call(this, id);
        var note = document.getElementById('transfer-preview-status');
        if (note) note.textContent = '';
        renderTransferPreview('proposed');
        var select = document.getElementById('transferAgentSelect');
        var reason = document.getElementById('transferReasonSelect');
        if (select && !select.dataset.transferPreviewBound) {
            select.dataset.transferPreviewBound = 'true';
            select.addEventListener('change', function () { renderTransferPreview('proposed'); });
        }
        if (reason && !reason.dataset.transferPreviewBound) {
            reason.dataset.transferPreviewBound = 'true';
            reason.addEventListener('change', function () { renderTransferPreview('proposed'); });
        }
    };

    app.closeTransferModal = function () {
        app._transferBusy = false;
        var modal = document.getElementById('handoffTransferModal');
        if (modal) modal.style.display = 'none';
        app._currentTransferId = null;
    };

    app.confirmTransfer = async function () {
        if (app._transferBusy) return;
        var id = app._currentTransferId;
        var select = document.getElementById('transferAgentSelect');
        var note = document.getElementById('transfer-preview-status');
        if (!id) { app.showFeedback(t('handoff-no-conversation', 'No conversation selected'), 'error'); return; }
        if (!select || !select.value) {
            if (note) note.textContent = t('handoff-select-agent', 'Select agent…');
            return;
        }
        var item = (app.state.queue || []).filter(function (row) { return String(row.id) === String(id); })[0] || {};
        var reasonSelect = document.getElementById('transferReasonSelect');
        var reason = reasonSelect ? reasonSelect.value : '';
        var noteField = document.getElementById('transferNote');
        var notes = noteField ? noteField.value : '';
        var agentName = select.selectedOptions[0] ? select.selectedOptions[0].textContent : select.value;
        app._transferBusy = true;
        renderTransferPreview('pending');
        if (note) note.textContent = t('handoff-state-pending', 'Pending');
        try {
            await app.api('/api/handoff/transfer/' + encodeURIComponent(id), {
                method: 'POST',
                body: JSON.stringify({ agent_id: select.value, reason: reason, notes: notes })
            });
            var key = String(id) + ':' + String(select.value);
            app.state.lastTransfer = {
                key: key, queueId: id, agentName: agentName,
                channel: item.channel || '', reason: reasonLabel(reasonSelect)
            };
            renderTransferPreview('accepted');
            appendTimeline(app.state.lastTransfer);
            app.closeTransferModal();
            app.showFeedback(t('handoff-transferred', 'Conversation assigned'), 'success');
            await Promise.all([app.loadQueue(), app.loadAgents()]);
        } catch (error) {
            app._transferBusy = false;
            renderTransferPreview('proposed');
            if (note) {
                note.textContent = error && error.status === 409
                    ? t('handoff-transfer-target-lost', 'The recipient became unavailable. The draft and original owner are unchanged.')
                    : t('handoff-transfer-failed', 'Transfer failed: {error}', { error: error.message });
            }
        }
    };

    function bindChat() {
        var button = document.getElementById('handoff-ask-chat');
        var host = document.getElementById('handoff-chat-host');
        if (!button || !host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
        button.addEventListener('click', function () {
            window.GBEntityChat.attach(host, {
                id: 'handoff',
                entity: { type: 'app', id: 'handoff', name: t('handoff-chat-context', 'Handoff conversation') },
                context: app.state.current ? t('handoff-chat-context', 'Handoff conversation') : '',
                question: t('handoff-chat-question', 'Prepare a private handoff summary for review.'),
                recheck: function () {
                    return fetch('/api/handoff/queue', { credentials: 'same-origin' })
                        .then(function (response) { return response.ok; }).catch(function () { return false; });
                }
            });
            var field = host.querySelector('.gb-entity-question');
            if (field) field.focus();
        });
    }

    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', bindChat);
    else bindChat();
})(window.HandoffApp = window.HandoffApp || {});
