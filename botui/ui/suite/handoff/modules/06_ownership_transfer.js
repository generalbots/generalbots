/* #3530 — ownership preview, one transfer event and a place-preserving handoff. */
(function (app) {
    'use strict';
    if (!app) return;

    function t(key, fallback, params) {
        return app.t(key, fallback, params);
    }

    function selfAgent() {
        return (app.state.agents || []).filter(function (agent) { return agent.is_self; })[0] || null;
    }

    function agentById(id) {
        if (!id) return null;
        return (app.state.agents || []).filter(function (agent) {
            return String(agent.id) === String(id);
        })[0] || null;
    }

    function ownerOf(item) {
        return item && (item.agent_id || item.agent_name) ? (item.agent_id || item.agent_name) : '';
    }

    function ownerAgent(item) {
        if (!item) return null;
        return agentById(item.agent_id) || (item.agent_name ? (app.state.agents || []).filter(function (agent) {
            return agent.name === item.agent_name;
        })[0] : null) || null;
    }

    function canControl(item) {
        if (!item) return false;
        if (!ownerOf(item)) return true;
        if (typeof item.owned_by_me === 'boolean') return item.owned_by_me;
        var self = selfAgent();
        return !!(self && (String(item.agent_id || '') === String(self.id || '') ||
            (self.name && item.agent_name === self.name)));
    }

    function transferState(status) {
        var value = String(status || '').toLowerCase();
        if (value === 'assigned' || value === 'accepted' || value === 'connected') return 'accepted';
        if (value === 'pending' || value === 'requested' || value === 'proposed') return 'pending';
        return 'proposed';
    }

    function stateLabel(state) {
        if (state === 'accepted') return t('handoff-state-accepted', 'Accepted');
        if (state === 'pending') return t('handoff-state-pending', 'Pending');
        return t('handoff-state-proposed', 'Proposed');
    }

    function badgeFor(state) {
        if (state === 'accepted') return 'connected';
        if (state === 'pending') return 'degraded';
        return 'disconnected';
    }

    function availability(item) {
        if (!item || !ownerOf(item)) return t('handoff-unassigned', 'Unassigned');
        var agent = ownerAgent(item);
        return (agent && agent.status) || item.agent_status || t('handoff-availability', 'Availability');
    }

    function ownerLabel(item) {
        return item ? (item.agent_name || item.agent_id || t('handoff-unassigned', 'Unassigned')) : '—';
    }

    var baseRenderQueue = app.renderQueue;
    app.renderQueue = function () {
        baseRenderQueue.call(this);
        (this.state.queue || []).forEach(function (item) {
            var node = document.querySelector('[data-queue-id="' + String(item.id).replace(/["\\]/g, '') + '"]');
            if (!node) return;
            var state = transferState(item.status);
            node.setAttribute('data-owner-state', canControl(item) ? 'mine' : 'other');
            node.setAttribute('data-transfer-state', state);
            var badge = node.querySelector('.badge');
            if (badge) {
                badge.className = 'badge ' + badgeFor(state);
                badge.textContent = stateLabel(state);
            }
            var meta = node.querySelector('.handoff-item-meta');
            if (meta && !meta.querySelector('[data-owner-age]')) {
                var span = document.createElement('span');
                span.setAttribute('data-owner-age', 'true');
                span.textContent = t('handoff-owner-age', 'Queue age and ownership') + ': ' +
                    app.fmtTime(item.wait_seconds || 0) + ' · ' + ownerLabel(item) +
                    ' · ' + t('handoff-availability', 'Availability') + ': ' + availability(item);
                meta.appendChild(span);
            }
            if (!canControl(item) && ownerOf(item)) {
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

    var baseLoadAgents = app.loadAgents;
    app.loadAgents = async function () {
        await baseLoadAgents.call(this);
        this.renderQueue();
    };

    function renderConversationContext(item) {
        var age = document.getElementById('handoff-context-age');
        var owner = document.getElementById('handoff-context-owner');
        var available = document.getElementById('handoff-context-availability');
        var control = document.getElementById('handoff-context-control');
        var reply = document.getElementById('conversation-reply-form');
        var resolve = document.getElementById('conversation-resolve');
        var locked = !canControl(item);
        if (reply) reply.hidden = locked;
        if (resolve) resolve.hidden = locked;
        if (age) age.textContent = item ? app.fmtTime(item.wait_seconds || 0) : '—';
        if (owner) owner.textContent = ownerLabel(item);
        if (available) available.textContent = item ? availability(item) : '—';
        if (control) {
            control.textContent = item
                ? (canControl(item)
                    ? t('handoff-can-control', 'You own this conversation and can reply, transfer or resolve it.')
                    : t('handoff-owned-by', 'Owned by {agent}', { agent: ownerLabel(item) }))
                : '';
        }
    }
    app.renderConversationContext = renderConversationContext;

    function restoreFocus(element) {
        if (!element || typeof element.focus !== 'function') return;
        try { element.focus({ preventScroll: true }); } catch (error) { void error; }
    }

    var baseOpenConversation = app.openConversation;
    app.openConversation = function (id) {
        this._conversationOpener = document.activeElement;
        return baseOpenConversation.call(this, id);
    };

    var baseCloseConversation = app.closeConversation;
    app.closeConversation = function () {
        baseCloseConversation.call(this);
        restoreFocus(app._conversationOpener);
        app._conversationOpener = null;
    };

    function eventKey(event) {
        return String((event && (event.id || event.key)) || '');
    }

    function isTransferEvent(event) {
        if (!event) return false;
        if (event.kind === 'transferred') return true;
        return event.kind === 'assigned' && event.payload &&
            Object.prototype.hasOwnProperty.call(event.payload, 'from_agent_id');
    }

    function appendConversationEvents(events) {
        events.forEach(function (event) {
            if (!isTransferEvent(event)) return;
            var payload = event.payload || {};
            appendTimeline({
                key: eventKey(event),
                queueId: app.state.current && app.state.current.id,
                agentName: payload.agent_name || ownerLabel(agentById(payload.agent_id) || { agent_id: payload.agent_id }),
                channel: app.state.current && app.state.current.channel,
                reason: payload.reason,
                createdAt: event.created_at
            });
        });
        if (app.state.current) appendLastTransfer(app.state.current);
    }
    app.appendConversationEvents = appendConversationEvents;

    function appendLastTransfer(item) {
        var transfer = transferEvents.get(String(item.id));
        if (!transfer || String(transfer.queueId) !== String(item.id)) return;
        appendTimeline(transfer);
    }

    function timeLabel(value) {
        var date = value ? new Date(value) : new Date();
        return isNaN(date.getTime()) ? '' : date.toLocaleTimeString();
    }

    function appendTimeline(transfer) {
        var thread = document.getElementById('conversation-thread');
        var item = app.state.current;
        if (!thread || !transfer || !item || String(transfer.queueId) !== String(item.id)) return;
        var key = eventKey(transfer);
        var exists = Array.prototype.some.call(thread.querySelectorAll('[data-transfer-event]'), function (node) {
            return node.getAttribute('data-transfer-event') === key;
        });
        if (exists) return;
        var event = document.createElement('div');
        event.className = 'handoff-message handoff-timeline-event';
        event.setAttribute('data-transfer-event', key);
        event.innerHTML = '<span class="handoff-message-author">' +
            app.esc(t('handoff-timeline-transfer', 'Transfer event')) + '</span>' +
            '<div class="handoff-message-body">' + app.esc(t('handoff-state-accepted', 'Accepted')) +
            ' · ' + app.esc(transfer.agentName || '—') + ' · ' + app.esc(transfer.channel || '') +
            (transfer.reason ? ' · ' + app.esc(transfer.reason) : '') + '</div>' +
            '<span class="handoff-message-time">' + app.esc(timeLabel(transfer.createdAt)) + '</span>';
        thread.appendChild(event);
        thread.scrollTop = thread.scrollHeight;
    }

    function reasonLabel(select) {
        if (!select || !select.selectedOptions || !select.selectedOptions[0]) return '—';
        return select.selectedOptions[0].textContent;
    }

    function setTransferState(state) {
        var status = document.getElementById('transfer-preview-state');
        if (!status) return;
        status.setAttribute('data-state', state);
        status.textContent = stateLabel(state);
    }

    function renderTransferPreview(state) {
        var recipient = document.getElementById('transfer-preview-recipient');
        var channel = document.getElementById('transfer-preview-channel');
        var reason = document.getElementById('transfer-preview-reason');
        var available = document.getElementById('transfer-preview-availability');
        var note = document.getElementById('transfer-preview-status');
        var select = document.getElementById('transferAgentSelect');
        var reasonSelect = document.getElementById('transferReasonSelect');
        var item = (app.state.queue || []).filter(function (row) {
            return String(row.id) === String(app._currentTransferId);
        })[0];
        var target = select && select.value ? agentById(select.value) : null;
        if (recipient) recipient.textContent = select && select.selectedOptions[0] && select.value
            ? select.selectedOptions[0].textContent : '—';
        if (channel) channel.textContent = item && item.channel ? item.channel : '—';
        if (reason) reason.textContent = reasonLabel(reasonSelect);
        if (available) available.textContent = target && target.status ? target.status : '—';
        setTransferState(state || 'proposed');
        if (note && !note.textContent && state === 'pending') {
            note.textContent = t('handoff-state-pending', 'Pending');
        }
    }

    function setTransferButton(retry) {
        var button = document.getElementById('handoff-transfer-confirm');
        if (button) {
            button.textContent = retry
                ? t('handoff-retry-transfer', 'Retry transfer')
                : t('attendant-transfer', 'Transfer');
        }
    }

    function bindPreviewControls() {
        var select = document.getElementById('transferAgentSelect');
        var reason = document.getElementById('transferReasonSelect');
        [select, reason].forEach(function (control) {
            if (!control || control.dataset.transferPreviewBound) return;
            control.dataset.transferPreviewBound = 'true';
            control.addEventListener('change', function () { renderTransferPreview('proposed'); });
        });
    }

    const transferDrafts = new Map();
    const transferPending = new Map();
    const transferEvents = new Map();
    let activeTransfer = null;
    let transferWorkspace = workspaceIdentity();

    function workspaceIdentity() {
        const session = window.__GB_SESSION__ || {};
        return JSON.stringify([session.user_id || '', session.session_id || '', session.organization_id || session.org_id || '', session.organization || '', session.workspace_id || session.workspace || '', session.branch_id || '', session.bot_id || '', session.bot_name || '']);
    }

    function captureTransfer(id) {
        const previous = transferDrafts.get(id);
        const draft = {
            agent: document.getElementById('transferAgentSelect')?.value || '',
            reason: document.getElementById('transferReasonSelect')?.value || '',
            notes: document.getElementById('transferNote')?.value || ''
        };
        if (previous && Object.keys(draft).every(key => draft[key] === previous[key])) return previous;
        transferDrafts.set(id, draft);
        return draft;
    }

    function syncTransferWorkspace() {
        const scope = workspaceIdentity();
        if (scope === transferWorkspace) return;
        transferWorkspace = scope;
        transferDrafts.clear();
        transferPending.clear();
        transferEvents.clear();
        app.state.lastTransfer = null;
        if ((app.state.current || app.state.conversationSelection) && typeof app.closeConversation === 'function') app.closeConversation();
        for (const field of ['transferAgentSelect', 'transferReasonSelect', 'transferNote']) {
            const control = document.getElementById(field);
            if (control) control.value = '';
        }
        app.closeTransferModal(false);
    }

    var baseOpenTransfer = app.openTransfer;
    app.openTransfer = function (id) {
        syncTransferWorkspace();
        if (activeTransfer) captureTransfer(activeTransfer.id);
        activeTransfer = { id: String(id), scope: transferWorkspace };
        app._transferOpener = document.activeElement;
        baseOpenTransfer.call(this, id);
        const draft = transferDrafts.get(activeTransfer.id);
        const reason = document.getElementById('transferReasonSelect');
        const notes = document.getElementById('transferNote');
        const select = document.getElementById('transferAgentSelect');
        const confirm = document.getElementById('handoff-transfer-confirm');
        if (reason) reason.value = draft ? draft.reason : (reason.options[0]?.value || '');
        if (notes) notes.value = draft ? draft.notes : '';
        if (select) select.value = draft ? draft.agent : '';
        if (confirm) confirm.disabled = transferPending.has(activeTransfer.id);
        const status = document.getElementById('transfer-preview-status');
        if (status) status.textContent = '';
        setTransferButton(false);
        renderTransferPreview(transferPending.has(activeTransfer.id) ? 'pending' : 'proposed');
        bindPreviewControls();
        if (select) select.focus();
    };

    app.closeTransferModal = function (preserve = true) {
        if (activeTransfer && preserve && activeTransfer.scope === workspaceIdentity()) {
            captureTransfer(activeTransfer.id);
        }
        activeTransfer = null;
        var modal = document.getElementById('handoffTransferModal');
        if (modal) modal.style.display = 'none';
        app._currentTransferId = null;
        setTransferButton(false);
        restoreFocus(app._transferOpener);
        app._transferOpener = null;
    };
    window.addEventListener?.('gb:session:ready', syncTransferWorkspace);
    window.addEventListener?.('gb:session:cleared', syncTransferWorkspace);

    function adoptQueueEntry(entry) {
        if (!entry) return;
        var index = (app.state.queue || []).findIndex(function (row) {
            return String(row.id) === String(entry.id);
        });
        if (index >= 0) app.state.queue[index] = entry;
        else app.state.queue.unshift(entry);
        if (app.state.current && String(app.state.current.id) === String(entry.id)) {
            app.state.current = entry;
            renderConversationContext(entry);
        }
        app.renderQueue();
    }

    async function refreshOwner(id) {
        await Promise.all([app.loadQueue(), app.loadAgents()]);
        var latest = (app.state.queue || []).filter(function (row) {
            return String(row.id) === String(id);
        })[0];
        if (latest && app.state.current && String(app.state.current.id) === String(id)) {
            app.state.current = latest;
            renderConversationContext(latest);
        }
    }

    app.confirmTransfer = async function () {
        syncTransferWorkspace();
        const dialog = activeTransfer;
        if (dialog && transferPending.has(dialog.id)) return;
        var id = dialog && dialog.id;
        var select = document.getElementById('transferAgentSelect');
        var note = document.getElementById('transfer-preview-status');
        var confirm = document.getElementById('handoff-transfer-confirm');
        if (!id) { app.showFeedback(t('handoff-no-conversation', 'No conversation selected'), 'error'); return; }
        if (!select || !select.value) {
            if (note) note.textContent = t('handoff-select-agent', 'Select agent…');
            if (select) select.focus();
            return;
        }
        var item = (app.state.queue || []).filter(function (row) { return String(row.id) === String(id); })[0] || {};
        const reasonText = reasonLabel(document.getElementById('transferReasonSelect'));
        const sent = captureTransfer(id);
        const agentName = select.selectedOptions[0] ? select.selectedOptions[0].textContent : sent.agent;
        transferPending.set(id, dialog);
        if (confirm) confirm.disabled = true;
        renderTransferPreview('pending');
        if (note) note.textContent = t('handoff-state-pending', 'Pending');
        try {
            var result = await app.api('/api/handoff/transfer/' + encodeURIComponent(id), {
                method: 'POST',
                body: JSON.stringify({ agent_id: sent.agent, reason: sent.reason, notes: sent.notes })
            });
            if (dialog.scope !== workspaceIdentity()) return;
            var updated = result && result.queue;
            var event = result && result.event;
            if (event) {
                app.state.lastTransfer = {
                    key: eventKey(event),
                    queueId: id,
                    agentName: (event.payload && event.payload.agent_name) || agentName,
                    channel: item.channel || '',
                    reason: reasonText,
                    createdAt: event.created_at || new Date().toISOString()
                };
                transferEvents.set(id, app.state.lastTransfer);
                appendTimeline(app.state.lastTransfer);
            }
            if (updated) adoptQueueEntry(updated);
            const ownsDialog = activeTransfer === dialog;
            if (ownsDialog) captureTransfer(id); // keep edits typed while the transfer was pending
            if (transferDrafts.get(id) === sent) transferDrafts.delete(id);
            if (ownsDialog) {
                setTransferState('accepted');
                app.closeTransferModal(false);
            }
            app.showFeedback(t('handoff-transferred-context', '{conversation} transferred to {agent}.', {
                conversation: item.user_name || id, agent: agentName
            }), 'success');
            if (!updated) await refreshOwner(id);
        } catch (error) {
            if (dialog.scope !== workspaceIdentity()) return;
            if (activeTransfer === dialog) {
                renderTransferPreview('proposed');
                setTransferButton(error && error.status === 409);
                if (note) {
                    note.textContent = error && error.status === 409
                        ? t('handoff-transfer-target-lost', 'The recipient became unavailable. The draft and original owner are unchanged.')
                        : t('handoff-transfer-failed', 'Transfer failed: {error}', { error: error.message });
                    note.focus();
                }
            }
            if (error && error.status === 409) await refreshOwner(id);
        } finally {
            if (transferPending.get(id) === dialog) {
                transferPending.delete(id);
                if (activeTransfer?.id === id && confirm) confirm.disabled = false;
            }
        }
    };

})(window.HandoffApp = window.HandoffApp || {});
