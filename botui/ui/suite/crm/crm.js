"use strict";
(function() {
    document.querySelectorAll('.crm-tab').forEach(function(tab) {
        tab.addEventListener('click', function() {
            document.querySelectorAll('.crm-tab').forEach(function(t) { t.classList.remove('active'); });
            document.querySelectorAll('.crm-view').forEach(function(v) { v.classList.remove('active'); });
            this.classList.add('active');
            var view = this.dataset.view;
            var panel = document.getElementById('crm-' + view + '-view');
            if (panel) panel.classList.add('active');
            if (typeof window.reloadCrmGrid === 'function' && ['deals', 'opportunities', 'contacts', 'accounts'].indexOf(view) !== -1) {
                window.reloadCrmGrid(view);
            } else if (window.htmx) {
                var bodyId = ({
                    opportunities: 'opportunities-table-body',
                    deals: 'deals-table-body',
                    contacts: 'contacts-table-body',
                    accounts: 'accounts-table-body',
                    campaigns: 'crmCampaignsList',
                    quotes: 'crmQuotesList'
                })[view];
                if (bodyId) {
                    var target = document.getElementById(bodyId);
                    if (target) htmx.trigger(target, 'load');
                }
            }
        });
    });

    var newBtn = document.getElementById('crm-new-btn');
    var newDropdown = document.getElementById('crm-new-dropdown');
    if (newBtn && newDropdown) {
        newBtn.addEventListener('click', function(ev) {
            ev.stopPropagation();
            newDropdown.hidden = !newDropdown.hidden;
            newBtn.setAttribute('aria-expanded', String(!newDropdown.hidden));
        });
        document.addEventListener('click', function(ev) {
            if (!newDropdown.contains(ev.target) && ev.target !== newBtn) {
                newDropdown.hidden = true;
                newBtn.setAttribute('aria-expanded', 'false');
            }
        });
    }

    window.openCrmModal = function() {
        document.getElementById('crm-modal').classList.add('open');
    };
    window.closeCrmModal = function() {
        document.getElementById('crm-modal').classList.remove('open');
        var content = document.getElementById('crm-modal-content');
        if (content) content.innerHTML = '';
    };

    function authHeaders(extra) {
        var token = localStorage.getItem('gb-access-token')
            || (typeof window.getGBAccessToken === 'function' ? window.getGBAccessToken() : '')
            || '';
        var headers = token ? { 'Authorization': 'Bearer ' + token } : {};
        return Object.assign(headers, extra || {});
    }
    window.authHeaders = authHeaders;

    function highlightCrmRow(row) {
        document.querySelectorAll('#contacts-table-body tr').forEach(function(tr) {
            tr.style.boxShadow = '';
            tr.style.background = '';
        });
        row.style.boxShadow = '0 0 0 2px var(--id-success) inset, 0 0 12px color-mix(in srgb, var(--id-success) 50%, transparent)';
        row.style.background = 'color-mix(in srgb, var(--id-success) 12%, transparent)';
        row.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }

    window.applyCrmPersonDeepLink = function(personId, appId) {
        if (!personId) return;
        var contactsTab = document.querySelector('.crm-tab[data-view="contacts"]');
        if (contactsTab && !contactsTab.classList.contains('active')) contactsTab.click();
        var tableBody = document.getElementById('contacts-table-body');
        if (!tableBody) return;
        var attempts = 0;
        var poll = setInterval(function() {
            var row = tableBody.querySelector('tr[data-id="' + personId + '"]');
            if (row) {
                clearInterval(poll);
                highlightCrmRow(row);
                // #3219 — open the record drawer so its Related panel renders.
                if (typeof window.openCrmRecordDetail === 'function') {
                    window.openCrmRecordDetail('contact', personId);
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
    window.applyCrmRecordDeepLink = function(entity, id, appId) {
        if (!id) return;
        var views = { deal: 'deals', opportunity: 'deals', lead: 'deals', account: 'accounts' };
        var tab = document.querySelector('.crm-tab[data-view="' + (views[entity] || 'deals') + '"]');
        if (tab && !tab.classList.contains('active')) tab.click();
        if (typeof window.openCrmRecordDetail === 'function') {
            window.openCrmRecordDetail(entity, id);
        }
        if (appId && window.WindowManager && window.WindowManager.focusWindow) {
            window.WindowManager.focusWindow(appId);
        }
    };

    function bootDeepLink() {
        var params = window.__gbAppParams__ || {};
        if (!params.person_id) {
            try {
                var query = new URLSearchParams(window.location.search);
                ['person_id', 'deal_id', 'lead_id', 'account_id'].forEach(function(key) {
                    if (!params[key] && query.get(key)) params[key] = query.get(key);
                });
            } catch (_) { /* no location.search in some shells */ }
        }
        if (params.person_id) window.applyCrmPersonDeepLink(params.person_id, 'crm');
        if (params.deal_id) window.applyCrmRecordDeepLink('deal', params.deal_id, 'crm');
        if (params.lead_id) window.applyCrmRecordDeepLink('lead', params.lead_id, 'crm');
        if (params.account_id) window.applyCrmRecordDeepLink('account', params.account_id, 'crm');
    }

    var booted = false;
    var bootTries = 0;
    function bootOnce() {
        if (booted) return;
        // crm-records.js defines the record drawer and loads after this file.
        if (typeof window.openCrmRecordDetail !== 'function' && bootTries++ < 20) {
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
        var appId = (e.detail && e.detail.appId) || 'crm';
        if (params.person_id) window.applyCrmPersonDeepLink(params.person_id, appId);
        if (params.deal_id) window.applyCrmRecordDeepLink('deal', params.deal_id, appId);
        if (params.lead_id) window.applyCrmRecordDeepLink('lead', params.lead_id, appId);
        if (params.account_id) window.applyCrmRecordDeepLink('account', params.account_id, appId);
    });

    if (window.i18n && window.i18n.translatePage) window.i18n.translatePage();
})();
