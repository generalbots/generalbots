/* Retail inventory tabs: price lists, stock movements and reorders.
 * Loaded before retail.js; all state lives on window._retail after boot. */
(function () {
    'use strict';
    function api() { return window._retail || {}; }
    function esc(value) {
        var app = api();
        return app.escapeHtml ? app.escapeHtml(value) : String(value == null ? '' : value);
    }
    function label(key, fallback, params) {
        var app = api();
        if (app.label) return app.label(key, fallback, params);
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }
    function feedback(message, type) {
        var app = api();
        if (app.showFeedback) app.showFeedback(message, type);
    }
    function states() {
        return window.GBRetailStates || {
            loading: function () {}, empty: function () {}, filtered: function () {},
            error: function () {}, denied: function () {}
        };
    }
    function val(id) {
        var field = document.getElementById(id);
        return field ? String(field.value || '').trim() : '';
    }
    function setVal(id, value) {
        var field = document.getElementById(id);
        if (field) field.value = value == null ? '' : value;
    }
    function resetForm(modalId) {
        var form = document.querySelector('#' + modalId + ' form');
        if (form) form.reset();
    }
    function money(value) {
        return window.GBRetailMetrics ? window.GBRetailMetrics.money(value) : String(value == null ? '—' : value);
    }
    function errorText(result, fallback) {
        return (result && result.error) || fallback;
    }
    // ---------------------------------------------------------------------
    // Product prices
    // ---------------------------------------------------------------------
    async function loadPrices() {
        var app = api();
        var state = app.state;
        if (!state) return;
        var ticket = ++state.pricesTicket;
        states().loading(document.getElementById('prices-tbody'), 'table');
        var result = await app.apiCall('/api/retail/prices' + app.scopeQuery());
        if (ticket !== state.pricesTicket) return;
        state.pricesDenied = !result.ok && (result.status === 401 || result.status === 403);
        state.pricesError = !result.ok && !state.pricesDenied;
        if (result.ok) {
            var data = result.data;
            state.prices = Array.isArray(data) ? data : (data && data.items) || [];
            state.pricesLoaded = true;
            state.pricesDenied = false;
            state.pricesError = false;
        } else {
            state.prices = [];
            state.pricesLoaded = false;
        }
        renderPrices();
    }
    function renderPrices() {
        var app = api();
        var state = app.state || {};
        var tbody = document.getElementById('prices-tbody');
        if (!tbody) return;
        if (!state.prices || state.prices.length === 0) {
            if (state.pricesDenied) states().denied(tbody, loadPrices, 'table');
            else if (state.pricesError) states().error(tbody, loadPrices, 'table');
            else states().empty(tbody, {
                titleKey: 'retail-no-prices',
                titleFallback: 'No product prices configured'
            });
            return;
        }
        tbody.innerHTML = state.prices.map(function (price) {
            return '<tr>'
                + '<td>' + esc(price.branch_name || '') + '</td>'
                + '<td>' + esc(price.sku || '') + '</td>'
                + '<td>' + esc(price.product || '') + '</td>'
                + '<td>' + esc(price.tier || '') + '</td>'
                + '<td>' + esc(money(price.price)) + '</td>'
                + '<td>' + esc(String(price.min_qty == null ? '' : price.min_qty)) + '</td>'
                + '<td>' + esc(String(price.effective_from || '')) + '</td>'
                + '<td>' + esc(String(price.effective_until || '')) + '</td>'
                + '</tr>';
        }).join('');
    }
    // ---------------------------------------------------------------------
    // Pricing rules modal
    // ---------------------------------------------------------------------
    function showCreateRule() {
        var app = api();
        var state = app.state;
        var selected = state.currentBranch && state.currentBranch !== 'all'
            ? state.currentBranch
            : ((state.branches && state.branches[0] && state.branches[0].id) || '');
        state.editingRuleBranch = null;
        state.editingRuleIndex = -1;
        resetForm('retailRuleModal');
        if (window.GBRetailRecords) window.GBRetailRecords.fillBranchSelect('ruleBranch', false, selected);
        app.openModal('retailRuleModal');
    }
    function editRule(branchId, index) {
        var app = api();
        var state = app.state;
        var branch = (state.branches || []).filter(function (item) {
            return String(item.id) === String(branchId);
        })[0];
        var rule = branch && branch.pricing_rules ? branch.pricing_rules[Number(index)] : null;
        if (!rule) {
            feedback(label('retail-record-not-found', 'The selected record no longer exists.'), 'error');
            return;
        }
        state.editingRuleBranch = branchId;
        state.editingRuleIndex = Number(index);
        resetForm('retailRuleModal');
        if (window.GBRetailRecords) window.GBRetailRecords.fillBranchSelect('ruleBranch', false, branchId);
        setVal('ruleName', rule.name);
        setVal('ruleMargin', rule.margin);
        setVal('ruleMinMargin', rule.min_margin);
        setVal('ruleMarkup', rule.markup);
        app.openModal('retailRuleModal');
    }
    async function submitRule(event) {
        if (event) event.preventDefault();
        var app = api();
        var state = app.state;
        var branchId = val('ruleBranch') || state.editingRuleBranch;
        if (!branchId) {
            feedback(label('retail-rule-branch-required', 'Select a branch for this pricing rule.'), 'error');
            return;
        }
        var branch = (state.branches || []).filter(function (item) {
            return String(item.id) === String(branchId);
        })[0];
        if (!branch) {
            feedback(label('retail-record-not-found', 'The selected record no longer exists.'), 'error');
            return;
        }
        var rule = {
            name: val('ruleName'),
            margin: Number(val('ruleMargin')),
            min_margin: Number(val('ruleMinMargin')),
            markup: Number(val('ruleMarkup'))
        };
        if (!rule.name || !Number.isFinite(rule.margin) || !Number.isFinite(rule.min_margin) || !Number.isFinite(rule.markup)) {
            feedback(label('retail-save-failed', 'Could not save. Check the form values.'), 'error');
            return;
        }
        var rules = (branch.pricing_rules || []).slice();
        if (state.editingRuleIndex >= 0) rules[state.editingRuleIndex] = rule;
        else rules.push(rule);
        var payload = {
            code: branch.code,
            name: branch.name,
            address: branch.address,
            manager: branch.manager,
            status: branch.status,
            stock_value: branch.stock_value,
            pricing_rules: rules
        };
        var res = await app.apiCall('/api/retail/branches/' + encodeURIComponent(branch.id), {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(payload)
        });
        if (!res.ok) {
            feedback(errorText(res, label('retail-save-failed', 'Could not save. Check the form values.')), 'error');
            return;
        }
        app.closeModal('retailRuleModal');
        feedback(label('retail-rule-saved', 'Pricing rule saved'), 'success');
        app.loadBranches();
    }
    // ---------------------------------------------------------------------
    // Stock movements
    // ---------------------------------------------------------------------
    async function loadMovements() {
        var app = api();
        var state = app.state;
        if (!state) return;
        var ticket = ++state.movementsTicket;
        states().loading(document.getElementById('movements-tbody'), 'table');
        var result = await app.apiCall('/api/retail/movements' + app.scopeQuery());
        if (ticket !== state.movementsTicket) return;
        state.movementsDenied = !result.ok && (result.status === 401 || result.status === 403);
        state.movementsError = !result.ok && !state.movementsDenied;
        if (result.ok) {
            var data = result.data;
            state.movements = Array.isArray(data) ? data : (data && data.items) || [];
            state.movementsLoaded = true;
            state.movementsDenied = false;
            state.movementsError = false;
        } else {
            state.movements = [];
            state.movementsLoaded = false;
        }
        renderMovements();
    }
    function movementTypeLabel(kind) {
        var key = 'retail-movement-' + String(kind || '').toLowerCase();
        return label(key, String(kind || ''));
    }
    function renderMovements() {
        var app = api();
        var state = app.state || {};
        var tbody = document.getElementById('movements-tbody');
        if (!tbody) return;
        if (!state.movements || state.movements.length === 0) {
            if (state.movementsDenied) states().denied(tbody, loadMovements, 'table');
            else if (state.movementsError) states().error(tbody, loadMovements, 'table');
            else states().empty(tbody, {
                titleKey: 'retail-no-movements',
                titleFallback: 'No stock movements recorded'
            });
            return;
        }
        tbody.innerHTML = state.movements.map(function (movement) {
            var delta = Number(movement.delta);
            var deltaText = Number.isFinite(delta) ? (delta > 0 ? '+' : '') + String(delta) : '';
            return '<tr>'
                + '<td>' + esc(String(movement.created_at || '').slice(0, 10)) + '</td>'
                + '<td>' + esc(movement.branch_name || '') + '</td>'
                + '<td>' + esc(movement.sku || '') + '</td>'
                + '<td>' + esc(movement.product || '') + '</td>'
                + '<td>' + esc(movementTypeLabel(movement.kind)) + '</td>'
                + '<td>' + esc(deltaText) + '</td>'
                + '<td>' + esc(movement.reason || '') + '</td>'
                + '<td>' + esc(movement.reference || '') + '</td>'
                + '</tr>';
        }).join('');
    }
    function primaryBranch() {
        var state = api().state || {};
        if (state.currentBranch && state.currentBranch !== 'all') return state.currentBranch;
        var first = (state.branches || [])[0];
        return first ? String(first.id == null ? (first.code || '') : first.id) : '';
    }
    function showCreateMovement() {
        var app = api();
        resetForm('retailMovementModal');
        if (window.GBRetailRecords) window.GBRetailRecords.fillBranchSelect('movementBranch', false, primaryBranch());
        app.openModal('retailMovementModal');
    }
    async function submitMovement(event) {
        if (event) event.preventDefault();
        var app = api();
        var branchId = val('movementBranch');
        var sku = val('movementSku');
        var delta = Number(val('movementDelta'));
        if (!branchId || !sku || !Number.isFinite(delta) || !Number.isInteger(delta) || delta === 0) {
            feedback(label('retail-movement-invalid', 'Movement could not be recorded. Check the type and signed quantity.'), 'error');
            return;
        }
        var payload = {
            branch_id: branchId,
            sku: sku,
            product: val('movementProduct'),
            kind: val('movementKind'),
            delta: delta,
            reason: val('movementReason'),
            reference: val('movementReference')
        };
        var res = await app.apiPost('/api/retail/movements', payload);
        if (!res.ok) {
            feedback(errorText(res, label('retail-movement-invalid', 'Movement could not be recorded. Check the type and signed quantity.')), 'error');
            return;
        }
        app.closeModal('retailMovementModal');
        feedback(label('retail-movement-created', 'Stock movement recorded'), 'success');
        app.loadStock();
        loadMovements();
    }
    // ---------------------------------------------------------------------
    // Reorders
    // ---------------------------------------------------------------------
    async function loadReorders() {
        var app = api();
        var state = app.state;
        if (!state) return;
        var ticket = ++state.reordersTicket;
        states().loading(document.getElementById('reorders-tbody'), 'table');
        var result = await app.apiCall('/api/retail/reorders' + app.scopeQuery());
        if (ticket !== state.reordersTicket) return;
        state.reordersDenied = !result.ok && (result.status === 401 || result.status === 403);
        state.reordersError = !result.ok && !state.reordersDenied;
        if (result.ok) {
            var data = result.data;
            state.reorders = Array.isArray(data) ? data : (data && data.items) || [];
            state.reordersLoaded = true;
            state.reordersDenied = false;
            state.reordersError = false;
        } else {
            state.reorders = [];
            state.reordersLoaded = false;
        }
        renderReorders();
    }
    function reorderStatusLabel(status) {
        var key = 'retail-status-' + String(status || '').toLowerCase();
        return label(key, String(status || ''));
    }
    function renderReorders() {
        var app = api();
        var state = app.state || {};
        var tbody = document.getElementById('reorders-tbody');
        if (!tbody) return;
        if (!state.reorders || state.reorders.length === 0) {
            if (state.reordersDenied) states().denied(tbody, loadReorders, 'table');
            else if (state.reordersError) states().error(tbody, loadReorders, 'table');
            else states().empty(tbody, {
                titleKey: 'retail-no-reorders',
                titleFallback: 'No reorders planned'
            });
            return;
        }
        var statuses = ['planned', 'ordered', 'received', 'cancelled'];
        tbody.innerHTML = state.reorders.map(function (reorder) {
            var options = statuses.map(function (status) {
                var selected = String(reorder.status || '') === status ? ' selected' : '';
                return '<option value="' + status + '"' + selected + '>' + esc(reorderStatusLabel(status)) + '</option>';
            }).join('');
            return '<tr>'
                + '<td>' + esc(reorder.branch_name || '') + '</td>'
                + '<td>' + esc(reorder.sku || '') + '</td>'
                + '<td>' + esc(reorder.product || '') + '</td>'
                + '<td>' + esc(reorder.supplier_name || label('retail-supplier-none', 'No supplier')) + '</td>'
                + '<td>' + esc(String(reorder.quantity == null ? '' : reorder.quantity)) + '</td>'
                + '<td><select aria-label="' + esc(label('label-status', 'Status')) + '" data-retail-reorder-status="' + esc(String(reorder.id == null ? '' : reorder.id)) + '">' + options + '</select></td>'
                + '</tr>';
        }).join('');
        tbody.querySelectorAll('[data-retail-reorder-status]').forEach(function (select) {
            select.addEventListener('change', function () {
                updateReorderStatus(this.getAttribute('data-retail-reorder-status'), this.value);
            });
        });
    }
    function fillSupplierSelect(selected) {
        var app = api();
        var select = document.getElementById('reorderSupplier');
        if (!select) return;
        var suppliers = (app.state && app.state.suppliers) || [];
        var options = '<option value="">' + esc(label('retail-supplier-none', 'No supplier')) + '</option>';
        suppliers.forEach(function (supplier) {
            var value = String(supplier.id == null ? '' : supplier.id);
            options += '<option value="' + esc(value) + '"' + (String(selected || '') === value ? ' selected' : '') + '>'
                + esc(supplier.name || value) + '</option>';
        });
        select.innerHTML = options;
    }
    function showCreateReorder() {
        var app = api();
        resetForm('retailReorderModal');
        if (window.GBRetailRecords) window.GBRetailRecords.fillBranchSelect('reorderBranch', false, primaryBranch());
        fillSupplierSelect('');
        app.openModal('retailReorderModal');
    }
    async function submitReorder(event) {
        if (event) event.preventDefault();
        var app = api();
        var branchId = val('reorderBranch');
        var sku = val('reorderSku');
        var quantity = Number(val('reorderQuantity'));
        if (!branchId || !sku || !Number.isFinite(quantity) || !Number.isInteger(quantity) || quantity < 1) {
            feedback(label('retail-save-failed', 'Could not save. Check the form values.'), 'error');
            return;
        }
        var payload = {
            branch_id: branchId,
            supplier_id: val('reorderSupplier') || null,
            sku: sku,
            product: val('reorderProduct'),
            quantity: quantity,
            status: val('reorderStatus')
        };
        var res = await app.apiPost('/api/retail/reorders', payload);
        if (!res.ok) {
            feedback(errorText(res, label('retail-save-failed', 'Could not save. Check the form values.')), 'error');
            return;
        }
        app.closeModal('retailReorderModal');
        feedback(label('retail-reorder-created', 'Reorder saved'), 'success');
        loadReorders();
    }
    async function updateReorderStatus(id, status) {
        var app = api();
        var res = await app.apiCall('/api/retail/reorders/' + encodeURIComponent(id), {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ status: status })
        });
        if (!res.ok) {
            feedback(errorText(res, label('retail-save-failed', 'Could not save. Check the form values.')), 'error');
            loadReorders();
            return;
        }
        feedback(label('retail-reorder-updated', 'Reorder status updated'), 'success');
        loadReorders();
    }
    function loadAll() {
        loadPrices();
        loadMovements();
        loadReorders();
    }
    window.GBRetailInventory = {
        loadAll: loadAll,
        onScopeChange: loadAll,
        loadPrices: loadPrices,
        loadMovements: loadMovements,
        loadReorders: loadReorders,
        renderPrices: renderPrices,
        renderMovements: renderMovements,
        renderReorders: renderReorders,
        showCreateRule: showCreateRule,
        editRule: editRule,
        submitRule: submitRule,
        showCreateMovement: showCreateMovement,
        submitMovement: submitMovement,
        showCreateReorder: showCreateReorder,
        submitReorder: submitReorder,
        updateReorderStatus: updateReorderStatus
    };
})();
