/* #1441 — CRM app shell: tab routing, modal and the deep-link consumer.
   The pipeline kanban lives in crm-pipeline.js, record CRUD in
   crm-records.js, bulk/CSV in crm-bulk.js, stage administration in
   crm-stages.js. */
"use strict";
(function() {
    // Tabs — each view is a fragment container loaded by its own module.
    document.querySelectorAll('.crm-tab').forEach(function(tab) {
        tab.addEventListener('click', function() {
            document.querySelectorAll('.crm-tab').forEach(function(t) { t.classList.remove('active'); });
            document.querySelectorAll('.crm-view').forEach(function(v) { v.classList.remove('active'); });
            this.classList.add('active');
            var view = this.dataset.view;
            var panel = document.getElementById('crm-' + view + '-view');
            if (panel) panel.classList.add('active');
            // #2356: load/refresh grid data when switching views so HTMX-rendered
            // rows reflect current records (opportunities/deals/contacts/accounts).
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

    // #1441 B — the New button opens a menu instead of hardcoding the lead
    // form; the menu entries are handled in crm-records.js.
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

    // Modal helpers (shared with the partials' inline close buttons).
    window.openCrmModal = function() {
        document.getElementById('crm-modal').classList.add('open');
    };
    window.closeCrmModal = function() {
        document.getElementById('crm-modal').classList.remove('open');
        var content = document.getElementById('crm-modal-content');
        if (content) content.innerHTML = '';
    };

    // Kept local: reads only the legacy `gb-access-token` key (no runtime
    // token fallback); migrating would change precedence. See gb-shared.js.
    function authHeaders(extra) {
        // The shell keeps the live token in memory and may clear the storage
        // copy after boot, so fall back to the shared accessor.
        var token = localStorage.getItem('gb-access-token')
            || (typeof window.getGBAccessToken === 'function' ? window.getGBAccessToken() : '')
            || '';
        var headers = token ? { 'Authorization': 'Bearer ' + token } : {};
        return Object.assign(headers, extra || {});
    }
    window.authHeaders = authHeaders;

    // ── #1437 deep-link consumer ─────────────────────────────────────────────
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

    // #1437 — three entry points: the shell's boot params, the shell's
    // retarget event, and a plain `?person_id=` on the app route (bookmark,
    // SSO redirect or a direct /crm link, where the shell never injected
    // __gbAppParams__).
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
