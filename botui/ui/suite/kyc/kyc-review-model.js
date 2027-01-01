/* #3531 — pure model behind the guided KYC review checklist and evidence. */
(function (window) {
    'use strict';
    var TERMINAL = ['approved', 'rejected', 'expired'];

    function t(key, fallback, params) {
        var text = fallback;
        try { if (window.gbT) text = window.gbT(key, fallback, params) || fallback; }
        catch (error) { text = fallback; }
        return Object.keys(params || {}).reduce(function (out, name) {
            return out.split('{' + name + '}').join(String(params[name]));
        }, text);
    }

    function isTerminal(caseRow) {
        return TERMINAL.indexOf(String(caseRow && caseRow.status || '').toLowerCase()) !== -1;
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
        var key = String(code || '').replace(/_/g, '-');
        if (key === 'documents-pending-verification') key = 'pending-documents';
        if (key === 'case-under-review') key = 'under-review';
        var labels = {
            'missing-legal-name': 'Legal name missing',
            'missing-tax-id': 'Tax id missing',
            'no-documents': 'No identity document on file',
            'pending-documents': 'Documents awaiting verification',
            'under-review': 'Case is under review',
            'previous-rejection': 'A previous case was rejected',
            'stored-risk-score': 'Stored assessment raised the score'
        };
        if (!Object.prototype.hasOwnProperty.call(labels, key)) return t('xrm-kyc-reason-unknown', 'Risk signal');
        return t('xrm-kyc-reason-' + key, labels[key]);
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
        return state === 'verified' ? '✓' : state === 'pending' ? '·' : '!';
    }

    function identityCheck(caseRow) {
        var reasons = Array.isArray(caseRow.reasons) ? caseRow.reasons : [];
        var missing = reasons.indexOf('missing-legal-name') !== -1 ||
            reasons.indexOf('missing_legal_name') !== -1 ||
            reasons.indexOf('missing-tax-id') !== -1 ||
            reasons.indexOf('missing_tax_id') !== -1;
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

    function documentList(caseRow) {
        var detail = Array.isArray(caseRow && caseRow.documents_detail)
            ? caseRow.documents_detail : [];
        if (detail.length) {
            return detail.filter(function (doc) { return doc && String(doc.document_number || '').trim() !== ''; })
                .map(function (doc) {
                    var status = String(doc.status || '').toLowerCase();
                    var state = status === 'verified' || status === 'valid' ? 'verified'
                        : status === 'expired' ? 'expired'
                        : status === 'missing' ? 'missing'
                        : status === 'rejected' || status === 'failed' ? 'failed' : 'pending';
                    return {
                        label: String(doc.document_number),
                        hintType: String(doc.document_type || 'other'),
                        state: state,
                        expiry: doc.expiry_date || null,
                        raw: doc
                    };
                });
        }
        return (Array.isArray(caseRow && caseRow.documents) ? caseRow.documents : [])
            .filter(function (name) { return String(name || '').trim() !== ''; })
            .map(function (name) {
                return { label: String(name), hintType: '', state: stepState(caseRow), raw: null };
            });
    }

    function documentChecks(caseRow, showEvidence) {
        var docs = documentList(caseRow);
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
        return docs.map(function (doc, index) {
            var label = showEvidence ? doc.label : t('kyc-evidence-item', 'Evidence item {index}', { index: index + 1 });
            if (showEvidence && doc.hintType) label += ' · ' + doc.hintType;
            return {
                key: 'document-' + (index + 1),
                label: label,
                hint: showEvidence
                    ? t('kyc-check-documents-hint',
                        'Confirm every document belongs to this customer and is still valid.')
                    : t('kyc-check-document-restricted',
                        'Evidence is restricted for your role; confirm the checklist item without opening it.'),
                state: doc.state,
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

    function canApproveChecklist(items, checked) {
        if (!Array.isArray(items) || items.length === 0) return false;
        var confirmations = checked || {};
        return items.every(function (item) {
            return item && item.state !== 'missing' && confirmations[item.key] === true;
        });
    }

    function livenessCheck(caseRow) {
        var status = String(caseRow && caseRow.status || '').toLowerCase();
        if (status === 'liveness_required') {
            return {
                key: 'liveness',
                label: t('kyc-check-liveness', 'Liveness challenge'),
                hint: t('kyc-check-liveness-hint',
                    'The applicant must complete the liveness challenge before approval.'),
                state: 'attention',
                required: true
            };
        }
        if (status === 'approved') {
            return {
                key: 'liveness',
                label: t('kyc-check-liveness', 'Liveness challenge'),
                hint: t('kyc-check-liveness-done',
                    'Liveness was accepted for this case or was not required.'),
                state: 'verified',
                required: true
            };
        }
        return null;
    }

    function checksFor(caseRow, showEvidence) {
        if (!caseRow) return [];
        var items = [identityCheck(caseRow)]
            .concat(documentChecks(caseRow, showEvidence === true))
            .concat(riskChecks(caseRow));
        var liveness = livenessCheck(caseRow);
        if (liveness) items.push(liveness);
        items.push(decisionCheck(caseRow));
        return items;
    }

    function evidenceFor(caseRow, visible) {
        var docs = documentList(caseRow);
        return {
            allowed: visible === true,
            count: docs.length,
            items: visible === true ? docs.map(function (doc, index) {
                return {
                    reference: 'restricted://kyc/case/' + String(caseRow.id || '') + '/' + (index + 1),
                    name: doc.label,
                    state: doc.state,
                    expiry: doc.expiry,
                    image: doc.raw && doc.raw.image_url ? String(doc.raw.image_url) : null
                };
            }) : []
        };
    }

    function flagSummary(caseRow) {
        if (!caseRow || !caseRow.flagged) return '';
        return t('kyc-mvp-flag-reason', 'Flag reason') + ': ' +
            String(caseRow.flag_reason || t('kyc-mvp-flagged-badge', 'Flagged'));
    }

    function riskSummary(caseRow) {
        if (caseRow.risk_score == null && !caseRow.risk_level) return '';
        var level = String(caseRow.risk_level || '').toLowerCase();
        var levelLabel = level ? t('xrm-kyc-risk-' + level, caseRow.risk_level) : '';
        return t('xrm-kyc-risk-score', 'Risk score') + ': ' +
            (caseRow.risk_score == null ? '—' : String(caseRow.risk_score)) +
            (levelLabel ? ' · ' + levelLabel : '');
    }

    window.GBKycReviewModel = {
        isTerminal: isTerminal,
        statusKey: statusKey,
        ageBucket: ageBucket,
        ageKey: ageKey,
        groupLabel: groupLabel,
        reasonLabel: reasonLabel,
        groupCase: groupCase,
        stepState: stepState,
        stateLabel: stateLabel,
        stateMark: stateMark,
        checksFor: checksFor,
        canApproveChecklist: canApproveChecklist,
        evidenceFor: evidenceFor,
        riskSummary: riskSummary,
        flagSummary: flagSummary
    };
})(window);
