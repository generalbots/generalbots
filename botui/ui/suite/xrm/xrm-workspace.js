/* Shared navigation for suite deep links, the desktop rail and compact selector. */
(() => {
    "use strict";
    const root = document.querySelector('.xrm-container');
    if (!root) return;
    const tabs = [...root.querySelectorAll('.xrm-tab')];
    const mobile = root.querySelector('.xrm-mobile-nav');
    const paths = {
        relationships: 'M3 21v-2a6 6 0 0 1 12 0v2M9 11a4 4 0 1 0 0-8 4 4 0 1 0 0 8M16 4a4 4 0 0 1 0 7m1 3q5 1 4 7',
        automation: 'M14 2 4 14h7l-1 8 10-12h-7z',
        campaigns: 'M3 10v5h5l12 5V4L8 10H3m5 0v5m-3 0 2 6h3l-2-6',
        tasks: 'M4 4h16v16H4zM8 12l3 3 5-6',
        pipeline: 'M3 4h4v16H3zM10 4h4v11h-4zM17 4h4v7h-4z',
        opportunities: 'M3 18l7-7 4 4 7-10m-7 0h7v7',
        deals: 'M3 3h9l10 10-9 9L3 12zM8 8h.1',
        contacts: 'M4 3h16v18H4zM2 8h4m-4 8h4m3 0q3-6 7 0M12.5 11a2 2 0 1 0 0-4 2 2 0 1 0 0 4',
        accounts: 'M4 21V3h11v18m0-12h5v12M2 21h20M8 7h3m-3 5h3m-3 5h3',
        quotes: 'M5 3h10l4 4v14H5zM9 11h6m-6 5h6',
        ideas: 'M9 17q0-2-2-4a7 7 0 1 1 10 0q-2 2-2 4zm1 4h4',
        programs: 'M3 6h18v15H3zM7 3v6m10-6v6M3 12h18',
        intel: 'M2 12q10-16 20 0-10 16-20 0M12 15a3 3 0 1 0 0-6 3 3 0 1 0 0 6'
    };
    tabs.forEach(tab => {
        const view = tab.dataset.view;
        tab.dataset.gbIcon = 'mask';
        tab.style.setProperty('--xrm-icon', 'url("data:image/svg+xml,' + encodeURIComponent(
            '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="' + paths[view] + '"/></svg>'
        ) + '")');
        const option = new Option(tab.textContent, view);
        option.dataset.i18n = tab.dataset.i18n;
        mobile.add(option);
        tab.addEventListener('click', () => activate(view));
    });
    function activate(view, category) {
        const selected = tabs.find(tab => tab.dataset.view === view);
        const panel = selected && root.querySelector('#xrm-' + view + '-view');
        if (!panel) return;
        tabs.forEach(tab => {
            tab.classList.toggle('active', tab === selected);
            if (tab === selected) tab.setAttribute('aria-current', 'page');
            else tab.removeAttribute('aria-current');
        });
        root.querySelectorAll('.xrm-view').forEach(el => el.classList.toggle('active', panel === el));
        mobile.value = view;
        if (view === 'relationships' && (category || !panel.firstElementChild)) window.loadXrmRelationships?.(category);
        if (view === 'automation') window.loadXrmAutomation?.();
        if (view === 'campaigns' && category) window.openXrmCampaign?.(category);
        if (view === 'ideas') window.loadXrmIdeas?.();
        if (view === 'programs') window.loadXrmProgrammes?.();
        if (view === 'tasks') window.loadXrmTasks?.();
        if (view === 'intel') window.loadXrmIntel?.();
        if (['deals','opportunities','contacts','accounts'].includes(view)) window.reloadXrmGrid?.(view);
    }
    window.openXrmView = (view, category) => {
        if (category) activate(view, category);
        else tabs.find(tab => tab.dataset.view === view)?.click();
    };
    mobile.onchange = () => window.openXrmView(mobile.value);
    // #3658 — the frame labels the rail after this module has set the mask
    // icons, so a collapsed rail keeps the destination glyphs.
    if (window.GBFrame && typeof window.GBFrame.autoInit === "function") window.GBFrame.autoInit();

    const search = root.querySelector('.xrm-search');
    const input = search.querySelector('input');
    const results = search.querySelector('#xrm-search-results');
    let pending, timer;
    function dismiss() {
        clearTimeout(timer);
        pending?.abort();
        results.replaceChildren();
    }
    function lookup() {
        dismiss();
        const q = input.value.trim();
        if (!q) return;
        timer = setTimeout(async () => {
            pending = new AbortController();
            const { signal } = pending;
            try {
                const url = '/api/xrm/search?' + new URLSearchParams({ q });
                const response = await (window.GBSession?.fetch ? window.GBSession.fetch(url, { signal }) : fetch(url, { signal }));
                if (!response.ok || response.redirected) throw new Error();
                const html = await response.text();
                if (!signal.aborted) results.innerHTML = html;
            } catch {
                if (!signal.aborted) results.textContent = window.gbT?.('xrm-search-error', 'Could not search records. Try again.') || 'Could not search records. Try again.';
            }
        }, 250);
    }
    input.oninput = lookup;
    input.onfocus = lookup;
    search.addEventListener('focusout', e => { if (!search.contains(e.relatedTarget)) dismiss(); });
    search.addEventListener('click', e => { if (e.target.closest('.search-result')) dismiss(); });
    root.addEventListener('keydown', event => {
        if (event.key !== 'Escape') return;
        if (search.contains(event.target)) {
            input.focus();
            dismiss();
        }
        const dropdown = root.querySelector('#xrm-new-dropdown');
        if (dropdown && !dropdown.hidden) {
            // #3758 — one close path: restore focus to the trigger.
            if (window.XrmNewMenu && typeof window.XrmNewMenu.close === 'function') {
                window.XrmNewMenu.close({ restoreFocus: true });
            } else {
                const button = root.querySelector('#xrm-new-btn');
                if (button) { button.click(); button.focus(); }
            }
        }
    });
    function boot() {
        const params = window.__gbAppParams__ || {};
        const view = params.view || new URLSearchParams(location.search).get('view');
        if (tabs.some(t => t.dataset.view === view)) window.openXrmView(view, params.category);
        else if (mobile.value === 'relationships') activate('relationships', params.category);
    }
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot, {once:true});
    else setTimeout(boot, 0);
})();
