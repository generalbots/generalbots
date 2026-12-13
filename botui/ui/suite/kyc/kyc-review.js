/* #3531 — grouped review queue, checklist detail and restricted evidence. */
(function (window) {
    'use strict';
    var selectedId = null;
    var accessAllowed = null;

    function t(key, fallback, params) {
        var text = fallback;
        try { if (window.gbT) text = window.gbT(key, fallback, params) || fallback; }
        catch (error) { text = fallback; }
        return Object.keys(params || {}).reduce(function (out, name) {
            return out.split('{' + name + '}').join(String(params[name]));
        }, text);
    }

    function esc(value) {
        return String(value == null ? '' : value)
            .replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
            .replace(/"/g, '&quot;').replace(/'/g, '&#39;');
    }

    function role() {
        var session = window.__GB_SESSION__ || {};
        return String(session.role || '').toLowerCase();
    }

    function canDecide() {
        var current = role();
        if (!current) return accessAllowed !== false;
        if (['admin', 'owner', 'superadmin', 'compliance', 'reviewer', 'kyc', 'auditor'].indexOf(current) !== -1) return true;
        return false;
    }

    function ageBucket(value) {
        var date = new Date(value || 0);
        var hours = (Date.now() - date.getTime()) / 3600000;
        if (!Number.isFinite(hours) || hours < 0) return 'new';
        if (hours <= 72) return 'new';
        if (hours <= 168) return 'week';
        return 'old';
    }

    function ageKey(bucket) {
        return bucket === 'week' ? 'kyc-age-week' : bucket === 'old' ? 'kyc-age-old' : 'kyc-age-new';
    }

    function statusKey(status) {
        var value = String(status || '').toLowerCase();
        if (value === 'approved') return 'verified';
        if (value === 'rejected' || value === 'expired') return 'failed';
        if (value === 'pending' || value === 'under_review' || value === 'incomplete' || value === 'liveness_required') return 'pending';
        return 'pending';
    }

    function groupLabel(status) {
        return t('kyc-group-' + statusKey(status), String(status || 'Pending'));
    }

    function stepState(caseRow, documentName) {
        var status = String(caseRow.status || '').toLowerCase();
        if (status === 'approved') return 'verified';
        if (status === 'expired') return 'expired';
        if (!documentName || status === 'rejected') return 'missing';
        return 'pending';
    }

    function checklist(caseRow) {
        var docs = Array.isArray(caseRow.documents) ? caseRow.documents : [];
        var steps = docs.length ? docs : [''];
        return steps.map(function (name) {
            var state = stepState(caseRow, name);
            var label = state === 'verified' ? t('kyc-step-verified', 'Verified step')
                : state === 'expired' ? t('kyc-step-expired', 'Expired document')
                    : state === 'missing' ? t('kyc-step-missing', 'Missing document')
                        : t('kyc-step-pending', 'Pending review');
            return '<li class="kyc-checklist-step" data-step-state="' + state + '">' +
                '<span class="kyc-checklist-mark" aria-hidden="true">' +
                (state === 'verified' ? '✓' : state === 'missing' || state === 'expired' ? '!' : '·') + '</span>' +
                '<span>' + esc(name || label) + '</span><span class="kyc-checklist-state">' + esc(label) + '</span></li>';
        }).join('');
    }

    function formatDate(value) {
        if (!value) return '—';
        var date = new Date(value);
        if (isNaN(date.getTime())) return String(value);
        try { return date.toLocaleString(); } catch (error) { return date.toISOString().slice(0, 16).replace('T', ' '); }
    }

    function renderDetail(caseRow) {
        var host = document.getElementById('kyc-review-detail');
        if (!host) return;
        if (!caseRow || !canDecide()) {
            host.hidden = true;
            host.innerHTML = '';
            return;
        }
        host.hidden = false;
        var terminal = ['approved', 'rejected', 'expired'].indexOf(String(caseRow.status)) !== -1;
        var terminalLabel = t('kyc-review-time', 'Review recorded') + ': ' + formatDate(caseRow.decided_at || caseRow.completed_at);
        var actions = terminal ? '' :
            '<div class="kyc-review-actions">' +
            '<button type="button" class="kyc-btn kyc-btn-success" data-kyc-detail-action="approve">' +
            esc(t('xrm-kyc-approve', 'Approve')) + '</button>' +
            '<button type="button" class="kyc-btn kyc-btn-danger" data-kyc-detail-action="reject">' +
            esc(t('xrm-kyc-reject', 'Reject')) + '</button></div>';
        host.innerHTML = '<header class="kyc-review-head"><h2>' + esc(caseRow.kind || 'Identity check') +
            '</h2><button type="button" class="kyc-btn" data-kyc-detail-close>' +
            esc(t('action-close', 'Close')) + '</button></header>' +
            '<p class="kyc-review-meta"><span class="kyc-badge ' + statusKey(caseRow.status) + '">' +
            esc(groupLabel(caseRow.status)) + '</span> · ' + esc(formatDate(caseRow.created_at)) + '</p>' +
            '<h3>' + esc(t('kyc-checklist', 'Verification checklist')) + '</h3>' +
            '<ul class="kyc-checklist">' + checklist(caseRow) + '</ul>' +
            '<p class="kyc-review-evidence-note">' + esc(t('kyc-no-evidence',
                'Document evidence is handled in the separate documents view.')) + '</p>' +
            '<h3>' + esc(t('hr-stage-history', 'Stage history')) + '</h3>' +
            '<div class="kyc-review-history" data-kyc-history-host>' +
            esc(t('label-loading', 'Loading...')) + '</div>' +
            (caseRow.decided_at ? '<p class="kyc-review-meta">' + esc(terminalLabel) + '</p>' : '') +
            actions;
        loadHistory(caseRow.id);
    }

    async function loadHistory(id) {
        var host = document.querySelector('[data-kyc-history-host]');
        if (!host || !window._kyc || typeof window._kyc.apiCall !== 'function') return;
        try {
            var data = await window._kyc.apiCall('/api/kyc/verifications/' + encodeURIComponent(id) + '/decisions');
            var list = Array.isArray(data) ? data : [];
            host.innerHTML = list.length ? list.map(function (entry) {
                return '<div class="kyc-history-row"><span>' + esc(formatDate(entry.decided_at)) +
                    '</span><span>' + esc(entry.actor_name || entry.actor || '—') + '</span><span>' +
                    esc((entry.from_status || '') + ' → ' + (entry.to_status || '')) +
                    (entry.reason ? ' · ' + esc(entry.reason) : '') + '</span></div>';
            }).join('') : '<p>' + esc(t('kyc-decisions-empty', 'No decisions recorded for this case.')) + '</p>';
        } catch (error) {
            host.innerHTML = '<p>' + esc(t('kyc-decisions-empty', 'No decisions recorded for this case.')) + '</p>';
        }
    }

    function render(verifications) {
        var grid = document.getElementById('verifications-grid');
        if (!grid) return;
        var rows = Array.isArray(verifications) ? verifications : [];
        if (!rows.length) {
            grid.innerHTML = '<div class="kyc-empty"><h3>' + esc(t('xrm-kyc-no-verifications', 'No Verifications')) +
                '</h3><p>' + esc(t('xrm-kyc-no-pending', 'No pending verifications at this time')) + '</p></div>';
            renderDetail(null);
            return;
        }
        var groups = {};
        rows.forEach(function (row) {
            var key = statusKey(row.status) + ':' + ageBucket(row.created_at);
            (groups[key] = groups[key] || []).push(row);
        });
        grid.innerHTML = Object.keys(groups).sort().map(function (key) {
            var parts = key.split(':');
            var groupRows = groups[key].sort(function (a, b) {
                return new Date(a.created_at || 0) - new Date(b.created_at || 0);
            });
            return '<section class="kyc-review-group"><h3>' + esc(groupLabel(parts[0])) + ' · ' +
                esc(t(ageKey(parts[1]), parts[1])) + '</h3>' + groupRows.map(function (row) {
                    var active = String(selectedId) === String(row.id);
                    return '<article class="kyc-card kyc-review-card' + (active ? ' is-selected' : '') + '" data-kyc-select="' +
                        esc(row.id) + '" tabindex="0" role="button">' +
                        '<div class="kyc-card-header"><span class="kyc-card-title">' + esc(row.kind || 'Identity check') +
                        '</span><span class="kyc-badge ' + statusKey(row.status) + '">' + esc(groupLabel(row.status)) + '</span></div>' +
                        '<p class="kyc-review-why">' + esc(t('hr-review-why', 'Why this record awaits review')) + ': ' +
                        esc(row.reasons && row.reasons.length ? row.reasons.join(', ') : t('kyc-step-pending', 'Pending review')) + '</p>' +
                        '<p class="kyc-review-meta">' + esc(formatDate(row.created_at)) + '</p></article>';
                }).join('') + '</section>';
        }).join('');
        var current = rows.filter(function (row) { return String(row.id) === String(selectedId); })[0] || null;
        if (!current) selectedId = null;
        renderDetail(current);
    }

    function select(id) {
        selectedId = id;
        var rows = window._kyc && typeof window._kyc.getVerifications === 'function'
            ? window._kyc.getVerifications() : [];
        render(rows);
        var card = document.querySelector('[data-kyc-select="' + String(id).replace(/"/g, '') + '"]');
        if (card) card.focus({ preventScroll: true });
    }

    async function recheckAccess(clearWhenDenied) {
        try {
            var response = await fetch('/api/auth', { credentials: 'same-origin' });
            var data = response.ok ? await response.json() : null;
            var authRole = String((data && data.role) || '').toLowerCase();
            if (authRole) {
                window.__GB_SESSION__ = Object.assign({}, window.__GB_SESSION__ || {}, { role: authRole });
            }
            accessAllowed = canDecide();
        } catch (error) {
            accessAllowed = false;
        }
        if (!canDecide() && clearWhenDenied) {
            selectedId = null;
            renderDetail(null);
            if (window._kyc && window._kyc.showFeedback) {
                window._kyc.showFeedback(t('kyc-access-revoked',
                    'Access changed. The review detail was cleared.'), 'error');
            }
        }
        var rows = window._kyc && typeof window._kyc.getVerifications === 'function'
            ? window._kyc.getVerifications() : [];
        render(rows);
        return accessAllowed;
    }

    function history(id, apiCall) {
        var host = document.querySelector('[data-kyc-history-host]');
        if (!host) return select(id);
        var target = id || selectedId;
        if (target) loadHistory(target);
    }

    function bind() {
        document.addEventListener('click', function (event) {
            var card = event.target.closest && event.target.closest('[data-kyc-select]');
            if (card) {
                event.preventDefault();
                select(card.getAttribute('data-kyc-select'));
                return;
            }
            if (event.target.closest('[data-kyc-detail-close]')) {
                selectedId = null;
                renderDetail(null);
                return;
            }
            if (event.target.closest('[data-kyc-detail-action="approve"]') && selectedId && canDecide()) {
                if (window._kyc) window._kyc.verifyUser(selectedId);
                return;
            }
            if (event.target.closest('[data-kyc-detail-action="reject"]') && selectedId && canDecide()) {
                if (window._kyc) window._kyc.rejectUser(selectedId);
            }
        });
        document.addEventListener('keydown', function (event) {
            var card = event.target.closest && event.target.closest('[data-kyc-select]');
            if (!card) return;
            if (event.key !== 'Enter' && event.key !== ' ') return;
            event.preventDefault();
            select(card.getAttribute('data-kyc-select'));
        });
        document.addEventListener('gb:session:ready', function () { recheckAccess(true); });
        document.addEventListener('visibilitychange', function () {
            if (!document.hidden) recheckAccess(true);
        });
        recheckAccess(false);
    }

    function bindChat() {
        var button = document.getElementById('kyc-ask-chat');
        var host = document.getElementById('kyc-chat-host');
        if (!button || !host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== 'function') return;
        button.addEventListener('click', function () {
            window.GBEntityChat.attach(host, {
                id: 'kyc',
                entity: { type: 'app', id: 'kyc', name: t('kyc-chat-context', 'KYC verification checklist') },
                context: selectedId ? t('kyc-chat-context', 'KYC verification checklist') : '',
                question: t('kyc-chat-question', 'What does the active checklist step require?'),
                recheck: function () { return recheckAccess(false); }
            });
            var field = host.querySelector('.gb-entity-question');
            if (field) field.focus();
        });
    }

    window.GBKycReview = { render: render, history: history, recheckAccess: recheckAccess, select: select };
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', function () { bind(); bindChat(); });
    } else {
        bind();
        bindChat();
    }
})(window);
