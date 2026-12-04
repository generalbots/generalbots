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

    var bootPerson = (window.__gbAppParams__ || {}).person_id;
    if (!bootPerson) {
        try {
            bootPerson = new URLSearchParams(window.location.search).get('person_id');
        } catch (_) { bootPerson = null; }
    }
    if (bootPerson) window.applyCrmPersonDeepLink(bootPerson, 'crm');
    document.addEventListener('gb:deep-link', function(e) {
        var params = e.detail && e.detail.params;
        if (params && params.person_id) {
            window.applyCrmPersonDeepLink(params.person_id, (e.detail && e.detail.appId) || 'crm');
        }
    });

    if (window.i18n && window.i18n.translatePage) window.i18n.translatePage();
})();
