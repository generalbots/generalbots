"use strict";
(function() {
    // #3758 — the New menu's placement/focus behaviour lives in
    // xrm-new-menu.js; this file only owns the shared modal helpers.
    function labelRecordForm(form) {
        function label(selector, key, fallback) {
            var element = form.querySelector(selector);
            if (!element) return;
            element.setAttribute('data-i18n', key);
            element.textContent = typeof window.gbT === 'function' ? window.gbT(key, fallback) : fallback;
        }
        var entity = form.dataset.entity;
        if (form.dataset.mode === 'edit') {
            var titles = {
                contact: 'Edit Contact', account: 'Edit Account',
                opportunity: 'Edit Opportunity', deal: 'Edit Deal', lead: 'Edit Lead'
            };
            label('[data-form-title]', 'xrm-edit-' + entity, titles[entity]);
            label('button[type="submit"]', 'action-save', 'Save');
        } else if (entity === 'opportunity') {
            // Opportunities and deals share a partial, but post to separate endpoints.
            label('[data-form-title]', 'xrm-new-opportunity', 'New Opportunity');
            label('button[type="submit"]', 'xrm-create-opportunity', 'Create Opportunity');
        }
    }
    window.openXrmModal = function() {
        var modal = document.getElementById('xrm-modal');
        var form = modal.querySelector('#xrm-record-form');
        if (form) labelRecordForm(form);
        modal.classList.add('open');
    };
    window.closeXrmModal = function() {
        document.getElementById('xrm-modal').classList.remove('open');
        var content = document.getElementById('xrm-modal-content');
        if (content) content.innerHTML = '';
        // A form partial still in flight must not reopen the dialog.
        if (typeof window.__xrmInvalidateForm === 'function') window.__xrmInvalidateForm();
        // #3758 — dismissing a New-record form returns focus to the trigger.
        var returnFocus = window.__xrmNewMenuReturnFocus;
        window.__xrmNewMenuReturnFocus = null;
        if (returnFocus && returnFocus.isConnected) returnFocus.focus();
    };
    // #4308 — record-form rejections stay inside the open form so the message
    // is visible (and announced) while the entered values remain intact.
    window.xrmFormError = function(form, text) {
        if (!form) return;
        var box = form.querySelector('[data-xrm-form-error]');
        if (!box) {
            if (!text) return;
            box = document.createElement('p');
            box.className = 'xrm-form-error';
            box.setAttribute('data-xrm-form-error', '');
            box.setAttribute('role', 'alert'); box.setAttribute('aria-live', 'assertive');
            box.setAttribute('aria-atomic', 'true');
            form.insertBefore(box, form.querySelector('.xrm-form-actions'));
        }
        box.textContent = text || '';
        box.hidden = !text;
    };

    function authHeaders(extra) {
        var headers = Object.assign({}, extra || {});
        var security = window.GBSecurity;
        return security && typeof security.buildAuthHeaders === 'function'
            ? security.buildAuthHeaders(headers) : headers;
    }
    window.authHeaders = authHeaders;

    function highlightXrmRow(row) {
        document.querySelectorAll('#contacts-table-body tr').forEach(function(tr) {
            tr.style.boxShadow = '';
            tr.style.background = '';
        });
        row.style.boxShadow = '0 0 0 2px var(--id-success) inset, 0 0 12px color-mix(in srgb, var(--id-success) 50%, transparent)';
        row.style.background = 'color-mix(in srgb, var(--id-success) 12%, transparent)';
        row.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }

    window.applyXrmPersonDeepLink = function(personId, appId) {
        if (!personId) return;
        var contactsTab = document.querySelector('.xrm-tab[data-view="contacts"]');
        if (contactsTab && !contactsTab.classList.contains('active')) contactsTab.click();
        var tableBody = document.getElementById('contacts-table-body');
        if (!tableBody) return;
        var attempts = 0;
        var poll = setInterval(function() {
            var row = tableBody.querySelector('tr[data-id="' + personId + '"]');
            if (row) {
                clearInterval(poll);
                highlightXrmRow(row);
                // #3219 — open the record drawer so its Related panel renders.
                if (typeof window.openXrmRecordDetail === 'function') {
                    window.openXrmRecordDetail('contact', personId);
                }
                if (appId && window.WindowManager && window.WindowManager.focusWindow) {
                    window.WindowManager.focusWindow(appId);
                }
                return;
            }
            attempts++;
            if (attempts === 1 && tableBody.rows.length === 0 && window.htmx) {
                window.htmx.trigger(tableBody, 'load');
            }
            if (attempts > 25) clearInterval(poll);
        }, 200);
    };

    // #3219 — a gb://deal|lead|account/<id> link opens the record drawer, the
    // same fragment the grid row opens, so the "Related" panel renders there.
    window.applyXrmRecordDeepLink = function(entity, id, appId) {
        if (!id) return;
        var views = { deal: 'deals', opportunity: 'deals', lead: 'deals', account: 'accounts' };
        var tab = document.querySelector('.xrm-tab[data-view="' + (views[entity] || 'deals') + '"]');
        if (tab && !tab.classList.contains('active')) tab.click();
        if (typeof window.openXrmRecordDetail === 'function') {
            window.openXrmRecordDetail(entity, id);
        }
        if (appId && window.WindowManager && window.WindowManager.focusWindow) {
            window.WindowManager.focusWindow(appId);
        }
    };

    function bootDeepLink() {
        var params = window.__gbAppParams__ || {};
        if (!params.person_id) {
            var query = null;
            try {
                query = new URLSearchParams(window.location.search);
                ['person_id', 'deal_id', 'lead_id', 'account_id'].forEach(function(key) {
                    if (!params[key] && query.get(key)) params[key] = query.get(key);
                });
                var recordId = query.get('record') || query.get('id');
                if (recordId && !params.account_id && !params.deal_id && !params.lead_id && !params.person_id) {
                    var kind = String(query.get('kind') || query.get('entity') || 'account').toLowerCase();
                    if (kind === 'deal' || kind === 'opportunity') params.deal_id = recordId;
                    else if (kind === 'lead') params.lead_id = recordId;
                    else if (kind === 'contact' || kind === 'person') params.person_id = recordId;
                    else params.account_id = recordId;
                }
            } catch (_) { /* no location.search in some shells */ }
        }
        if (params.person_id) window.applyXrmPersonDeepLink(params.person_id, 'xrm');
        if (params.deal_id) window.applyXrmRecordDeepLink('deal', params.deal_id, 'xrm');
        if (params.lead_id) window.applyXrmRecordDeepLink('lead', params.lead_id, 'xrm');
        if (params.account_id) window.applyXrmRecordDeepLink('account', params.account_id, 'xrm');
    }

    var booted = false;
    var bootTries = 0;
    function bootOnce() {
        if (booted) return;
        // xrm-records.js defines the record drawer and loads after this file.
        if (typeof window.openXrmRecordDetail !== 'function' && bootTries++ < 20) {
            setTimeout(bootOnce, 150);
            return;
        }
        booted = true;
        bootDeepLink();
    }
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', bootOnce);
    else bootOnce();
    document.addEventListener('gb:deep-link', function(e) {
        var params = e.detail && e.detail.params;
        if (!params) return;
        var appId = (e.detail && e.detail.appId) || 'xrm';
        if (params.person_id) window.applyXrmPersonDeepLink(params.person_id, appId);
        if (params.deal_id) window.applyXrmRecordDeepLink('deal', params.deal_id, appId);
        if (params.lead_id) window.applyXrmRecordDeepLink('lead', params.lead_id, appId);
        if (params.account_id) window.applyXrmRecordDeepLink('account', params.account_id, appId);
    });

    if (window.i18n && window.i18n.translatePage) window.i18n.translatePage();
})();
