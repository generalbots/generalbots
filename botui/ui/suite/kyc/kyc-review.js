/* #3531 — guided review queue, explicit checklist and restricted evidence. */
(function (window) {
    'use strict';
    var selectedId = null;
    var accessAllowed = null;
    var checked = {};

    var DECIDE_ROLES = ['admin', 'owner', 'superadmin', 'compliance', 'reviewer', 'kyc'];
    var VIEW_ROLES = DECIDE_ROLES.concat(['auditor']);
    var TERMINAL = ['approved', 'rejected', 'expired'];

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

    function allowed(roles) {
        var current = role();
        if (!current) return accessAllowed === true;
        return roles.indexOf(current) !== -1;
    }

    function canDecide() { return allowed(DECIDE_ROLES); }
    function canViewEvidence() { return allowed(VIEW_ROLES); }

    function isTerminal(caseRow) {
        return TERMINAL.indexOf(String(caseRow && caseRow.status)) !== -1;
    }

    function statusKey(status) {
        var value = String(status || '').toLowerCase();
        if (value === 'approved') return 'verified';
        if (value === 'rejected' || value === 'expired') return 'failed';
        return 'pending';
    }

    function ageBucket(value) {
        var date = new Date(value || 0);
        var hours = (Date.now() - date.getTime()) / 3600000;
        if (!Number.isFinite(hours) || hours < 24) return 'new';
        if (hours <= 72) return 'day';
        if (hours <= 168) return 'week';
        return 'old';
    }

    function ageKey(bucket) {
        return bucket === 'day' ? 'kyc-age-day' : bucket === 'week' ? 'kyc-age-week'
            : bucket === 'old' ? 'kyc-age-old' : 'kyc-age-new';
    }

    function groupLabel(status) {
        return t('kyc-group-' + statusKey(status), String(status || 'Pending'));
    }

    function reasonLabel(code) {
        return t('xrm-kyc-reason-' + String(code || '').replace(/_/g, '-'), String(code || ''));
    }

    function groupCase(row) {
        return statusKey(row && row.status) + ':' + ageBucket(row && row.created_at);
    }

    function stepState(caseRow) {
        var status = String(caseRow && caseRow.status || '').toLowerCase();
        if (status === 'approved') return 'verified';
        if (status === 'expired') return 'expired';
        if (status === 'rejected') return 'failed';
        return 'pending';
    }

    function stateLabel(state) {
        if (state === 'verified') return t('kyc-step-verified', 'Verified step');
        if (state === 'expired') return t('kyc-step-expired', 'Expired document');
        if (state === 'missing') return t('kyc-step-missing', 'Missing document');
        if (state === 'failed') return t('kyc-step-failed', 'Failed check');
        if (state === 'attention') return t('kyc-step-attention', 'Needs attention');
        return t('kyc-step-pending', 'Pending review');
    }

    function stateMark(state) {
        return state === 'verified' ? '✓'
            : state === 'pending' ? '·' : '!';
    }

    function identityCheck(caseRow) {
        var reasons = Array.isArray(caseRow.reasons) ? caseRow.reasons : [];
        var missing = reasons.indexOf('missing-legal-name') !== -1 ||
            reasons.indexOf('missing-tax-id') !== -1;
        return {
            key: 'identity',
            label: t('kyc-check-identity', 'Identity profile'),
            hint: missing
                ? t('kyc-check-identity-hint',
                    'Confirm the legal name and tax id match the evidence.')
                : t('kyc-check-identity-ok', 'The profile carries a legal name and tax id.'),
            state: missing ? 'attention' : 'verified',
            required: true
        };
    }

    function documentChecks(caseRow, showEvidence) {
        var docs = (Array.isArray(caseRow.documents) ? caseRow.documents : [])
            .filter(function (name) { return String(name || '').trim() !== ''; });
        if (!docs.length) {
            return [{
                key: 'documents',
                label: t('kyc-check-documents', 'Document evidence'),
                hint: t('kyc-check-documents-missing',
                    'No identity document is on file. Request one before approving.'),
                state: 'missing',
                required: true
            }];
        }
        return docs.map(function (name, index) {
            return {
                key: 'document-' + (index + 1),
                label: showEvidence
                    ? String(name)
                    : t('kyc-evidence-item', 'Evidence item {index}', { index: index + 1 }),
                hint: showEvidence
                    ? t('kyc-check-documents-hint',
                        'Confirm every document belongs to this customer and is still valid.')
                    : t('kyc-check-document-restricted',
                        'Evidence is restricted for your role; confirm the checklist item without opening it.'),
                state: stepState(caseRow),
                required: true
            };
        });
    }

    function riskChecks(caseRow) {
        var reasons = Array.isArray(caseRow.reasons) ? caseRow.reasons : [];
        if (!reasons.length) {
            return [{
                key: 'risk',
                label: t('kyc-check-risk', 'Risk signals'),
                hint: t('kyc-check-risk-none', 'No risk signals were raised.'),
                state: 'verified',
                required: true
            }];
        }
        return reasons.map(function (code, index) {
            return {
                key: 'risk-' + (index + 1),
                label: reasonLabel(code),
                hint: t('kyc-check-risk-hint',
                    'Review each risk signal and decide whether it is acceptable.'),
                state: 'attention',
                required: true
            };
        });
    }

    function decisionCheck(caseRow) {
        var terminal = isTerminal(caseRow);
        return {
            key: 'decision',
            label: t('kyc-check-decision', 'Decision readiness'),
            hint: terminal
                ? t('kyc-check-decision-done', 'This case is already closed.')
                : t('kyc-check-decision-hint',
                    'Approve only when the evidence supports the identity; reject with a reason.'),
            state: terminal ? 'verified' : 'pending',
            required: true
        };
    }

    function checksFor(caseRow, showEvidence) {
        if (!caseRow) return [];
        return [identityCheck(caseRow)]
            .concat(documentChecks(caseRow, showEvidence === true))
            .concat(riskChecks(caseRow))
            .concat([decisionCheck(caseRow)]);
    }

    function setCheck(caseId, key, value) {
        if (!caseId || !key) return;
        var id = String(caseId);
        checked[id] = checked[id] || {};
        if (value) checked[id][key] = true;
        else delete checked[id][key];
    }

    function isReady(caseRow) {
        if (!caseRow) return false;
        if (isTerminal(caseRow)) return true;
        var items = checksFor(caseRow, canViewEvidence());
        var map = checked[String(caseRow.id)] || {};
        return items.length > 0 && items.every(function (item) {
            return map[item.key] === true;
        });
    }

    function evidenceFor(caseRow) {
        var docs = (Array.isArray(caseRow && caseRow.documents) ? caseRow.documents : [])
            .filter(function (name) { return String(name || '').trim() !== ''; });
        var visible = canViewEvidence();
        return {
            allowed: visible,
            count: docs.length,
            items: visible ? docs.map(function (name, index) {
                return {
                    reference: 'restricted://kyc/case/' + String(caseRow.id || '') + '/' + (index + 1),
                    name: String(name)
                };
            }) : []
        };
    }

    function renderEvidence(caseRow) {
        var evidence = evidenceFor(caseRow);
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
                return '<li class="kyc-evidence-item"><span class="kyc-evidence-reference">' +
                    esc(item.reference) + '</span><span>' + esc(item.name) + '</span></li>';
            }).join('') + '</ul>'
            : '<p class="kyc-review-evidence-note">' +
                esc(t('xrm-kyc-no-documents', 'No identity document on file')) + '</p>';
        return '<section class="kyc-review-evidence" data-kyc-evidence="available">' +
            title + list + '<p class="kyc-review-evidence-note">' +
            esc(t('kyc-no-evidence',
                'Document evidence is handled in the separate documents view.')) +
            '</p></section>';
    }

    function renderChecklist(caseRow) {
        var items = checksFor(caseRow, canViewEvidence());
        var terminal = isTerminal(caseRow);
        var interactive = !terminal && canDecide();
        var map = checked[String(caseRow.id)] || {};
        return items.map(function (item) {
            var toggle = interactive
                ? '<input type="checkbox" class="kyc-checklist-check" data-kyc-check="' +
                    esc(item.key) + '"' + (map[item.key] ? ' checked' : '') +
                    ' aria-label="' + esc(item.label) + '">'
                : '';
            return '<li class="kyc-checklist-step" data-step-state="' + esc(item.state) +
                '" data-check-key="' + esc(item.key) + '">' +
                '<label class="kyc-checklist-label">' + toggle +
                '<span class="kyc-checklist-mark" aria-hidden="true">' + stateMark(item.state) + '</span>' +
                '<span class="kyc-checklist-copy"><span class="kyc-checklist-text">' +
                esc(item.label) + '</span><span class="kyc-checklist-hint">' +
                esc(item.hint) + '</span></span>' +
                '<span class="kyc-checklist-state">' + esc(stateLabel(item.state)) +
                '</span></label></li>';
        }).join('');
    }

    function progressText(caseRow) {
        var items = checksFor(caseRow, canViewEvidence());
        var map = checked[String(caseRow.id)] || {};
        var done = items.filter(function (item) { return map[item.key] === true; }).length;
        return t('kyc-review-progress', '{done} of {total} checks confirmed',
            { done: done, total: items.length });
    }

    function formatDate(value) {
        if (!value) return '—';
        var date = new Date(value);
        if (isNaN(date.getTime())) return String(value);
        try { return date.toLocaleString(); }
        catch (error) { return date.toISOString().slice(0, 16).replace('T', ' '); }
    }

    function riskSummary(caseRow) {
        if (caseRow.risk_score == null && !caseRow.risk_level) return '';
        var level = String(caseRow.risk_level || '').toLowerCase();
        return t('xrm-kyc-risk-score', 'Risk score') + ': ' +
            (caseRow.risk_score == null ? '—' : String(caseRow.risk_score)) + ' · ' +
            t('xrm-kyc-risk-' + level, caseRow.risk_level || '');
    }

    function renderDetail(caseRow) {
        var host = document.getElementById('kyc-review-detail');
        if (!host) return;
        if (!caseRow) {
            host.hidden = true;
            host.innerHTML = '';
            return;
        }
        host.hidden = false;
        var terminal = isTerminal(caseRow);
        var ready = isReady(caseRow);
        var actions = '';
        if (!terminal) {
            if (canDecide()) {
                actions = '<div class="kyc-review-actions">' +
                    '<button type="button" class="kyc-btn kyc-btn-success" data-kyc-detail-action="approve"' +
                    (ready ? '' : ' disabled') + '>' +
                    esc(t('xrm-kyc-approve', 'Approve')) + '</button>' +
                    '<button type="button" class="kyc-btn kyc-btn-danger" data-kyc-detail-action="reject">' +
                    esc(t('xrm-kyc-reject', 'Reject')) + '</button></div>' +
                    (ready ? '' : '<p class="kyc-review-required" data-kyc-required-note role="status">' +
                        esc(t('kyc-checklist-required',
                            'Confirm every required check before deciding.')) + '</p>');
            } else {
                actions = '<p class="kyc-review-readonly" role="note">' +
                    esc(t('kyc-checklist-readonly',
                        'Your role can view the checklist but cannot record a decision.')) + '</p>';
            }
        }
        var terminalLabel = t('kyc-review-time', 'Review recorded') + ': ' +
            formatDate(caseRow.decided_at || caseRow.completed_at);
        host.innerHTML = '<header class="kyc-review-head"><h2>' +
            esc(caseRow.kind || t('xrm-kyc-heading', 'Identity check')) +
            '</h2><button type="button" class="kyc-btn" data-kyc-detail-close>' +
            esc(t('action-close', 'Close')) + '</button></header>' +
            '<p class="kyc-review-meta"><span class="kyc-badge ' + statusKey(caseRow.status) + '">' +
            esc(groupLabel(caseRow.status)) + '</span> · ' + esc(formatDate(caseRow.created_at)) +
            '</p>' + (riskSummary(caseRow)
                ? '<p class="kyc-review-meta">' + esc(riskSummary(caseRow)) + '</p>' : '') +
            '<h3>' + esc(t('kyc-review-guide', 'Guided review')) + '</h3>' +
            '<p class="kyc-review-guide-hint">' +
            esc(t('kyc-review-guide-hint',
                'Confirm every required check before recording a decision.')) + '</p>' +
            (canDecide() && !terminal
                ? '<p class="kyc-review-progress" data-kyc-progress role="status" aria-live="polite">' +
                    esc(progressText(caseRow)) + '</p>' : '') +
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
            var list = Array.isArray(data) ? data : [];
            host.innerHTML = list.length ? list.map(function (entry) {
                return '<div class="kyc-history-row"><span>' + esc(formatDate(entry.decided_at)) +
                    '</span><span>' + esc(entry.actor_name || entry.actor || '—') + '</span><span>' +
                    esc((entry.from_status || '') + ' → ' + (entry.to_status || '')) +
                    (entry.reason ? ' · ' + esc(entry.reason) : '') + '</span></div>';
            }).join('') : '<p>' + esc(t('kyc-decisions-empty',
                'No decisions recorded for this case.')) + '</p>';
        } catch (error) {
            host.innerHTML = '<p>' + esc(t('kyc-decisions-empty',
                'No decisions recorded for this case.')) + '</p>';
        }
    }

    function render(verifications) {
        var grid = document.getElementById('verifications-grid');
        if (!grid) return;
        var rows = Array.isArray(verifications) ? verifications : [];
        if (!rows.length) {
            grid.innerHTML = '<div class="kyc-empty"><h3>' +
                esc(t('xrm-kyc-no-verifications', 'No Verifications')) + '</h3><p>' +
                esc(t('xrm-kyc-no-pending', 'No pending verifications at this time')) +
                '</p></div>';
            renderDetail(null);
            return;
        }
        var groups = {};
        rows.forEach(function (row) {
            var key = groupCase(row);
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
                    return '<article class="kyc-card kyc-review-card' + (active ? ' is-selected' : '') +
                        '" data-kyc-select="' + esc(row.id) + '" tabindex="0" role="button">' +
                        '<div class="kyc-card-header"><span class="kyc-card-title">' +
                        esc(row.kind || t('xrm-kyc-heading', 'Identity check')) +
                        '</span><span class="kyc-badge ' + statusKey(row.status) + '">' +
                        esc(groupLabel(row.status)) + '</span></div>' +
                        '<p class="kyc-review-why">' +
                        esc(t('hr-review-why', 'Why this record awaits review')) + ': ' +
                        esc(row.reasons && row.reasons.length
                            ? row.reasons.map(reasonLabel).join(', ')
                            : t('kyc-step-pending', 'Pending review')) +
                        '</p><p class="kyc-review-meta">' + esc(formatDate(row.created_at)) +
                        '</p></article>';
                }).join('') + '</section>';
        }).join('');
        var current = rows.filter(function (row) {
            return String(row.id) === String(selectedId);
        })[0] || null;
        if (!current) selectedId = null;
        renderDetail(current);
    }

    function currentRow() {
        var rows = window._kyc && typeof window._kyc.getVerifications === 'function'
            ? window._kyc.getVerifications() : [];
        return rows.filter(function (row) {
            return String(row.id) === String(selectedId);
        })[0] || null;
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
                window.__GB_SESSION__ = Object.assign({}, window.__GB_SESSION__ || {},
                    { role: authRole });
            }
            accessAllowed = !!(data && (authRole || data.is_authenticated === true ||
                data.status === 'authenticated')) || canDecide();
        } catch (error) {
            accessAllowed = false;
        }
        if (!canViewEvidence() && clearWhenDenied) {
            selectedId = null;
            checked = {};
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

    function history(id) {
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
            if (event.target.closest('[data-kyc-detail-action="reject"]') && selectedId && canDecide()) {
                if (window._kyc) window._kyc.rejectUser(selectedId);
            }
        });
        document.addEventListener('change', function (event) {
            var box = event.target.closest && event.target.closest('[data-kyc-check]');
            if (!box || !selectedId || !canDecide()) return;
            var caseRow = currentRow();
            if (!caseRow || isTerminal(caseRow)) return;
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
        checksFor: checksFor,
        evidenceFor: evidenceFor,
        isReady: isReady,
        setCheck: setCheck,
        canDecide: canDecide,
        canViewEvidence: canViewEvidence,
        groupCase: groupCase,
        statusKey: statusKey
    };
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', function () { bind(); bindChat(); });
    } else {
        bind();
        bindChat();
    }
})(window);
