/* #3531 — guided review queue, explicit checklist and restricted evidence. */
(function (window) {
    'use strict';
    var M = window.GBKycReviewModel;
    if (!M) return;
    var selectedId = null;
    var accessAllowed = false;
    var currentRole = '';
    var checked = {};

    var DECIDE_ROLES = ['admin', 'superadmin'];
    var VIEW_ROLES = DECIDE_ROLES.concat(['owner', 'compliance', 'reviewer', 'kyc', 'auditor']);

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

    function allowed(roles) {
        return accessAllowed && roles.indexOf(currentRole) !== -1;
    }

    function canDecide() { return allowed(DECIDE_ROLES); }
    function canViewEvidence() { return allowed(VIEW_ROLES); }

    function setCheck(caseId, key, value) {
        if (!caseId || !key) return;
        var id = String(caseId);
        checked[id] = checked[id] || {};
        if (value) checked[id][key] = true;
        else delete checked[id][key];
    }

    function isReady(caseRow) {
        if (!caseRow) return false;
        if (M.isTerminal(caseRow)) return true;
        var items = M.checksFor(caseRow, canViewEvidence());
        var map = checked[String(caseRow.id)] || {};
        return M.canApproveChecklist(items, map);
    }

    function renderEvidence(caseRow) {
        var evidence = M.evidenceFor(caseRow, canViewEvidence());
        var title = '<h3>' + esc(t('kyc-evidence-title', 'Evidence')) + '</h3>';
        if (!evidence.allowed) {
            return '<section class="kyc-review-evidence" data-kyc-evidence="restricted" role="note">' +
                title + '<p class="kyc-review-evidence-note">' +
                esc(t('kyc-restricted-evidence',
                    'Evidence previews and decision actions are hidden for your role.')) +
                '</p></section>';
        }
        var list = evidence.items.length
            ? '<ul class="kyc-evidence-list">' + evidence.items.map(function (item) {
                var meta = M.stateLabel(item.state) +
                    (item.expiry ? ' · ' + t('kyc-mvp-expires', 'Expires') + ': ' + esc(formatDate(item.expiry)) : '');
                var openLink = item.image && item.image.indexOf('/suite/kyc/samples/') === 0
                    ? ' <a class="kyc-evidence-link" target="_blank" rel="noopener" href="' +
                        esc(item.image) + '">' + esc(t('kyc-mvp-open-evidence', 'Open evidence')) + '</a>'
                    : '';
                return '<li class="kyc-evidence-item" data-step-state="' + esc(item.state) + '">' +
                    '<span class="kyc-evidence-reference">' + esc(item.reference) + '</span>' +
                    '<span>' + esc(item.name) + openLink + '</span>' +
                    '<span class="kyc-review-meta">' + esc(meta) + '</span></li>';
            }).join('') + '</ul>'
            : '<p class="kyc-review-evidence-note">' +
                esc(t('kyc-mvp-no-documents', 'No documents on file')) + '</p>';
        return '<section class="kyc-review-evidence" data-kyc-evidence="available">' +
            title + list + '<p class="kyc-review-evidence-note">' +
            esc(t('kyc-no-evidence',
                'Document evidence is handled in the separate documents view.')) +
            '</p></section>';
    }

    function renderChecklist(caseRow) {
        var items = M.checksFor(caseRow, canViewEvidence());
        var terminal = M.isTerminal(caseRow);
        var interactive = !terminal && canDecide();
        var map = checked[String(caseRow.id)] || {};
        return items.map(function (item) {
            var stateId = 'kyc-state-' + String(caseRow.id || 'case').replace(/[^a-zA-Z0-9_-]/g, '-') +
                '-' + String(item.key || 'step').replace(/[^a-zA-Z0-9_-]/g, '-');
            var toggle = interactive
                ? '<input type="checkbox" class="kyc-checklist-check" data-kyc-check="' +
                    esc(item.key) + '"' + (map[item.key] ? ' checked' : '') +
                    ' aria-label="' + esc(item.label) + '" aria-describedby="' + esc(stateId) + '">'
                : '';
            return '<li class="kyc-checklist-step" data-step-state="' + esc(item.state) +
                '" data-check-key="' + esc(item.key) + '">' +
                '<label class="kyc-checklist-label">' + toggle +
                '<span class="kyc-checklist-mark" aria-hidden="true">' +
                M.stateMark(item.state) + '</span>' +
                '<span class="kyc-checklist-copy"><span class="kyc-checklist-text">' +
                esc(item.label) + '</span><span class="kyc-checklist-hint">' +
                esc(item.hint) + '</span></span>' +
                '<span class="kyc-checklist-state" id="' + esc(stateId) + '">' + esc(M.stateLabel(item.state)) +
                '</span></label></li>';
        }).join('');
    }

    function progressText(caseRow) {
        var items = M.checksFor(caseRow, canViewEvidence());
        var map = checked[String(caseRow.id)] || {};
        var done = items.filter(function (item) { return map[item.key] === true; }).length;
        return t('kyc-review-progress', '{done} of {total} checks confirmed',
            { done: done, total: items.length });
    }

    function formatDate(value) {
        if (!value) return '—';
        var date = new Date(value);
        if (isNaN(date.getTime())) return String(value);
        // Calendar dates have no time zone. Keep an expiry on the entered day.
        if (/^\d{4}-\d{2}-\d{2}$/.test(value)) {
            return date.toLocaleDateString(undefined, { timeZone: 'UTC' });
        }
        try { return date.toLocaleString(); }
        catch (error) { return date.toISOString().slice(0, 16).replace('T', ' '); }
    }

    function renderDetail(caseRow) {
        var host = document.getElementById('kyc-review-detail');
        if (!host) return;
        if (host.parentElement && host.parentElement.setAttribute) host.parentElement.setAttribute('data-kyc-detail-open', caseRow ? 'true' : 'false');
        if (!caseRow) {
            host.hidden = true;
            host.innerHTML = '';
            return;
        }
        host.hidden = false;
        var terminal = M.isTerminal(caseRow);
        var ready = isReady(caseRow);
        var actions = '';
        if (!terminal) {
            if (canDecide()) {
                actions = '<div class="kyc-review-actions">' +
                    '<button type="button" class="kyc-btn kyc-btn-success" ' +
                    'data-kyc-detail-action="approve"' + (ready ? '' : ' disabled') + '>' +
                    esc(t('xrm-kyc-approve', 'Approve')) + '</button>' +
                    '<button type="button" class="kyc-btn kyc-btn-danger" ' +
                    'data-kyc-detail-action="reject">' +
                    esc(t('xrm-kyc-reject', 'Reject')) + '</button>' +
                    '<button type="button" class="kyc-btn" data-kyc-detail-action="flag">' +
                    esc(t('kyc-mvp-flag', 'Flag')) + '</button>' +
                    '<button type="button" class="kyc-btn" data-kyc-detail-action="add-document">' +
                    esc(t('kyc-mvp-add-document', 'Add document')) + '</button></div>' +
                    (ready ? '' : '<p class="kyc-review-required" data-kyc-required-note ' +
                        'role="status">' + esc(t('kyc-checklist-required',
                            'Confirm every required check before deciding.')) + '</p>');
            } else {
                actions = '<p class="kyc-review-readonly" role="note">' +
                    esc(t('kyc-checklist-readonly',
                        'Your role can view the checklist but cannot record a decision.')) + '</p>';
            }
        }
        var terminalLabel = t('kyc-review-time', 'Review recorded') + ': ' +
            formatDate(caseRow.decided_at || caseRow.completed_at);
        var summary = M.riskSummary(caseRow);
        var liveness = caseRow.liveness_score == null ? '' :
            '<p class="kyc-review-meta">' + esc(t('kyc-mvp-liveness-score', 'Liveness score')) + ': ' +
            esc(Number(caseRow.liveness_score).toFixed(2)) + '</p>';
        var flagged = M.flagSummary ? M.flagSummary(caseRow) : '';
        host.innerHTML = '<header class="kyc-review-head"><h2 tabindex="-1">' +
            esc(caseRow.legal_name || caseRow.kind || t('xrm-kyc-heading', 'Identity check')) +
            '</h2><button type="button" class="kyc-btn" data-kyc-detail-close>' +
            esc(t('kyc-review-back', 'Back')) + '</button></header>' +
            '<p class="kyc-review-meta"><span class="kyc-badge ' +
            M.statusKey(caseRow.status) + '">' + esc(M.groupLabel(caseRow.status)) +
            '</span>' + (caseRow.flagged ? ' <span class="kyc-badge pending">' +
                esc(t('kyc-mvp-flagged-badge', 'Flagged')) + '</span>' : '') +
            ' · ' + esc(formatDate(caseRow.created_at)) + '</p>' +
            (summary ? '<p class="kyc-review-meta">' + esc(summary) + '</p>' : '') + liveness +
            (flagged ? '<p class="kyc-review-meta">' + esc(flagged) + '</p>' : '') +
            '<h3>' + esc(t('kyc-review-guide', 'Guided review')) + '</h3>' +
            '<p class="kyc-review-guide-hint">' + esc(t('kyc-review-guide-hint',
                'Confirm every required check before recording a decision.')) + '</p>' +
            (canDecide() && !terminal
                ? '<p class="kyc-review-progress" data-kyc-progress role="status" ' +
                    'aria-live="polite">' + esc(progressText(caseRow)) + '</p>' : '') +
            '<ul class="kyc-checklist">' + renderChecklist(caseRow) + '</ul>' +
            renderEvidence(caseRow) +
            '<h3>' + esc(t('kyc-history-inline', 'Decision history')) + '</h3>' +
            '<div class="kyc-review-history" data-kyc-history-host>' +
            esc(t('label-loading', 'Loading...')) + '</div>' +
            (terminal ? '<p class="kyc-review-meta">' + esc(terminalLabel) + '</p>' : '') +
            actions;
        loadHistory(caseRow.id);
    }

    async function loadHistory(id) {
        var host = document.querySelector('[data-kyc-history-host]');
        if (!host || !window._kyc || typeof window._kyc.apiCall !== 'function') return;
        try {
            var data = await window._kyc.apiCall('/api/kyc/verifications/' +
                encodeURIComponent(id) + '/decisions');
            if (!Array.isArray(data)) throw new TypeError("Invalid KYC decision history");
            var list = data;
            host.innerHTML = list.length ? list.map(function (entry) {
                return '<div class="kyc-history-row"><span>' + esc(formatDate(entry.decided_at)) +
                    '</span><span>' + esc(entry.actor_name || entry.actor || '—') + '</span><span>' +
                    esc((entry.from_status || '') + ' → ' + (entry.to_status || '')) +
                    (entry.reason ? ' · ' + esc(entry.reason) : '') + '</span></div>';
            }).join('') : '<p>' + esc(t('kyc-decisions-empty',
                'No decisions recorded for this case.')) + '</p>';
        } catch (error) {
            host.innerHTML = '<p role="status" aria-live="polite">' + esc(t('kyc-decisions-load-failed',
                'Could not load decision history. Try again.')) + '</p>';
        }
    }

    function render(verifications, options) {
        var grid = document.getElementById('verifications-grid');
        if (!grid) return;
        var opts = options || {};
        var nav = window.GBKycReviewNav;
        var all = Array.isArray(verifications) ? verifications : [];
        if (nav && opts.refresh && nav.onRefresh(all, selectedId, M).left) selectedId = null;
        var rows = nav ? nav.visibleRows(all, M) : all;
        var navHost = document.getElementById('kyc-review-nav');
        if (nav && navHost) nav.renderBar(navHost, { rows: all, selectedId: selectedId, M: M, t: t, esc: esc, reliableCount: opts.reliableCount !== false });
        if (!rows.length) {
            selectedId = null;
            if (nav && navHost) nav.renderBar(navHost, { rows: all, selectedId: null, M: M, t: t, esc: esc, reliableCount: opts.reliableCount !== false });
            if (all.length && nav) {
                grid.innerHTML = '<div class="kyc-empty"><h3>' +
                    esc(t('xrm-kyc-no-verifications', 'No Verifications')) + '</h3><p>' +
                    esc(t('kyc-review-filter-empty',
                        'No pending cases. Turn off Pending only to see every case.')) + '</p></div>';
            } else if (window.gbStates) {
                window.gbStates.empty(grid, {
                    icon: 'search',
                    titleKey: 'xrm-kyc-no-verifications',
                    titleFallback: 'No Verifications',
                    descKey: 'xrm-kyc-no-pending',
                    descFallback: 'No pending verifications at this time',
                });
            } else {
                grid.innerHTML = '<div class="kyc-empty"><h3>' +
                    esc(t('xrm-kyc-no-verifications', 'No Verifications')) + '</h3><p>' +
                    esc(t('xrm-kyc-no-pending', 'No pending verifications at this time')) +
                    '</p></div>';
            }
            renderDetail(null);
            return;
        }
        var scrollTop = grid.scrollTop || 0;
        var groups = {};
        rows.forEach(function (row) {
            var key = M.groupCase(row);
            (groups[key] = groups[key] || []).push(row);
        });
        grid.innerHTML = Object.keys(groups).sort().map(function (key) {
            var parts = key.split(':');
            var groupRows = groups[key].sort(function (a, b) {
                return new Date(a.created_at || 0) - new Date(b.created_at || 0);
            });
            return '<section class="kyc-review-group"><h3>' + esc(M.groupLabel(parts[0])) +
                ' · ' + esc(t(M.ageKey(parts[1]), parts[1])) + '</h3>' +
                groupRows.map(function (row) {
                    var active = String(selectedId) === String(row.id);
                    return '<article class="kyc-card kyc-review-card' +
                        (active ? ' is-selected' : '') + '" data-kyc-select="' + esc(row.id) +
                        '" tabindex="0" role="button">' +
                        '<div class="kyc-card-header"><span class="kyc-card-title">' +
                        esc(row.kind || t('xrm-kyc-heading', 'Identity check')) +
                        '</span><span class="kyc-badge ' + M.statusKey(row.status) + '">' +
                        esc(M.groupLabel(row.status)) + '</span></div>' +
                        '<p class="kyc-review-why">' +
                        esc(t('hr-review-why', 'Why this record awaits review')) + ': ' +
                        esc(row.reasons && row.reasons.length
                            ? row.reasons.map(M.reasonLabel).join(', ')
                            : t('kyc-step-pending', 'Pending review')) +
                        '</p><p class="kyc-review-meta">' + esc(formatDate(row.created_at)) +
                        '</p></article>';
                }).join('') + '</section>';
        }).join('');
        grid.scrollTop = scrollTop;
        var current = rows.filter(function (row) {
            return String(row.id) === String(selectedId);
        })[0] || null;
        if (!current) selectedId = null;
        renderDetail(current);
    }

    function allRows() {
        return window._kyc && typeof window._kyc.getVerifications === 'function'
            ? window._kyc.getVerifications() : [];
    }

    function currentRow() {
        return allRows().find(row => String(row.id) === String(selectedId)) || null;
    }

    function syncGuide(caseRow) {
        if (!caseRow) return;
        var progress = document.querySelector('[data-kyc-progress]');
        if (progress) progress.textContent = progressText(caseRow);
        var approve = document.querySelector('[data-kyc-detail-action="approve"]');
        var ready = isReady(caseRow);
        if (approve) approve.disabled = !ready;
        var note = document.querySelector('[data-kyc-required-note]');
        if (note) note.hidden = ready;
    }

    function select(id) {
        if (window.GBKycReviewNav) window.GBKycReviewNav.clearNotice();
        selectedId = id;
        render(allRows());
        if (window.GBKycReviewNav) window.GBKycReviewNav.focusSelection(id, document);
    }
    function handleNav(action) {
        var nav = window.GBKycReviewNav;
        if (nav) nav.handleAction(action, { allRows: allRows, selectedId: function () { return selectedId; }, select: select, render: function (rows) { render(rows); }, hideDetail: function () { renderDetail(null); }, document: document, M: M });
    }

    async function recheckAccess(clearWhenDenied) {
        var hadEvidenceAccess = canViewEvidence();
        try {
            var response = await fetch('/api/auth/me', { credentials: 'same-origin', cache: 'no-store' });
            if (!response.ok) {
                accessAllowed = false;
            } else {
                var data = await response.json();
                var roles = Array.isArray(data.roles) ? data.roles.map(function (role) {
                    return String(role).toLowerCase();
                }) : [];
                currentRole = VIEW_ROLES.find(function (role) { return roles.indexOf(role) !== -1; }) || '';
                accessAllowed = !!currentRole && data.is_anonymous === false;
            }
        } catch (error) {
            accessAllowed = false;
        }
        if (hadEvidenceAccess && !canViewEvidence() && clearWhenDenied && selectedId) {
            selectedId = null;
            checked = {};
            renderDetail(null);
            if (window._kyc && window._kyc.showFeedback) {
                window._kyc.showFeedback(t('kyc-access-revoked',
                    'Access changed. The review detail was cleared.'), 'error');
            }
        }
        if (allRows().length) render(allRows());
        return accessAllowed;
    }

    function history(id) {
        var target = id || selectedId;
        if (!target) return;
        if (String(target) !== String(selectedId)) return select(target);
        var host = document.querySelector('[data-kyc-history-host]');
        if (host) loadHistory(target);
        else select(target);
    }

    function bind() {
        document.addEventListener('click', function (event) {
            var navBtn = event.target.closest && event.target.closest('[data-kyc-nav]');
            if (navBtn) {
                event.preventDefault();
                handleNav(navBtn.getAttribute('data-kyc-nav'));
                return;
            }
            var card = event.target.closest && event.target.closest('[data-kyc-select]');
            if (card) {
                event.preventDefault();
                select(card.getAttribute('data-kyc-select'));
                return;
            }
            if (event.target.closest('[data-kyc-detail-close]')) {
                handleNav('return-case');
                return;
            }
            if (event.target.closest('[data-kyc-detail-action="approve"]') &&
                selectedId && canDecide()) {
                if (!isReady(currentRow())) {
                    if (window._kyc && window._kyc.showFeedback) {
                        window._kyc.showFeedback(t('kyc-checklist-required',
                            'Confirm every required check before deciding.'), 'error');
                    }
                    return;
                }
                if (window._kyc) window._kyc.verifyUser(selectedId);
                return;
            }
            if (event.target.closest('[data-kyc-detail-action="reject"]') &&
                selectedId && canDecide()) {
                if (window._kyc) window._kyc.rejectUser(selectedId);
                return;
            }
            if (event.target.closest('[data-kyc-detail-action="flag"]') && selectedId && canDecide()) {
                if (window.GBKycMvp) window.GBKycMvp.flagCase(selectedId);
                return;
            }
            if (event.target.closest('[data-kyc-detail-action="add-document"]') && selectedId && canDecide()) {
                if (window.GBKycMvp) window.GBKycMvp.openAddDocument(selectedId);
            }
        });
        document.addEventListener('change', function (event) {
            var box = event.target.closest && event.target.closest('[data-kyc-check]');
            if (!box || !selectedId || !canDecide()) return;
            var caseRow = currentRow();
            if (!caseRow || M.isTerminal(caseRow)) return;
            setCheck(selectedId, box.getAttribute('data-kyc-check'), box.checked === true);
            syncGuide(caseRow);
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
        if (!button || !host || !window.GBEntityChat ||
            typeof window.GBEntityChat.attach !== 'function') return;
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

    window.GBKycReview = {
        render: render,
        history: history,
        recheckAccess: recheckAccess,
        select: select,
        checksFor: function (caseRow, showEvidence) {
            return M.checksFor(caseRow, showEvidence);
        },
        evidenceFor: function (caseRow) {
            return M.evidenceFor(caseRow, canViewEvidence());
        },
        isReady: isReady,
        setCheck: setCheck,
        canDecide: canDecide,
        canViewEvidence: canViewEvidence,
        groupCase: M.groupCase,
        statusKey: M.statusKey
    };
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', function () { bind(); bindChat(); });
    } else {
        bind();
        bindChat();
    }
})(window);
