"use strict";
(function() {
    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    var KIND_OPTIONS = [
        { value: 'client', key: 'xrm-cf-opt-client', fallback: 'Client' },
        { value: 'prospect', key: 'xrm-cf-opt-prospect', fallback: 'Prospect' },
        { value: 'partner', key: 'xrm-cf-opt-partner', fallback: 'Partner' },
        { value: 'vendor', key: 'xrm-cf-opt-vendor', fallback: 'Vendor' },
        { value: 'other', key: 'xrm-cf-opt-other', fallback: 'Other' }
    ];

    var EMAIL_ROLE_OPTIONS = [
        { value: 'work', key: 'xrm-cf-opt-work', fallback: 'Work' },
        { value: 'personal', key: 'xrm-cf-opt-personal', fallback: 'Personal' },
        { value: 'billing', key: 'xrm-cf-opt-billing', fallback: 'Billing' },
        { value: 'other', key: 'xrm-cf-opt-other', fallback: 'Other' }
    ];

    var SCHEMA = {
        contact: [
            { key: 'kind', type: 'select', labelKey: 'xrm-cf-kind', label: 'Kind', options: KIND_OPTIONS },
            { key: 'email_role', type: 'select', labelKey: 'xrm-cf-email-role', label: 'E-mail role', options: EMAIL_ROLE_OPTIONS },
            { key: 'do_not_contact', type: 'boolean', labelKey: 'xrm-cf-do-not-contact', label: 'Do not contact' },
            { key: 'legacy_source', type: 'text', labelKey: 'xrm-cf-legacy-source', label: 'Legacy source' }
        ],
        lead: [
            { key: 'kind', type: 'select', labelKey: 'xrm-cf-kind', label: 'Kind', options: KIND_OPTIONS },
            { key: 'stage_focus', type: 'text', labelKey: 'xrm-cf-stage-focus', label: 'Stage focus' },
            { key: 'sector_focus', type: 'text', labelKey: 'xrm-cf-sector-focus', label: 'Sector focus' },
            { key: 'deadline', type: 'date', labelKey: 'xrm-cf-deadline', label: 'Deadline' },
            { key: 'do_not_contact', type: 'boolean', labelKey: 'xrm-cf-do-not-contact', label: 'Do not contact' },
            { key: 'legacy_source', type: 'text', labelKey: 'xrm-cf-legacy-source', label: 'Legacy source' }
        ],
        account: [
            { key: 'sector_focus', type: 'text', labelKey: 'xrm-cf-sector-focus', label: 'Sector focus' },
            { key: 'cheque_min', type: 'number', labelKey: 'xrm-cf-cheque-min', label: 'Cheque minimum' },
            { key: 'cheque_max', type: 'number', labelKey: 'xrm-cf-cheque-max', label: 'Cheque maximum' },
            { key: 'do_not_contact', type: 'boolean', labelKey: 'xrm-cf-do-not-contact', label: 'Do not contact' },
            { key: 'legacy_source', type: 'text', labelKey: 'xrm-cf-legacy-source', label: 'Legacy source' }
        ],
        deal: [
            { key: 'kind', type: 'select', labelKey: 'xrm-cf-kind', label: 'Kind', options: KIND_OPTIONS },
            { key: 'stage_focus', type: 'text', labelKey: 'xrm-cf-stage-focus', label: 'Stage focus' },
            { key: 'cheque_min', type: 'number', labelKey: 'xrm-cf-cheque-min', label: 'Cheque minimum' },
            { key: 'cheque_max', type: 'number', labelKey: 'xrm-cf-cheque-max', label: 'Cheque maximum' },
            { key: 'deadline', type: 'date', labelKey: 'xrm-cf-deadline', label: 'Deadline' },
            { key: 'legacy_source', type: 'text', labelKey: 'xrm-cf-legacy-source', label: 'Legacy source' }
        ]
    };

    var ERROR_TEXT = {
        invalid_number: ['xrm-cf-error-number', 'Enter a valid number.'],
        invalid_date: ['xrm-cf-error-date', 'Enter a valid date (YYYY-MM-DD).'],
        invalid_select: ['xrm-cf-error-select', 'Choose one of the listed options.'],
        invalid_text: ['xrm-cf-error-text', 'Enter a valid value.'],
        invalid_boolean: ['xrm-cf-error-boolean', 'Enter true or false.'],
        too_long: ['xrm-cf-error-too-long', 'The value is too long.'],
        invalid_value: ['xrm-cf-error-invalid', 'Invalid value.']
    };

    function schemaFor(entity) {
        return SCHEMA[entity === 'opportunity' ? 'deal' : entity] || [];
    }

    function fieldId(key) {
        return 'xrm-cf-' + key.replace(/_/g, '-');
    }

    function errorNode(key) {
        var node = document.createElement('div');
        node.className = 'xrm-field-error';
        node.setAttribute('data-error-for', key);
        node.setAttribute('role', 'alert');
        node.hidden = true;
        return node;
    }

    function createInput(def, value) {
        var input;
        if (def.type === 'select') {
            input = document.createElement('select');
            input.className = 'xrm-form-select';
            var blank = document.createElement('option');
            blank.value = '';
            blank.textContent = t('xrm-cf-choose', 'Choose…');
            input.appendChild(blank);
            (def.options || []).forEach(function(option) {
                var item = document.createElement('option');
                item.value = option.value;
                item.textContent = t(option.key, option.fallback);
                input.appendChild(item);
            });
            if (value !== null && value !== undefined) input.value = String(value);
        } else if (def.type === 'boolean') {
            input = document.createElement('input');
            input.type = 'checkbox';
            input.className = 'xrm-cf-checkbox';
            input.checked = value === true || value === 'true';
        } else {
            input = document.createElement('input');
            input.className = 'xrm-form-input';
            input.type = def.type === 'number' ? 'number' : def.type === 'date' ? 'date' : 'text';
            if (def.type === 'number') input.step = 'any';
            if (value !== null && value !== undefined) input.value = String(value);
        }
        input.id = fieldId(def.key);
        input.setAttribute('data-custom-field', def.key);
        return input;
    }

    function render(entity, values) {
        var grid = document.querySelector('#xrm-modal-content [data-custom-fields-grid]');
        if (!grid) return;
        grid.innerHTML = '';
        var defs = schemaFor(entity);
        var container = grid.closest('[data-custom-fields]');
        if (container) container.hidden = defs.length === 0;
        var data = values && typeof values === 'object' ? values : {};
        defs.forEach(function(def) {
            var group = document.createElement('div');
            group.className = def.type === 'boolean'
                ? 'xrm-form-group xrm-custom-field-boolean'
                : 'xrm-form-group';
            var label = document.createElement('label');
            label.className = 'xrm-form-label';
            label.htmlFor = fieldId(def.key);
            label.textContent = t(def.labelKey, def.label);
            group.appendChild(label);
            group.appendChild(createInput(def, data[def.key]));
            group.appendChild(errorNode(def.key));
            grid.appendChild(group);
        });
    }

    function collect(form) {
        var values = {};
        var invalid = [];
        schemaFor(form.dataset.entity).forEach(function(def) {
            var input = form.querySelector('[data-custom-field="' + def.key + '"]');
            if (!input) return;
            if (def.type === 'boolean') {
                values[def.key] = !!input.checked;
                return;
            }
            var raw = (input.value || '').trim();
            if (!raw) return;
            if (def.type === 'number') {
                var number = Number(raw);
                if (!isFinite(number)) {
                    invalid.push({ key: def.key, code: 'invalid_number' });
                    return;
                }
                values[def.key] = number;
            } else {
                values[def.key] = raw;
            }
        });
        return { values: values, invalid: invalid };
    }

    function errorText(code) {
        var entry = ERROR_TEXT[code] || ERROR_TEXT.invalid_value;
        return t(entry[0], entry[1]);
    }

    function clearErrors(form) {
        form.querySelectorAll('[data-error-for]').forEach(function(node) {
            node.hidden = true;
            node.textContent = '';
        });
        form.querySelectorAll('[data-custom-field]').forEach(function(input) {
            input.removeAttribute('aria-invalid');
        });
    }

    function showError(form, key, code) {
        var node = form.querySelector('[data-error-for="' + key + '"]');
        var input = form.querySelector('[data-custom-field="' + key + '"]');
        if (node) {
            node.textContent = errorText(code);
            node.hidden = false;
        }
        if (input) input.setAttribute('aria-invalid', 'true');
    }

    window.xrmCustomFields = {
        render: render,
        collect: collect,
        clearErrors: clearErrors,
        showError: showError,
        errorText: errorText
    };
})();
