/* #3529 — drill from a stock warning into the matching inventory row and
 * return to the alert filter that was active before the drill-down. */
(function () {
    'use strict';
    var returnSearch = '';
    var returnFocus = null;

    function api() { return window._retail || {}; }

    function label(key, fallback) {
        try { return window.gbT ? (window.gbT(key, fallback) || fallback) : fallback; }
        catch (error) { return fallback; }
    }

    window.GBRetailWorkflow = {
        drill: function (sku, branch, rowIndex, opener) {
            var app = api();
            var search = document.getElementById('stock-search');
            returnSearch = search ? search.value : '';
            returnFocus = opener || null;
            if (typeof app.switchTab === 'function') {
                app.switchTab('stock', document.getElementById('retail-tab-stock'));
            }
            if (typeof app.renderStock === 'function') app.renderStock();
            if (search) {
                search.value = sku || '';
                if (typeof app.searchStock === 'function') app.searchStock(sku || '');
            }
            var rows = Array.prototype.slice.call(document.querySelectorAll('#stock-tbody tr'));
            var row = rows.filter(function (tr) {
                var key = tr.getAttribute('data-retail-key') ?? (tr.getAttribute('data-retail-sku') ||
                    tr.getAttribute('data-retail-product') || '');
                var rowBranch = tr.getAttribute('data-retail-branch') || '';
                var exactIndex = rowIndex != null && tr.getAttribute('data-retail-stock-index') === String(rowIndex);
                return (rowIndex == null || exactIndex) && key === String(sku || '') &&
                    (!branch || rowBranch === String(branch));
            })[0];
            if (!row) {
                var note = document.getElementById('retail-stock-scope');
                if (note) note.textContent = label('retail-stock-not-found',
                    'This warning no longer matches the current inventory filter.');
            } else {
                row.classList.add('is-highlighted');
                if (typeof row.scrollIntoView === 'function') row.scrollIntoView({ block: 'nearest' });
                row.tabIndex = -1;
                if (typeof row.focus === 'function') row.focus({ preventScroll: true });
            }
            var back = document.getElementById('retail-alerts-back');
            if (back) back.hidden = false;
        },

        back: function () {
            var app = api();
            var search = document.getElementById('stock-search');
            var back = document.getElementById('retail-alerts-back');
            Array.prototype.slice.call(document.querySelectorAll('#stock-tbody tr.is-highlighted'))
                .forEach(function (tr) { tr.classList.remove('is-highlighted'); });
            if (search) {
                search.value = returnSearch || '';
                if (typeof app.searchStock === 'function') app.searchStock(search.value);
            }
            if (back) back.hidden = true;
            var tab = document.getElementById('retail-tab-dashboard');
            if (typeof app.switchTab === 'function') app.switchTab('dashboard', tab);
            var target = returnFocus && returnFocus.isConnected ? returnFocus : tab;
            if (target && typeof target.focus === 'function') target.focus();
            returnFocus = null;
        }
    };
})();
