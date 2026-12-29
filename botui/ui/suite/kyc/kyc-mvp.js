/* KYC MVP flows: create verification/profile, add document, flag, create
 * signature request and issue/verify/revoke certificates. Keeps modal syntax
 * and localized copy while kyc.js owns the shared list/state rendering. */
(function (window) {
    'use strict';

    function t(key, fallback, params) {
        var text = fallback;
        try { if (window.gbT) text = window.gbT(key, fallback, params) || fallback; }
        catch (error) { text = fallback; }
        return Object.keys(params || {}).reduce(function (out, name) {
            return out.split('{' + name + '}').join(String(params[name]));
        }, text);
    }

    function byId(id) { return window.document ? window.document.getElementById(id) : null; }

    function value(id) {
        var el = byId(id);
        return el ? String(el.value || '').trim() : '';
    }

    function feedback(message, type) {
        var kyc = window._kyc;
        if (kyc && typeof kyc.showFeedback === 'function') {
            kyc.showFeedback(message, type || 'success');
            return;
        }
        if (window.GBAppKit && typeof window.GBAppKit.showFeedback === 'function') {
            window.GBAppKit.showFeedback('kyc', message, type || 'success');
        }
    }

    function apiDetailed(url, options) {
        if (window._kyc && typeof window._kyc.apiDetailed === 'function') {
            return window._kyc.apiDetailed(url, options);
        }
        if (window.GBAppKit && typeof window.GBAppKit.apiCallDetailed === 'function') {
            return window.GBAppKit.apiCallDetailed('kyc', url, options);
        }
        return Promise.resolve({ ok: false, status: 0, data: null });
    }

    function postJson(url, body) {
        return apiDetailed(url, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(body || {})
        });
    }

    function formError(form, message) {
        var alert = form && form.querySelector('[data-kyc-form-error]');
        if (alert) alert.textContent = message;
        else if (message) feedback(message, 'error');
    }

    function writeFailed(form, result, fallback) {
        if (result.status === 403) {
            formError(form, t('error-permission-denied', "You don't have permission to perform this action."));
        } else if (result.status === 401) {
            formError(form, t('error-auth-session-expired', 'Your session has expired. Please log in again.'));
        } else {
            formError(form, fallback);
        }
    }

    function openModal(id) {
        if (window._kyc && typeof window._kyc.showModal === 'function') {
            window._kyc.showModal(id);
        } else if (window.GBAppKit) {
            window.GBAppKit.showModal(id, { className: 'visible' });
        }
        var modal = byId(id);
        formError(modal, '');
        var first = modal ? modal.querySelector('input:not([type="hidden"]), select, textarea, button') : null;
        if (first && typeof first.focus === 'function') first.focus();
    }

    function hideModal(id) {
        if (window._kyc && typeof window._kyc.hideModal === 'function') {
            window._kyc.hideModal(id);
        } else if (window.GBAppKit) {
            window.GBAppKit.hideModal(id, { className: 'visible' });
        }
    }

    function reload(kind) {
        var kyc = window._kyc;
        if (!kyc) return;
        if (kind === 'verifications' && typeof kyc.loadVerifications === 'function') kyc.loadVerifications();
        if (kind === 'signatures' && typeof kyc.loadSignatures === 'function') kyc.loadSignatures();
        if (kind === 'certificates' && typeof kyc.loadCertificates === 'function') kyc.loadCertificates();
    }

    function resetForm(id) {
        var form = byId(id);
        if (form && typeof form.reset === 'function') form.reset();
    }

    function handleCreateVerification(event) {
        event.preventDefault();
        var form = event.currentTarget;
        formError(form, '');
        var legalName = value('kyc-new-legal-name');
        var docType = value('kyc-new-doc-type');
        var docNumber = value('kyc-new-doc-number');
        if (!legalName) {
            formError(form, t('kyc-mvp-legal-name-required', 'Legal name is required.'));
            return;
        }
        if (docType && !docNumber) {
            formError(form, t('kyc-mvp-required-fields',
                'Legal name and document number are required when a document is attached.'));
            return;
        }
        var payload = {
            legal_name: legalName,
            tax_id: value('kyc-new-tax-id') || null,
            email: value('kyc-new-email') || null,
            workflow_name: value('kyc-new-workflow') || null
        };
        if (docType) {
            payload.document_type = docType;
            payload.document_number = docNumber;
            var expiry = value('kyc-new-doc-expiry');
            if (expiry) payload.document_expiry = expiry;
        }
        postJson('/api/kyc/verifications', payload).then(function (result) {
            if (!result.ok || !result.data) {
                writeFailed(form, result, t('kyc-mvp-create-failed', 'Could not create the verification request.'));
                return;
            }
            hideModal('new-verification-modal');
            resetForm('kyc-new-verification-form');
            feedback(t('kyc-mvp-created', 'Verification request created.'), 'success');
            reload('verifications');
        });
    }

    function openAddDocument(caseId) {
        var hidden = byId('kyc-add-doc-case');
        if (hidden) hidden.value = String(caseId || '');
        resetForm('kyc-add-document-form');
        var again = byId('kyc-add-doc-case');
        if (again) again.value = String(caseId || '');
        openModal('add-document-modal');
    }

    function handleAddDocument(event) {
        event.preventDefault();
        var form = event.currentTarget;
        formError(form, '');
        var caseId = value('kyc-add-doc-case');
        var number = value('kyc-add-doc-number');
        if (!caseId || !number) {
            formError(form, t('kyc-mvp-document-number-required', 'Document number is required.'));
            return;
        }
        var payload = {
            document_type: value('kyc-add-doc-type') || 'other',
            document_number: number,
            status: value('kyc-add-doc-status') || 'pending',
            image_url: value('kyc-add-doc-image') || null
        };
        var expiry = value('kyc-add-doc-expiry');
        if (expiry) payload.expiry_date = expiry;
        postJson('/api/kyc/verifications/' + encodeURIComponent(caseId) + '/documents', payload)
            .then(function (result) {
                if (!result.ok || !result.data) {
                    writeFailed(form, result, t('kyc-mvp-document-failed', 'Could not add the document.'));
                    return;
                }
                hideModal('add-document-modal');
                resetForm('kyc-add-document-form');
                feedback(t('kyc-mvp-document-added', 'Document added.'), 'success');
                reload('verifications');
            });
    }

    function promptText(message, submit) {
        if (window.GBModal && typeof window.GBModal.prompt === 'function') {
            window.GBModal.prompt(message, '', submit);
            return;
        }
        feedback(t('app-service-unavailable', 'Service unavailable'), 'error');
    }

    function confirmAction(message, onConfirm) {
        if (window.GBModal && typeof window.GBModal.confirm === 'function') {
            window.GBModal.confirm(message, onConfirm);
            return;
        }
        feedback(t('app-service-unavailable', 'Service unavailable'), 'error');
    }

    function flagCase(caseId) {
        if (!caseId) return;
        promptText(t('kyc-mvp-flag-prompt', 'Reason for flagging this case:'), function (reason) {
            var text = String(reason == null ? '' : reason).trim();
            if (!text) {
                feedback(t('kyc-mvp-flag-reason-required', 'A flag needs a reason.'), 'error');
                return;
            }
            postJson('/api/kyc/verifications/' + encodeURIComponent(caseId) + '/flag', { reason: text })
                .then(function (result) {
                    if (result.status === 403) return;
                    if (!result.ok || !result.data) {
                        feedback(t('kyc-mvp-flag-failed', 'Could not flag the case.'), 'error');
                    } else {
                        feedback(t('kyc-mvp-flagged', 'Case flagged for review.'), 'success');
                    }
                    reload('verifications');
                });
        });
    }

    function handleNewSignature(event) {
        event.preventDefault();
        var form = event.currentTarget;
        formError(form, '');
        var signer = value('kyc-sig-signer-name');
        if (!signer) {
            formError(form, t('kyc-mvp-signer-required', 'Signer name is required.'));
            return;
        }
        var payload = {
            document_type: value('kyc-sig-doc-type') || 'other',
            document_name: value('kyc-sig-doc-name') || null,
            signer_name: signer,
            signer_email: value('kyc-sig-signer-email') || null
        };
        postJson('/api/kyc/signatures', payload).then(function (result) {
            if (!result.ok || !result.data) {
                writeFailed(form, result, t('kyc-mvp-signature-create-failed', 'Could not create the signature request.'));
                return;
            }
            hideModal('new-signature-modal');
            resetForm('kyc-new-signature-form');
            feedback(t('kyc-mvp-signature-created', 'Signature request created.'), 'success');
            reload('signatures');
        });
    }

    function handleNewCertificate(event) {
        event.preventDefault();
        var form = event.currentTarget;
        formError(form, '');
        var subject = value('kyc-cert-subject');
        if (!subject) {
            formError(form, t('kyc-mvp-subject-required', 'Subject is required.'));
            return;
        }
        var payload = {
            subject: subject,
            issuer: value('kyc-cert-issuer') || null,
            validity_days: parseInt(value('kyc-cert-validity') || '365', 10)
        };
        postJson('/api/kyc/certificates', payload).then(function (result) {
            if (!result.ok || !result.data) {
                writeFailed(form, result, t('kyc-mvp-certificate-failed', 'Could not issue the certificate.'));
                return;
            }
            hideModal('new-certificate-modal');
            resetForm('kyc-new-certificate-form');
            feedback(t('kyc-mvp-certificate-issued', 'Certificate issued.'), 'success');
            reload('certificates');
        });
    }

    function verifyCertificate(id) {
        if (!id) return;
        postJson('/api/kyc/certificates/' + encodeURIComponent(id) + '/verify', {}).then(function (result) {
            if (result.status === 403) return;
            if (!result.ok || !result.data) {
                feedback(t('kyc-mvp-verify-failed', 'Could not verify the certificate.'), 'error');
                return;
            }
            if (result.data.valid) {
                feedback(t('kyc-mvp-verify-valid', 'Certificate is valid.'), 'success');
                return;
            }
            var reason = String(result.data.reason || 'invalid');
            var reasonLabel = t('kyc-mvp-reason-' + reason, reason);
            feedback(t('kyc-mvp-verify-invalid', 'Certificate is not valid: {reason}', { reason: reasonLabel }), 'error');
        });
    }

    function revokeCertificate(id) {
        if (!id) return;
        confirmAction(t('kyc-mvp-revoke-confirm',
            'Revoke this certificate? It can no longer be verified as valid.'), function () {
            postJson('/api/kyc/certificates/' + encodeURIComponent(id) + '/revoke', {}).then(function (result) {
                if (result.status === 403) return;
                if (!result.ok || !result.data) {
                    feedback(t('kyc-mvp-revoke-failed', 'Could not revoke the certificate.'), 'error');
                } else {
                    feedback(t('kyc-mvp-revoked', 'Certificate revoked.'), 'success');
                }
                reload('certificates');
            });
        });
    }

    function handleAction(action, id) {
        if (action === 'new-verification') { openModal('new-verification-modal'); return true; }
        if (action === 'new-signature') { openModal('new-signature-modal'); return true; }
        if (action === 'new-certificate') { openModal('new-certificate-modal'); return true; }
        if (action === 'verify-cert') { verifyCertificate(id); return true; }
        if (action === 'revoke-cert') { revokeCertificate(id); return true; }
        return false;
    }

    function bind() {
        var root = window.document;
        if (!root) return;
        [
            ['kyc-new-verification-form', handleCreateVerification],
            ['kyc-add-document-form', handleAddDocument],
            ['kyc-new-signature-form', handleNewSignature],
            ['kyc-new-certificate-form', handleNewCertificate]
        ].forEach(function (pair) {
            var form = byId(pair[0]);
            if (form && !form.__kycBound) {
                form.__kycBound = true;
                form.addEventListener('submit', pair[1]);
            }
        });
        if (!window.__kycMvpBound) {
            window.__kycMvpBound = true;
            root.addEventListener('keydown', function (event) {
                if (event.key === 'Escape') {
                    var open = root.querySelector('.kyc-modal-overlay.visible');
                    if (open) hideModal(open.id);
                    return;
                }
                var target = event.target;
                var tag = target && target.tagName ? target.tagName.toLowerCase() : '';
                if (tag === 'input' || tag === 'textarea' || tag === 'select' || event.ctrlKey || event.metaKey || event.altKey) return;
                if (root.querySelector('.kyc-modal-overlay.visible')) return;
                var key = String(event.key || '').toLowerCase();
                if (key === 'n') { event.preventDefault(); openModal('new-verification-modal'); }
                else if (key === 's') { event.preventDefault(); openModal('new-signature-modal'); }
                else if (key === 'c') { event.preventDefault(); openModal('new-certificate-modal'); }
            });
        }
    }

    if (window.document && window.document.readyState === 'loading') {
        window.document.addEventListener('DOMContentLoaded', bind);
    } else {
        bind();
    }

    window.GBKycMvp = {
        handleAction: handleAction,
        flagCase: flagCase,
        openAddDocument: openAddDocument,
        verifyCertificate: verifyCertificate,
        revokeCertificate: revokeCertificate
    };
})(window);
