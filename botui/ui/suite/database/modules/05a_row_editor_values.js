(function () {
    "use strict";

    var DB = window.DB;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        if (params && typeof params === 'object') {
            Object.keys(params).forEach(function (name) {
                text = String(text).split('{' + name + '}').join(String(params[name]));
            });
        }
        return text;
    }

    function isBool(col) {
        return String(col.data_type || '').toLowerCase().indexOf('bool') !== -1;
    }

    function isJson(col) {
        return String(col.data_type || '').toLowerCase().indexOf('json') !== -1;
    }

    function isInteger(col) {
        var type = String(col.data_type || '').toLowerCase();
        if (/numeric|decimal|float|double|real|money/.test(type)) return false;
        return /(^|[^a-z])(smallint|integer|bigint|serial)/.test(type);
    }

    function isGenerated(col) {
        var type = String(col.data_type || '');
        return !!(col.generated || col.is_generated || /identity|serial/i.test(type));
    }

    function typeLabel(col) {
        var type = String(col.data_type || 'unknown');
        return type.indexOf('(') === -1 ? type : type.slice(0, type.indexOf('('));
    }

    function toBool(value) {
        if (typeof value === 'boolean') return value;
        if (value === null || value === undefined) return false;
        var text = String(value).trim().toLowerCase();
        return !(text === '' || text === 'false' || text === '0' || text === 'f' ||
            text === 'no' || text === 'off');
    }

    function toText(value) {
        if (value === null || value === undefined) return '';
        if (typeof value === 'object') return JSON.stringify(value);
        return String(value);
    }

    function sameValue(col, before, after) {
        if (before === null || before === undefined) {
            return after === null || after === undefined;
        }
        if (after === null || after === undefined) return false;
        if (isBool(col)) return toBool(before) === toBool(after);
        if (isJson(col)) {
            try {
                return JSON.stringify(JSON.parse(toText(before))) ===
                    JSON.stringify(JSON.parse(toText(after)));
            } catch (e) {
                return toText(before) === toText(after);
            }
        }
        if (DB.isNumericType(col.name)) {
            var left = Number(before);
            var right = Number(after);
            if (!isNaN(left) && !isNaN(right)) return left === right;
        }
        if (typeof before === 'object' || typeof after === 'object') {
            return toText(before) === toText(after);
        }
        return String(before) === String(after);
    }

    function required(col) {
        return t('db-required-field', '{column} is required.', { column: col.name });
    }

    function readValue(col, rowEl) {
        if (!rowEl) return { value: null, error: null };
        var input = rowEl.querySelector('[data-edit-col="' + CSS.escape(col.name) + '"]');
        var nullInput = rowEl.querySelector('[data-null-col="' + CSS.escape(col.name) + '"]');
        if (!input) return { value: null, error: null };
        if (nullInput && nullInput.checked) {
            if (!DB.isNullable(col.name)) return { value: null, error: required(col) };
            return { value: null, error: null };
        }
        if (input.type === 'checkbox') return { value: !!input.checked, error: null };

        var text = String(input.value == null ? '' : input.value);
        if (DB.isNumericType(col.name)) {
            var trimmed = text.trim();
            if (trimmed === '') {
                if (DB.isNullable(col.name)) return { value: null, error: null };
                return { value: null, error: required(col) };
            }
            var valid = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(trimmed);
            var numeric = Number(trimmed);
            if (!valid || isNaN(numeric)) {
                return {
                    value: text,
                    error: t('db-invalid-number', '{column} must be a number.', { column: col.name })
                };
            }
            if (isInteger(col) && Math.floor(numeric) !== numeric) {
                return {
                    value: text,
                    error: t('db-invalid-integer', '{column} must be a whole number.', { column: col.name })
                };
            }
            return { value: numeric, error: null };
        }
        if (isJson(col)) {
            var raw = text.trim();
            if (raw === '') {
                if (DB.isNullable(col.name)) return { value: null, error: null };
                return { value: null, error: required(col) };
            }
            try {
                var parsed = JSON.parse(raw);
                return {
                    value: parsed === null || typeof parsed === 'string' ? JSON.stringify(parsed) : parsed,
                    error: null
                };
            } catch (e) {
                return {
                    value: text,
                    error: t('db-invalid-json', '{column} must be valid JSON.', { column: col.name })
                };
            }
        }
        return { value: text, error: null };
    }

    DB.rowEditValues = {
        isBool: isBool,
        isJson: isJson,
        isInteger: isInteger,
        isGenerated: isGenerated,
        typeLabel: typeLabel,
        toBool: toBool,
        toText: toText,
        sameValue: sameValue,
        readValue: readValue
    };
})();
