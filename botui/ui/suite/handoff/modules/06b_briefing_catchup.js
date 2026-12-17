/* #4115 — the transfer briefing is a snapshot, so customer messages that arrive
 * while the recipient decides must stay visible instead of disappearing into
 * the same thread. The module keeps a reviewed cursor per conversation, marks
 * everything the server returned after it, and only moves the boundary on a
 * deliberate "Mark briefing reviewed". Acknowledging reading never touches
 * ownership, and nothing here writes to the customer composer. */
"use strict";

(function (app) {
    if (!app || typeof app.t !== 'function') return;
    const t = app.t;
    const SHOWN = 2;
    const UNREADABLE = '[unreadable message]';
    const reviews = new Map();
    let scope = workspace();

    function workspace() {
        const identity = window.__GB_SESSION__ || {};
        return JSON.stringify([identity.user_id || '', identity.session_id || '', identity.organization_id || identity.org_id || '', identity.organization || '', identity.workspace_id || identity.workspace || '', identity.branch_id || '', identity.bot_id || '', identity.bot_name || '']);
    }

    function numberOrNull(value) {
        const number = Number(value);
        return value === null || value === undefined || value === '' || isNaN(number) ? null : number;
    }

    function timeOf(value) {
        if (!value) return '';
        const date = new Date(value);
        if (isNaN(date.getTime())) return '';
        // Suite formatter first: it renders the workspace time format, not the
        // browser's. The padded fallback covers the moment before it loads.
        if (typeof window.gbFormatTime === 'function') return window.gbFormatTime(date);
        return String(date.getHours()).padStart(2, '0') + ':' + String(date.getMinutes()).padStart(2, '0');
    }

    // The server orders the history; a row without an explicit index keeps its
    // position so replayed arrays still compare against the same cursor.
    function entryOf(message, index) {
        const explicit = numberOrNull(message && (message.sequence ?? message.message_index));
        return {
            message: message || {},
            index,
            id: String((message && (message.id ?? explicit)) ?? index),
            sequence: explicit === null ? index + 1 : explicit
        };
    }

    function uniqueById(entries) {
        const seen = new Set();
        return entries.filter(function (entry) {
            if (seen.has(entry.id)) return false;
            seen.add(entry.id);
            return true;
        });
    }

    function isTransfer(event) {
        if (!event) return false;
        if (event.kind === 'transferred') return true;
        return event.kind === 'assigned' && event.payload &&
            Object.prototype.hasOwnProperty.call(event.payload, 'from_agent_id');
    }

    function briefingFromEvents(events) {
        let found = null;
        (Array.isArray(events) ? events : []).forEach(function (event) {
            if (isTransfer(event)) found = event;
        });
        if (!found) return null;
        const payload = found.payload || {};
        const cursor = payload.briefing || payload;
        return {
            revision: String(found.id || found.key || ''),
            createdAt: found.created_at || null,
            throughSequence: numberOrNull(cursor.through_sequence ?? cursor.throughSequence),
            throughId: cursor.through_id || cursor.throughId || null,
            goal: (payload.briefing && payload.briefing.goal) || '',
            next: (payload.briefing && payload.briefing.next_action) || '',
            due: (payload.briefing && payload.briefing.due) || ''
        };
    }

    // A reviewed cursor wins over the transfer snapshot: it is the only place
    // that moves after a deliberate review.
    function resolveBriefing(id, events) {
        const review = reviews.get(String(id));
        if (review && review.scope === scope && review.scope === workspace()) {
            return Object.assign({}, review, { reviewed: true });
        }
        return briefingFromEvents(events);
    }

    // The cursor is the reviewed message, so everything after it is new. A
    // sequence cursor is stable when a replay delivers the rows out of order;
    // the transfer timestamp is the fallback when the payload carries neither.
    function isLater(entry, briefing) {
        if (!briefing) return false;
        if (briefing.throughId && String(entry.id) === String(briefing.throughId)) return false;
        if (briefing.throughSequence !== null) return entry.sequence > briefing.throughSequence;
        if (briefing.createdAt) {
            const created = entry.message.created_at;
            return !created || String(created) > String(briefing.createdAt);
        }
        return false;
    }

    function historyGap(entries) {
        const values = Array.from(new Set(entries
            .map(function (entry) { return numberOrNull(entry.message.sequence ?? entry.message.message_index); })
            .filter(function (value) { return value !== null; }))).sort(function (a, b) { return a - b; });
        for (let index = 1; index < values.length; index += 1) {
            if (values[index] - values[index - 1] > 1) return true;
        }
        return false;
    }

    function attachmentMissing(message) {
        if (message.attachment_missing === true || message.attachments_missing === true) return true;
        const list = message.attachments || (message.attachment ? [message.attachment] : []);
        return list.some(function (attachment) {
            return !!attachment && (attachment.missing === true || attachment.removed === true ||
                attachment.available === false);
        });
    }

    function removed(message) {
        return message.removed === true || message.deleted === true || message.redacted === true;
    }

    // The fixture and the live payload must produce the same plan, so this is
    // the only place that decides what is "after the briefing".
    function catchUpPlan(data, id) {
        const events = Array.isArray(data && data.events) ? data.events : [];
        const briefing = resolveBriefing(id, events);
        const raw = Array.isArray(data && data.messages) ? data.messages : [];
        const entries = raw.map(entryOf);
        if (!briefing) return { briefing: null, entries, later: [], flags: [] };
        const later = uniqueById(entries.filter(function (entry) { return isLater(entry, briefing); }))
            .sort(function (a, b) { return a.sequence - b.sequence; });
        const flags = [];
        if (data && data.available === false) flags.push('unavailable');
        if (data && numberOrNull(data.count) !== null && Number(data.count) > raw.length) flags.push('missing');
        if (historyGap(entries)) flags.push('missing');
        if (later.some(function (entry) { return removed(entry.message); })) flags.push('removed');
        if (later.some(function (entry) { return attachmentMissing(entry.message); })) flags.push('removed');
        if (later.some(function (entry) { return entry.message.content === UNREADABLE; })) flags.push('unreadable');
        return { briefing, entries, later, flags };
    }

    function labels() {
        return {
            title: t('handoff-catchup-title', 'Messages after the briefing'),
            count: t('handoff-catchup-count', '{count} new since the briefing'),
            jump: t('handoff-catchup-jump', 'Jump to first new message'),
            ack: t('handoff-catchup-ack', 'Mark briefing reviewed'),
            retry: t('handoff-catchup-retry', 'Request missing history'),
            briefing: t('handoff-catchup-briefing', 'Briefing from {time}'),
            linked: t('handoff-catchup-linked', 'linked to message {number}'),
            goal: t('handoff-catchup-goal', 'Customer goal'),
            next: t('handoff-catchup-next', 'Next action'),
            due: t('handoff-catchup-due', 'Due'),
            reviewed: t('handoff-catchup-reviewed', 'Briefing reviewed. Ownership is unchanged.'),
            unavailable: t('handoff-catchup-uncertain-unavailable',
                'This handoff has no linked chat session, so the briefing cannot be compared with the conversation.'),
            missing: t('handoff-catchup-uncertain-missing',
                'Part of the history is missing. Request it before relying on this briefing.'),
            removed: t('handoff-catchup-uncertain-removed',
                'A message or attachment after the briefing is no longer available.'),
            unreadable: t('handoff-catchup-uncertain-unreadable',
                'Some messages could not be read and are shown as placeholders.')
        };
    }

    function fill(text, params) {
        return Object.keys(params).reduce(function (value, name) {
            return value.replace(new RegExp('\\{\\s*' + name + '\\s*\\}', 'g'), params[name]);
        }, text);
    }

    function text(message) {
        const body = removed(message) ? '' : String(message.content || '');
        if (!body || body === UNREADABLE) return '';
        return body.length > 120 ? body.slice(0, 117) + '…' : body;
    }

    function panel() {
        if (!document || !document.getElementById) return null;
        let node = document.getElementById('handoff-catchup');
        if (node) return node;
        const thread = document.getElementById('conversation-thread');
        if (!thread || !thread.parentElement) return null;
        node = document.createElement('section');
        node.id = 'handoff-catchup';
        node.className = 'handoff-catchup';
        node.hidden = true;
        node.addEventListener('click', onClick);
        thread.parentElement.insertBefore(node, thread);
        return node;
    }

    function hidePanel() {
        if (!document || !document.getElementById) return;
        const node = document.getElementById('handoff-catchup');
        if (!node) return;
        node.hidden = true;
        node.textContent = '';
    }

    function onClick(event) {
        const target = event.target;
        if (!target || !target.closest) return;
        if (target.closest('[data-catchup-jump]')) {
            event.preventDefault();
            jump();
            return;
        }
        if (target.closest('[data-catchup-ack]')) {
            event.preventDefault();
            acknowledge();
            return;
        }
        if (target.closest('[data-catchup-retry]')) {
            event.preventDefault();
            requestHistory();
        }
    }

    function markThread(plan) {
        const thread = document.getElementById('conversation-thread');
        if (!thread) return;
        const nodes = thread.querySelectorAll('.handoff-message');
        const later = new Set(plan.later.map(function (entry) { return String(entry.id); }));
        const firstId = plan.later.length ? String(plan.later[0].id) : '';
        let firstSeen = false;
        nodes.forEach(function (node, index) {
            const entry = plan.entries[index];
            // The transfer timeline nodes rendered after the messages have no
            // server row; they keep their own attributes untouched.
            if (!entry) return;
            const id = String(entry.id);
            node.setAttribute('data-message-id', entry.id);
            node.removeAttribute('data-catchup');
            node.removeAttribute('data-catchup-first');
            if (!firstSeen && firstId && id === firstId) {
                node.setAttribute('data-catchup-first', 'true');
                firstSeen = true;
            }
            if (later.has(id)) node.setAttribute('data-catchup', 'new');
            else if (plan.briefing) node.setAttribute('data-catchup', 'briefed');
        });
    }

    function uncertainty(flags, copy) {
        const order = ['unavailable', 'missing', 'removed', 'unreadable'];
        return Array.from(new Set(flags)).sort(function (a, b) { return order.indexOf(a) - order.indexOf(b); })
            .map(function (flag) { return copy[flag] || ''; })
            .filter(Boolean).map(function (line) { return app.esc(line); }).join(' ');
    }

    function renderCatchUp(data) {
        syncScope();
        const selection = app.state.conversationSelection || app.state.current;
        const node = panel();
        if (!node || !selection) return;
        const plan = catchUpPlan(data, selection.id);
        markThread(plan);
        if (!plan.briefing) {
            hidePanel();
            return;
        }
        const copy = labels();
        const time = timeOf(plan.briefing.createdAt);
        const later = plan.later.slice(0, SHOWN);
        const count = plan.later.length
            ? fill(copy.count, { count: plan.later.length })
            : copy.title;
        const linked = plan.briefing.throughSequence !== null && plan.briefing.throughSequence !== undefined
            ? ' · ' + fill(copy.linked, { number: plan.briefing.throughSequence }) : '';
        const heading = fill(copy.briefing, { time: time || '—' }) + linked;
        const facts = [['goal', copy.goal], ['next', copy.next], ['due', copy.due]]
            .filter(function (pair) { return plan.briefing[pair[0]]; })
            .map(function (pair) {
                return '<div><dt>' + app.esc(pair[1]) + '</dt><dd>' + app.esc(plan.briefing[pair[0]]) + '</dd></div>';
            });
        const items = later.map(function (entry) {
            const message = entry.message;
            const body = removed(message) ? copy.removed
                : (message.content === UNREADABLE ? copy.unreadable : text(message));
            return '<li class="handoff-catchup-item">' +
                '<span class="handoff-catchup-author">' +
                app.esc(message.role <= 1 ? t('handoff-customer', 'Customer') : t('handoff-agent', 'Agent')) + '</span>' +
                '<span class="handoff-catchup-time">' + app.esc(timeOf(message.created_at)) + '</span>' +
                '<span class="handoff-catchup-text">' + app.esc(body) + '</span></li>';
        }).join('');
        node.setAttribute('aria-label', copy.title);
        node.innerHTML = '<div class="handoff-catchup-head">' +
            '<span class="handoff-catchup-count" id="handoff-catchup-count">' + app.esc(count) + '</span>' +
            '<div class="handoff-catchup-actions">' +
            '<button type="button" class="btn-secondary btn-sm" data-catchup-jump>' + app.esc(copy.jump) + '</button>' +
            '<button type="button" class="btn-secondary btn-sm" data-catchup-ack>' + app.esc(copy.ack) + '</button>' +
            '<button type="button" class="btn-secondary btn-sm" data-catchup-retry' +
            (plan.flags.indexOf('missing') === -1 && plan.flags.indexOf('unreadable') === -1 ? ' hidden' : '') +
            '>' + app.esc(copy.retry) + '</button></div></div>' +
            '<p class="handoff-catchup-briefing" id="handoff-catchup-briefing">' + app.esc(heading) + '</p>' +
            (facts.length ? '<dl class="handoff-catchup-facts">' + facts.join('') + '</dl>' : '') +
            (items ? '<ol class="handoff-catchup-list" id="handoff-catchup-list">' + items + '</ol>' : '') +
            '<p class="handoff-catchup-uncertain" id="handoff-catchup-uncertain" role="status" aria-live="polite">' +
            uncertainty(plan.flags, copy) + '</p>';
        node.hidden = plan.later.length === 0 && plan.flags.length === 0;
        node.setAttribute('data-briefing-revision', plan.briefing.revision || '');
        node.setAttribute('data-later-count', String(plan.later.length));
        node.setAttribute('data-catchup-flags', plan.flags.join(' '));
        app._catchUpPlan = plan;
    }

    function jump() {
        syncScope();
        const thread = document.getElementById('conversation-thread');
        const first = thread && thread.querySelector('[data-catchup-first]');
        if (!first) return false;
        first.setAttribute('tabindex', '-1');
        try { first.focus({ preventScroll: true }); } catch (error) { void error; }
        first.scrollIntoView({ block: 'start' });
        return true;
    }

    function acknowledge() {
        syncScope();
        const selection = app.state.conversationSelection || app.state.current;
        const plan = app._catchUpPlan;
        if (!selection || !plan || !plan.briefing || !plan.entries.length) return false;
        const last = plan.entries[plan.entries.length - 1];
        // The review keeps the briefing identity so the panel can still show
        // when it was prepared after the boundary moves.
        reviews.set(String(selection.id), {
            scope: scope,
            revision: plan.briefing.revision,
            createdAt: plan.briefing.createdAt,
            goal: plan.briefing.goal,
            next: plan.briefing.next,
            due: plan.briefing.due,
            throughSequence: last.sequence,
            throughId: last.id,
            acknowledgedAt: new Date().toISOString(),
            reviewed: true
        });
        const status = document.getElementById('conversation-status');
        if (status) status.textContent = t('handoff-catchup-reviewed', 'Briefing reviewed. Ownership is unchanged.');
        // Ownership is deliberately untouched: the queue row and its owner stay
        // exactly as the server returned them.
        renderCatchUp({
            messages: plan.entries.map(function (entry) { return entry.message; }),
            events: (app.state.currentEvents || []),
            count: plan.entries.length,
            available: true
        });
        return true;
    }

    function requestHistory() {
        syncScope();
        const selection = app.state.conversationSelection || app.state.current;
        if (!selection || typeof app._loadConversationThread !== 'function') return false;
        app._loadConversationThread(selection);
        return true;
    }

    function syncScope() {
        const next = workspace();
        if (next === scope) return;
        scope = next;
        reviews.clear();
        app._catchUpPlan = null;
        hidePanel();
        if (app.state.current || app.state.conversationSelection) {
            app.state.current = null;
            app.state.conversationSelection = null;
            app.state.currentEvents = [];
            const panel = document.getElementById('handoffConversation');
            if (panel) panel.classList.add('hidden');
            const thread = document.getElementById('conversation-thread');
            if (thread) thread.textContent = '';
        }
    }

    const baseOpen = app.openConversation;
    app.openConversation = function (id) {
        syncScope();
        hidePanel();
        app._catchUpPlan = null;
        return baseOpen.call(this, id);
    };

    const baseClose = app.closeConversation;
    app.closeConversation = function () {
        app._catchUpPlan = null;
        hidePanel();
        return baseClose.call(this);
    };

    const baseRender = app._renderThread;
    if (typeof baseRender === 'function') {
        app._renderThread = function (data) {
            const result = baseRender.call(this, data);
            renderCatchUp(data);
            return result;
        };
    }

    app.catchUpPlan = catchUpPlan;
    app.briefingReview = function (id) { syncScope(); return reviews.get(String(id)) || null; };
    app.acknowledgeBriefing = acknowledge;
    window.addEventListener?.('gb:session:ready', syncScope);
    window.addEventListener?.('gb:session:cleared', syncScope);
})(window.HandoffApp);
