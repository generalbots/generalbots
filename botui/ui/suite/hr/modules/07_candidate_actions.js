/* #3526 — a restricted profile beside the queue with three explicit next
 * actions. Linking never converts a directory contact into an employee. */
(function (app) {
    'use strict';
    if (!app) return;
    var selectedId = null;

    function t(key, fallback, params) {
        var text = fallback;
        try { if (window.gbT) text = window.gbT(key, fallback, params) || fallback; }
        catch (error) { text = fallback; }
        return Object.keys(params || {}).reduce(function (out, name) {
            return out.split('{' + name + '}').join(String(params[name]));
        }, text);
    }

    function roleAllowed() {
        var session = window.__GB_SESSION__ || {};
        var role = String(session.role || '').toLowerCase();
        if (!role) return true;
        return ['admin', 'owner', 'superadmin', 'hr', 'recruiter', 'hiring_manager'].indexOf(role) !== -1;
    }

    function detailHost() { return document.getElementById('hrCandidateDetail'); }

    function read(card, selector) {
        var node = card && card.querySelector(selector);
        return node ? String(node.textContent || '').trim() : '';
    }

    function renderDetail(card) {
        var host = detailHost();
        if (!host) return;
        if (!card) {
            host.hidden = true;
            host.innerHTML = '';
            return;
        }
        host.hidden = false;
        var name = read(card, '.job-title') || t('hr-none', 'Candidate');
        var meta = Array.prototype.slice.call(card.querySelectorAll('.job-meta span'))
            .map(function (node) { return node.textContent.trim(); }).filter(Boolean);
        var current = read(card, '.hr-review-line');
        var history = read(card, '.hr-review-detail');
        var allowed = roleAllowed();
        host.innerHTML = '<header class="hr-candidate-detail-head"><h3>' + app.esc(name) + '</h3>' +
            '<button type="button" class="btn-secondary" data-hr-detail-close>' +
            app.esc(t('action-close', 'Close')) + '</button></header>' +
            '<p class="hr-candidate-detail-meta">' + app.esc(meta.join(' · ')) + '</p>' +
            '<p class="hr-candidate-detail-why"><strong>' + app.esc(t('hr-review-why', 'Why this record awaits review')) +
            '</strong>: ' + app.esc(current || t('hr-review-why-unclassified', 'This import carries no explicit application evidence.')) + '</p>' +
            '<p class="hr-candidate-detail-note">' + app.esc(t('hr-profile-restricted',
                'Recruitment access is required to open the profile and stage history.')) + ' ' +
            app.esc(t('hr-access-separate', 'Employee, payroll and benefits access stays separate from recruitment.')) + '</p>' +
            '<h4>' + app.esc(t('hr-stage-history', 'Stage history')) + '</h4>' +
            '<div class="hr-candidate-history">' + app.esc(history || t('kyc-decisions-empty', 'No decisions recorded for this case.')) + '</div>' +
            (allowed ? '<label class="hr-candidate-detail-reason"><span>' + app.esc(t('hr-review-reason', 'Reason')) +
                '</span><textarea rows="3" data-hr-detail-reason>' +
                app.esc(t('hr-review-reason-placeholder', 'Why this decision?')) + '</textarea></label>' +
                '<div class="hr-candidate-detail-actions">' +
                '<button type="button" class="btn-secondary" data-hr-detail-action="link">' +
                app.esc(t('hr-link-existing', 'Link existing contact')) + '</button>' +
                '<button type="button" class="btn-secondary" data-hr-detail-action="request_info">' +
                app.esc(t('hr-request-info', 'Request information')) + '</button>' +
                '<button type="button" class="btn-primary" data-hr-detail-action="advance">' +
                app.esc(t('hr-advance', 'Advance')) + '</button></div>' +
                '<p class="hr-candidate-detail-status" role="status" aria-live="polite" data-hr-detail-status></p>'
                : '<p class="hr-candidate-detail-note" role="status">' +
                app.esc(t('hr-queue-restricted', 'HR administrator access required')) + '</p>');
    }

    function selectCard(card) {
        selectedId = card ? card.getAttribute('data-contact') : null;
        document.querySelectorAll('.hr-candidate-card.is-selected').forEach(function (node) {
            node.classList.remove('is-selected');
        });
        if (card) card.classList.add('is-selected');
        renderDetail(card);
    }

    async function saveAction(action) {
        var id = selectedId;
        var host = detailHost();
        var status = host && host.querySelector('[data-hr-detail-status]');
        var reasonField = host && host.querySelector('[data-hr-detail-reason]');
        var reason = reasonField ? reasonField.value.trim() : '';
        if (!id) return;
        if (!reason) {
            reason = action === 'link'
                ? t('hr-link-reason', 'Linked to the existing directory contact without creating an employee record.')
                : t('hr-request-info-reason', 'Requested the missing application information.');
            if (reasonField) reasonField.value = reason;
        }
        if (status) status.textContent = t('label-loading', 'Loading...');
        try {
            await app.fetchApi('/candidates/' + encodeURIComponent(id), {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ disposition: action, reason: reason })
            });
            app.showFeedback(t('hr-review-saved', 'Review saved.'), 'success');
            await app.loadCandidates();
            var card = document.querySelector('.hr-candidate-card[data-contact="' + String(id).replace(/"/g, '') + '"]');
            if (card) selectCard(card);
        } catch (error) {
            var denied = String(error && error.status) === '401' || String(error && error.status) === '403';
            if (status) {
                status.textContent = denied
                    ? t('hr-queue-restricted', 'HR administrator access required')
                    : t('hr-review-failed', 'Could not save the review.');
            }
        }
    }

    function bind() {
        document.addEventListener('click', function (event) {
            var action = event.target.closest && event.target.closest('[data-hr-detail-action]');
            if (action) {
                var kind = action.getAttribute('data-hr-detail-action');
                if (kind === 'advance') {
                    var card = document.querySelector('.hr-candidate-card[data-contact="' + String(selectedId).replace(/"/g, '') + '"]');
                    var details = card && card.querySelector('.hr-review-panel');
                    var select = card && card.querySelector('[data-hr-disposition]');
                    if (select) {
                        select.value = 'advance';
                        select.dispatchEvent(new Event('change', { bubbles: true }));
                    }
                    if (details) { details.open = true; details.scrollIntoView({ block: 'nearest' }); }
                    return;
                }
                saveAction(kind);
                return;
            }
            if (event.target.closest('[data-hr-detail-close]')) {
                selectCard(null);
                return;
            }
            var card = event.target.closest('.hr-candidate-card');
            if (!card || event.target.closest('button, select, input, textarea, summary, a')) return;
            selectCard(card);
        });
    }

    function bindChat() {
        var button = document.getElementById('hr-ask-chat');
        var host = document.getElementById('hr-chat-host');
        if (!button || !host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
        button.addEventListener('click', function () {
            window.GBEntityChat.attach(host, {
                id: 'hr',
                entity: { type: 'app', id: 'hr', name: t('hr-chat-context', 'Recruitment review') },
                context: selectedId ? t('hr-chat-context', 'Recruitment review') : '',
                question: t('hr-chat-question', 'What is the next step for this review stage?'),
                recheck: function () {
                    return fetch('/api/hr/candidates', { credentials: 'same-origin' })
                        .then(function (response) { return response.ok; }).catch(function () { return false; });
                }
            });
            var field = host.querySelector('.gb-entity-question');
            if (field) field.focus();
        });
    }

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', function () { bind(); bindChat(); });
    } else {
        bind();
        bindChat();
    }
})(window.__gbHr = window.__gbHr || {});
