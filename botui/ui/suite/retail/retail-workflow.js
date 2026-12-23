/* #3529 — drill from a stock warning into the matching inventory row and
 * return to the alert filter that was active before the drill-down. */
(function () {
    'use strict';
    var returnSearch = '';
    var returnAlert = null;

    function api() { return window._retail || {}; }

    function label(key, fallback) {
        try { return window.gbT ? (window.gbT(key, fallback) || fallback) : fallback; }
        catch (error) { return fallback; }
    }

    window.GBRetailWorkflow = {
        drill: function (sku, branch) {
            var app = api();
            var search = document.getElementById('stock-search');
            var back = document.getElementById('retail-alerts-back');
            if (!back || back.hidden) returnSearch = search ? search.value : '';
            returnAlert = { sku: String(sku || ''), branch: String(branch || '') };
            if (back) back.hidden = false;
            if (typeof app.switchTab === 'function') {
                app.switchTab('stock', document.getElementById('retail-tab-stock'));
            }
            if (typeof app.renderStock === 'function') app.renderStock();
            if (search) {
                search.value = sku || '';
                if (typeof app.searchStock === 'function') app.searchStock(sku || '');
            }
            var rows = Array.prototype.slice.call(document.querySelectorAll('#stock-tbody tr[data-retail-key]'));
            var row = rows.filter(function (tr) {
                var key = tr.getAttribute('data-retail-key') || tr.getAttribute('data-retail-sku') ||
                    tr.getAttribute('data-retail-product') || '';
                var rowBranch = tr.getAttribute('data-retail-branch') || '';
                return Boolean(sku) && key === returnAlert.sku && (!branch || rowBranch === returnAlert.branch);
            })[0];
            document.getElementById('retail-alert-missing').textContent = '';
            if (!row) {
                var note = document.getElementById('retail-alert-missing');
                if (note) note.textContent = label('retail-stock-not-found',
                    'This warning no longer matches the current inventory filter.');
                if (back) back.focus();
            } else {
                row.classList.add('is-highlighted');
                if (typeof row.scrollIntoView === 'function') row.scrollIntoView({ block: 'nearest' });
                row.tabIndex = -1;
                if (typeof row.focus === 'function') row.focus({ preventScroll: true });
            }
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
            document.getElementById('retail-alert-missing').textContent = '';
            if (typeof app.switchTab === 'function') {
                var tab = document.getElementById('retail-tab-dashboard');
                app.switchTab('dashboard', tab);
                var alerts = document.querySelectorAll('#stock-alerts [data-retail-stock-link]');
                var origin = returnAlert && Array.from(alerts).find(function (button) {
                    return button.dataset.retailStockLink === returnAlert.sku &&
                        button.dataset.retailStockBranch === returnAlert.branch;
                });
                if (origin || tab) (origin || tab).focus();
                returnAlert = null;
            }
        }
    };
})();
