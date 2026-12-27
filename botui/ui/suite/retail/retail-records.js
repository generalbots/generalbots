/* Retail record modals: branch, promotion and supplier create/edit flows.
 * Loaded before retail.js so the app can delegate its action wrappers. */
(function () {
    'use strict';

    function api() { return window._retail || {}; }

    function esc(value) {
        var app = api();
        return app.escapeHtml ? app.escapeHtml(value) : String(value == null ? '' : value);
    }

    function label(key, fallback) {
        var app = api();
        if (app.label) return app.label(key, fallback);
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function feedback(message, type) {
        var app = api();
        if (app.showFeedback) app.showFeedback(message, type);
    }

    function formValue(id) {
        var field = document.getElementById(id);
        return field ? String(field.value || '').trim() : '';
    }

    function openNewRecord(id) {
        var form = document.querySelector('#' + id + ' form');
        if (!form) return;
        form.reset();
        var app = api();
        if (app.openModal) app.openModal(id);
    }

    function fillBranchSelect(id, includeAll, selected) {
        var select = document.getElementById(id);
        if (!select) return;
        var app = api();
        var branches = (app.state && app.state.branches) || [];
        var options = includeAll
            ? '<option value="">' + esc(label('retail-all-branches', 'All branches')) + '</option>'
            : '<option value="">' + esc(label('retail-select-branch', 'Select a branch')) + '</option>';
        branches.forEach(function (branch) {
            var value = String(branch.id == null ? (branch.code || '') : branch.id);
            var selectedAttr = String(selected == null ? '' : selected) === value ? ' selected' : '';
            options += '<option value="' + esc(value) + '"' + selectedAttr + '>' +
                esc(branch.name || branch.code || value) + '</option>';
        });
        select.innerHTML = options;
    }

    function showCreateBranch() {
        var app = api();
        app.state.editingBranchId = null;
        openNewRecord('retailBranchModal');
    }

    function showCreatePromo() {
        var app = api();
        app.state.editingPromoId = null;
        openNewRecord('retailPromoModal');
        fillBranchSelect('promoStore', true, '');
    }

    function showCreateSupplier() {
        openNewRecord('retailSupplierModal');
    }

    async function editBranch(id) {
        var app = api();
        var result = await app.apiCall('/api/retail/branches');
        var data = result.ok ? result.data : null;
        var list = Array.isArray(data) ? data : (data && data.items) || [];
        var branch = list.filter(function (item) { return String(item.id) === String(id); })[0];
        if (!branch) {
            feedback(result.ok ? label('retail-record-not-found', 'The selected record no longer exists.')
                : label('retail-save-failed', 'Could not save. Check the form values.'), 'error');
            return;
        }
        app.state.editingBranchId = id;
        var set = function (fieldId, value) {
            var field = document.getElementById(fieldId);
            if (field) field.value = value == null ? '' : value;
        };
        set('branchCode', branch.code);
        set('branchName', branch.name);
        set('branchAddress', branch.address);
        set('branchManager', branch.manager);
        set('branchStock', branch.stock_value);
        set('branchStatus', branch.status);
        app.openModal('retailBranchModal');
    }

    async function submitBranch(event) {
        if (event) event.preventDefault();
        var app = api();
        var name = formValue('branchName');
        if (!name) {
            feedback(label('retail-branch-name-required', 'Name is required'), 'error');
            return;
        }
        var payload = {
            code: formValue('branchCode'),
            name: name,
            address: formValue('branchAddress'),
            manager: formValue('branchManager'),
            status: formValue('branchStatus'),
            stock_value: formValue('branchStock')
        };
        var editing = app.state.editingBranchId;
        var url = editing ? ('/api/retail/branches/' + editing) : '/api/retail/branches';
        var method = editing ? 'PUT' : 'POST';
        var result = await app.apiCall(url, {
            method: method,
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(payload)
        });
        if (!result.ok) {
            feedback(result.error || label('retail-save-failed', 'Could not save. Check the form values.'), 'error');
            return;
        }
        app.closeModal('retailBranchModal');
        feedback(label('retail-branch-saved', 'Branch saved'), 'success');
        app.loadBranches();
    }

    function editPromo(id) {
        var app = api();
        var promos = (app.state && app.state.promos) || [];
        var promo = promos.filter(function (item) { return String(item.id) === String(id); })[0];
        if (!promo) {
            feedback(label('retail-record-not-found', 'The selected record no longer exists.'), 'error');
            return;
        }
        app.state.editingPromoId = id;
        openNewRecord('retailPromoModal');
        fillBranchSelect('promoStore', true, promo.store_id || '');
        var set = function (fieldId, value) {
            var field = document.getElementById(fieldId);
            if (field) field.value = value == null ? '' : value;
        };
        set('promoName', promo.name);
        set('promoType', promo.type);
        set('promoDiscount', promo.discount);
        set('promoFrom', String(promo.valid_from || '').slice(0, 10));
        set('promoTo', String(promo.valid_to || '').slice(0, 10));
        var statusField = document.getElementById('promoStatus');
        if (statusField) {
            statusField.value = ['active', 'paused', 'expired'].indexOf(promo.status) >= 0 ? promo.status : 'paused';
        }
    }

    async function submitPromo(event) {
        if (event) event.preventDefault();
        var app = api();
        var name = formValue('promoName');
        if (!name) {
            feedback(label('retail-promo-name-required', 'Promotion name is required'), 'error');
            return;
        }
        var storeValue = formValue('promoStore');
        var payload = {
            name: name,
            type: formValue('promoType'),
            discount: formValue('promoDiscount'),
            valid_from: formValue('promoFrom') || null,
            valid_to: formValue('promoTo') || null,
            status: formValue('promoStatus'),
            store_id: storeValue || null
        };
        var editing = app.state.editingPromoId;
        var url = editing ? ('/api/retail/promotions/' + encodeURIComponent(editing)) : '/api/retail/promotions';
        var res = editing ? await app.apiCall(url, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(payload)
        }) : await app.apiPost(url, payload);
        if (!res.ok) {
            feedback(res.error || label('retail-save-failed', 'Could not save. Check the form values.'), 'error');
            return;
        }
        app.state.editingPromoId = null;
        app.closeModal('retailPromoModal');
        feedback(label('retail-promotion-saved', 'Promotion saved'), 'success');
        app.loadPromos();
    }

    async function togglePromo(id) {
        var app = api();
        var promos = (app.state && app.state.promos) || [];
        var promo = promos.filter(function (item) { return String(item.id) === String(id); })[0];
        if (!promo) {
            feedback(label('retail-record-not-found', 'The selected record no longer exists.'), 'error');
            return;
        }
        var nextStatus = promo.status === 'active' ? 'paused' : 'active';
        var payload = {
            name: promo.name,
            type: promo.type,
            discount: promo.discount,
            valid_from: promo.valid_from || null,
            valid_to: promo.valid_to || null,
            status: nextStatus,
            store_id: promo.store_id || null
        };
        var res = await app.apiCall('/api/retail/promotions/' + encodeURIComponent(id), {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(payload)
        });
        if (!res.ok) {
            feedback(res.error || label('retail-save-failed', 'Could not save. Check the form values.'), 'error');
            return;
        }
        feedback(label('retail-promotion-saved', 'Promotion saved'), 'success');
        app.loadPromos();
    }

    async function submitSupplier(event) {
        if (event) event.preventDefault();
        var app = api();
        var name = formValue('supplierName');
        if (!name) {
            feedback(label('retail-supplier-name-required', 'Supplier name is required'), 'error');
            return;
        }
        var payload = {
            cnpj: formValue('supplierCnpj'),
            name: name,
            contact: formValue('supplierContact'),
            email: formValue('supplierEmail'),
            lead_time_days: parseInt(formValue('supplierLead') || '0', 10),
            rating: parseFloat(formValue('supplierRating') || '0')
        };
        var res = await app.apiPost('/api/retail/suppliers', payload);
        if (!res.ok) {
            feedback(res.error || label('retail-save-failed', 'Could not save. Check the form values.'), 'error');
            return;
        }
        app.closeModal('retailSupplierModal');
        feedback(label('retail-supplier-saved', 'Supplier saved'), 'success');
        app.loadSuppliers();
    }

    window.GBRetailRecords = {
        fillBranchSelect: fillBranchSelect,
        showCreateBranch: showCreateBranch,
        showCreatePromo: showCreatePromo,
        showCreateSupplier: showCreateSupplier,
        editPromo: editPromo,
        editBranch: editBranch,
        submitBranch: submitBranch,
        submitPromo: submitPromo,
        submitSupplier: submitSupplier,
        togglePromo: togglePromo
    };
})();
