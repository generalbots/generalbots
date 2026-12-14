/* #3526 — review candidates side by side: a restricted profile beside the
 * queue with three explicit next actions and a visible permission boundary.
 * Linking never turns a directory contact into an employee; review writes stay
 * administrator-only on the server. */
(function (app) {
    'use strict';
    if (!app) return;

    // Roles the review surface recognises. `/api/auth` mints `admin`/`user`;
    // the wider names cover deployments that map HR groups to a role claim.
    var DECIDE_ROLES = ['admin', 'owner', 'superadmin', 'hr', 'recruiter', 'hiring_manager'];
    var selectedId = null;
    // `null` means "not proved yet": the pane stays restricted until /api/auth
    // answers, so a stale or missing session can never expose the actions.
    var accessAllowed = null;

    function t(key, fallback, params) {
        var text = fallback;
        try { if (window.gbT) text = window.gbT(key, fallback, params) || fallback; }
        catch (error) { text = fallback; }
        return Object.keys(params || {}).reduce(function (out, name) {
            return out.split('{' + name + '}').join(String(params[name]));
        }, text);
    }

    function el(id) { return document.getElementById(id); }

    function sessionRole() {
        var session = window.__GB_SESSION__ || {};
        return String(session.role || '').toLowerCase();
    }

    function roleVerdict() {
        var current = sessionRole();
        if (!current) return null;
        return DECIDE_ROLES.indexOf(current) !== -1;
    }

    function canDecide() {
        var verdict = roleVerdict();
        return verdict === null ? accessAllowed === true : verdict;
    }

    function detailHost() { return el('hrCandidateDetail'); }

    function read(card, selector) {
        var node = card && card.querySelector(selector);
        return node ? String(node.textContent || '').trim() : '';
    }

    function metaOf(card) {
        return Array.prototype.slice.call(card.querySelectorAll('.job-meta span'))
            .map(function (node) { return node.textContent.trim(); }).filter(Boolean);
    }

    function actionButton(kind, labelKey, label, hintKey, hint, primary) {
        return '<div class="hr-candidate-action">' +
            '<button type="button" class="' + (primary ? 'btn-primary' : 'btn-secondary') +
            '" data-hr-detail-action="' + kind + '">' + app.esc(t(labelKey, label)) + '</button>' +
            '<p class="hr-candidate-action-hint">' + app.esc(t(hintKey, hint)) + '</p></div>';
    }

    function closeButton() {
        return '<button type="button" class="btn-secondary" data-hr-detail-close>' +
            app.esc(t('action-close', 'Close')) + '</button>';
    }

    function restrictedProfile(card) {
        var name = read(card, '.job-title') || t('hr-none', 'Candidate');
        var meta = metaOf(card);
        return '<header class="hr-candidate-detail-head"><h3>' +
            app.esc(t('hr-restricted-profile', 'Restricted candidate profile')) + '</h3>' +
            closeButton() + '</header>' +
            '<p class="hr-candidate-detail-meta">' + app.esc(name) +
            (meta.length ? ' · ' + app.esc(meta.join(' · ')) : '') + '</p>' +
            '<p class="hr-candidate-detail-why" role="status">' +
            app.esc(t('hr-profile-restricted',
                'Recruitment access is required to open the profile and stage history.')) +
            '</p>' +
            '<p class="hr-candidate-detail-note">' +
            app.esc(t('hr-access-separate',
                'Employee, payroll and benefits access stays separate from recruitment.')) +
            '</p>';
    }

    function allowedDetail(card) {
        var name = read(card, '.job-title') || t('hr-none', 'Candidate');
        var meta = metaOf(card);
        var current = read(card, '.hr-review-line');
        var history = read(card, '.hr-review-detail');
        return '<header class="hr-candidate-detail-head"><h3>' + app.esc(name) + '</h3>' +
            closeButton() + '</header>' +
            (meta.length ? '<p class="hr-candidate-detail-meta">' + app.esc(meta.join(' · ')) + '</p>' : '') +
            '<p class="hr-candidate-detail-why"><strong>' +
            app.esc(t('hr-review-why', 'Why this record awaits review')) + '</strong>: ' +
            app.esc(current || t('hr-review-why-unclassified',
                'This import carries no explicit application evidence.')) + '</p>' +
            '<p class="hr-candidate-detail-note">' +
            app.esc(t('hr-access-separate',
                'Employee, payroll and benefits access stays separate from recruitment.')) +
            '</p>' +
            '<h4>' + app.esc(t('hr-stage-history', 'Stage history')) + '</h4>' +
            '<div class="hr-candidate-history">' +
            app.esc(history || t('kyc-decisions-empty', 'No decisions recorded for this case.')) +
            '</div>' +
            '<label class="hr-candidate-detail-reason"><span>' +
            app.esc(t('hr-review-reason', 'Reason')) + '</span>' +
            '<textarea rows="3" data-hr-detail-reason placeholder="' +
            app.escAttr(t('hr-review-reason-placeholder', 'Why this decision?')) + '"></textarea></label>' +
            '<div class="hr-candidate-detail-actions">' +
            actionButton('link', 'hr-link-existing', 'Link existing contact',
                'hr-link-hint', 'Link the existing directory contact without converting it to an employee.', false) +
            actionButton('request_info', 'hr-request-info', 'Request information',
                'hr-request-info-hint', 'Ask for the missing information; the record stays in recruitment.', false) +
            actionButton('advance', 'hr-advance', 'Advance',
                'hr-advance-hint', 'Advance to a vacancy. A reason and the proper role are required.', true) +
            '</div>' +
            '<p class="hr-candidate-detail-status" role="status" aria-live="polite" data-hr-detail-status></p>';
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
        // A card rendered without the decision form means the review read was
        // denied: the same boundary keeps the detail pane restricted.
        var denied = !canDecide() || !card.querySelector('.hr-review-panel');
        host.innerHTML = denied ? restrictedProfile(card) : allowedDetail(card);
    }

    function selectCard(card) {
        selectedId = card ? card.getAttribute('data-contact') : null;
        Array.prototype.forEach.call(document.querySelectorAll('.hr-candidate-card.is-selected'),
            function (node) {
                node.classList.remove('is-selected');
                node.removeAttribute('aria-current');
            });
        if (card) {
            card.classList.add('is-selected');
            card.setAttribute('aria-current', 'true');
        }
        renderDetail(card);
    }

    function findCard(id) {
        var host = el('hrCandidateList');
        if (!host || !id) return null;
        var escaped = String(id).replace(/\\/g, '\\\\').replace(/"/g, '\\"');
        return host.querySelector('.hr-candidate-card[data-contact="' + escaped + '"]');
    }

    function reselect() {
        var host = el('hrCandidateList');
        if (!host) return;
        var cards = host.querySelectorAll('.hr-candidate-card');
        Array.prototype.forEach.call(cards, function (card) {
            card.setAttribute('tabindex', '0');
        });
        var current = selectedId ? findCard(selectedId) : null;
        if (!current && cards.length) current = cards[0];
        selectCard(current);
    }

    function openReview(card, reason) {
        if (!card) return;
        var details = card.querySelector('.hr-review-panel');
        var select = card.querySelector('[data-hr-disposition]');
        if (select) {
            select.value = 'advance';
            select.dispatchEvent(new Event('change', { bubbles: true }));
        }
        var targetReason = card.querySelector('[data-hr-reason]');
        if (targetReason && reason) targetReason.value = reason;
        if (details) {
            details.open = true;
            if (typeof details.scrollIntoView === 'function') {
                details.scrollIntoView({ block: 'nearest' });
            }
        }
        var vacancy = card.querySelector('[data-hr-vacancy]');
        if (vacancy) vacancy.focus();
    }

    function setStatus(text) {
        var host = detailHost();
        var status = host && host.querySelector('[data-hr-detail-status]');
        if (status) status.textContent = text;
    }

    async function saveAction(kind) {
        var id = selectedId;
        if (!id) return;
        if (!canDecide()) {
            setStatus(t('hr-queue-restricted', 'HR administrator access required'));
            return;
        }
        var host = detailHost();
        var card = findCard(id);
        var reasonField = host && host.querySelector('[data-hr-detail-reason]');
        var reason = reasonField ? reasonField.value.trim() : '';
        if (kind === 'advance') {
            openReview(card, reason);
            return;
        }
        if (!reason) {
            reason = kind === 'link'
                ? t('hr-link-reason',
                    'Linked to the existing directory contact without creating an employee record.')
                : t('hr-request-info-reason', 'Requested the missing application information.');
            if (reasonField) reasonField.value = reason;
        }
        setStatus(t('label-loading', 'Loading...'));
        try {
            await app.fetchApi('/candidates/' + encodeURIComponent(id), {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ disposition: kind, reason: reason })
            });
            app.showFeedback(t('hr-review-saved', 'Review saved.'), 'success');
            await app.loadCandidates();
            reselect();
            setStatus(t('hr-review-saved', 'Review saved.'));
        } catch (error) {
            var denied = String(error && error.status) === '401' ||
                String(error && error.status) === '403';
            setStatus(denied
                ? t('hr-queue-restricted', 'HR administrator access required')
                : t('hr-review-failed', 'Could not save the review.'));
            if (denied) await recheckAccess(false);
        }
    }

    async function recheckAccess(clearWhenDenied) {
        try {
            var response = await fetch('/api/auth', { credentials: 'same-origin' });
            var data = response.ok ? await response.json() : null;
            var authRole = String((data && data.role) || '').toLowerCase();
            if (authRole) {
                window.__GB_SESSION__ = Object.assign({}, window.__GB_SESSION__ || {},
                    { role: authRole });
            }
            accessAllowed = authRole ? roleVerdict() === true : false;
        } catch (error) {
            accessAllowed = false;
        }
        if (!canDecide() && clearWhenDenied && selectedId) {
            selectedId = null;
            renderDetail(null);
            app.showFeedback(t('hr-queue-restricted', 'HR administrator access required'), 'error');
        }
        reselect();
        return accessAllowed;
    }

    function bind() {
        document.addEventListener('click', function (event) {
            var action = event.target.closest && event.target.closest('[data-hr-detail-action]');
            if (action) {
                saveAction(action.getAttribute('data-hr-detail-action'));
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
        document.addEventListener('keydown', function (event) {
            if (event.key === 'Escape' && selectedId) {
                selectCard(null);
                return;
            }
            var card = event.target.closest && event.target.closest('.hr-candidate-card');
            if (!card || (event.key !== 'Enter' && event.key !== ' ')) return;
            if (event.target.closest('button, select, input, textarea, summary, a')) return;
            event.preventDefault();
            selectCard(card);
        });
        document.addEventListener('gb:session:ready', function () { recheckAccess(true); });
        document.addEventListener('visibilitychange', function () {
            if (!document.hidden) recheckAccess(true);
        });
        var host = el('hrCandidateList');
        if (host && typeof window.MutationObserver === 'function') {
            new window.MutationObserver(reselect).observe(host, { childList: true });
        }
        reselect();
        recheckAccess(false);
    }

    function bindChat() {
        var button = el('hr-ask-chat');
        var host = el('hr-chat-host');
        if (!button || !host || !window.GBEntityChat ||
            typeof window.GBEntityChat.attach !== 'function') return;
        button.addEventListener('click', function () {
            window.GBEntityChat.attach(host, {
                id: 'hr',
                entity: { type: 'app', id: 'hr', name: t('hr-chat-context', 'Recruitment review') },
                context: selectedId ? t('hr-chat-context', 'Recruitment review') : '',
                question: t('hr-chat-question', 'What is the next step for this review stage?'),
                recheck: function () { return recheckAccess(false); }
            });
            var field = host.querySelector('.gb-entity-question');
            if (field) field.focus();
        });
    }

    // Offline tests drive these without a browser.
    app.candidateActions = {
        canDecide: canDecide,
        renderDetail: renderDetail,
        selectCard: selectCard,
        reselect: reselect,
        recheckAccess: recheckAccess,
        saveAction: saveAction,
        setAccess: function (value) { accessAllowed = value; }
    };

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', function () { bind(); bindChat(); });
    } else {
        bind();
        bindChat();
    }
})(window.__gbHr = window.__gbHr || {});
