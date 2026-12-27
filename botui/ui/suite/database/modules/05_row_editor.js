(function () {
    "use strict";

    var DB = window.DB;
    var DBApp = window.DBApp;
    var V = DB.rowEditValues;

    function t(key, fallback, params) {
        var text = window.gbT ? window.gbT(key, fallback, params) : fallback;
        if (params && typeof params === 'object') {
            Object.keys(params).forEach(function (name) {
                text = String(text).split('{' + name + '}').join(String(params[name]));
            });
        }
        return text;
    }

    function column(name) {
        for (var i = 0; i < DB.columns.length; i++) {
            if (DB.columns[i].name === name) return DB.columns[i];
        }
        return null;
    }

    function isGenerated(col) {
        return V.isGenerated(col);
    }

    function isBool(col) {
        return V.isBool(col);
    }

    function isNumericColumn(col) {
        var type = String(col.data_type || '').toLowerCase();
        return /int|numeric|decimal|float|double|real|serial|money/.test(type);
    }

    function rawText(value) {
        return V.toText(value);
    }

    function typeLabel(col) {
        return V.typeLabel(col);
    }

    function buildRow(col, value, snapshot, index) {
        var generated = isGenerated(col);
        var pk = !!col.is_pk;
        var nullable = col.nullable !== false;
        var numericColumn = isNumericColumn(col);
        var readOnly = pk || generated;
        var before = snapshot ? snapshot[col.name] : undefined;
        var currentValue = snapshot ? snapshot[col.name] : (DB.rows[index] ? DB.rows[index][col.name] : value);
        var row = document.createElement('div');
        row.className = 'db-diff-row';
        row.setAttribute('data-col', col.name);
        row.setAttribute('data-type', col.data_type || '');
        row.setAttribute('data-readonly', readOnly ? '1' : '0');

        var head = document.createElement('div');
        head.className = 'db-diff-field';
        var name = document.createElement('span');
        name.className = 'db-diff-name';
        name.textContent = col.name;
        head.appendChild(name);
        if (pk) {
            var pkBadge = document.createElement('span');
            pkBadge.className = 'db-pk-badge';
            pkBadge.textContent = 'PK';
            head.appendChild(pkBadge);
        }
        if (generated) {
            var autoBadge = document.createElement('span');
            autoBadge.className = 'db-default-hint';
            autoBadge.textContent = t('db-generated', 'generated');
            head.appendChild(autoBadge);
        }

        var type = document.createElement('span');
        type.className = 'db-diff-type';
        type.textContent = typeLabel(col);

        var beforeEl = document.createElement('span');
        beforeEl.className = 'db-diff-before';
        beforeEl.textContent = before === undefined ? '—' : (before === null ? t('db-null', 'NULL') : rawText(before));
        beforeEl.title = beforeEl.textContent;

        var editor = document.createElement('div');
        editor.className = 'db-diff-editor';
        var input;
        if (readOnly) {
            input = document.createElement('input');
            input.type = 'text';
            input.className = 'db-input';
            input.value = rawText(currentValue);
            input.readOnly = true;
            input.setAttribute('aria-readonly', 'true');
        } else if (isBool(col)) {
            input = document.createElement('input');
            input.type = 'checkbox';
            input.className = 'db-bool-input';
            input.checked = V.toBool(currentValue);
        } else if (V.isJson(col)) {
            input = document.createElement('textarea');
            input.className = 'db-input db-diff-textarea';
            input.rows = 2;
            input.value = rawText(currentValue);
        } else {
            input = document.createElement('input');
            input.type = 'text';
            input.inputMode = numericColumn ? 'decimal' : 'text';
            input.className = 'db-input';
            input.value = rawText(currentValue);
            if (numericColumn) input.setAttribute('data-numeric', '1');
        }
        input.setAttribute('data-edit-col', col.name);
        input.setAttribute('aria-label', col.name);
        editor.appendChild(input);

        var nullToggle = document.createElement('label');
        nullToggle.className = 'db-null-toggle';
        var nullInput = document.createElement('input');
        nullInput.type = 'checkbox';
        nullInput.setAttribute('data-null-col', col.name);
        nullInput.disabled = readOnly || !nullable || isBool(col);
        var current = currentValue;
        nullInput.checked = !readOnly && (current === null || current === undefined);
        nullToggle.appendChild(nullInput);
        nullToggle.appendChild(document.createTextNode(' ' + t('db-null', 'NULL')));
        if (nullInput.checked && input.type !== 'checkbox') input.disabled = true;
        nullInput.addEventListener('change', function () {
            if (input.type === 'checkbox') return;
            input.disabled = nullInput.checked;
            if (nullInput.checked) {
                input.dataset.savedValue = input.value;
                input.value = '';
            } else if (input.dataset.savedValue != null) {
                input.value = input.dataset.savedValue;
            }
            input.dispatchEvent(new Event('input', { bubbles: true }));
        });

        var explain = document.createElement('button');
        explain.type = 'button';
        explain.className = 'db-diff-explain';
        explain.textContent = '“i”';
        explain.setAttribute('aria-label', t('db-explain-type', 'Explain this field type'));
        explain.addEventListener('click', function () {
            DBApp.explainField(col.name);
        });

        row.appendChild(head);
        row.appendChild(type);
        row.appendChild(beforeEl);
        row.appendChild(editor);
        row.appendChild(nullToggle);
        row.appendChild(explain);
        return row;
    }

    function renderEditor(index, snapshot, mode, columnsOverride) {
        var body = document.getElementById('db-row-edit-body');
        if (!body) return;
        var columns = columnsOverride && columnsOverride.length ? columnsOverride : DB.columns;
        body.innerHTML = '';
        var grid = document.createElement('div');
        grid.className = 'db-diff-grid';
        grid.setAttribute('role', 'table');
        var head = document.createElement('div');
        head.className = 'db-diff-head';
        head.innerHTML = '<span>' + t('db-field', 'Field') + '</span><span>' + t('db-type', 'Type')
            + '</span><span>' + t('db-before', 'Before') + '</span><span>' + t('db-new-value', 'New value')
            + '</span><span>' + t('db-null', 'NULL') + '</span><span></span>';
        grid.appendChild(head);
        columns.forEach(function (col) {
            var value = DB.rows[index] ? DB.rows[index][col.name] : null;
            grid.appendChild(buildRow(col, value, snapshot, index));
        });
        var errors = document.createElement('div');
        errors.id = 'db-diff-errors';
        errors.className = 'db-diff-errors';
        errors.setAttribute('role', 'alert');
        errors.setAttribute('aria-live', 'assertive');
        errors.hidden = true;
        body.appendChild(errors);
        body.appendChild(grid);
        var stale = document.getElementById('db-stale-banner');
        if (stale) stale.hidden = true;
        if (mode === 'new') {
            var hint = document.createElement('p');
            hint.className = 'db-diff-hint';
            hint.textContent = t('db-new-row-hint', 'Primary keys and generated columns are filled by the database.');
            body.insertBefore(hint, grid);
        }
    }

    DB.renderRowEditor = renderEditor;

    DBApp.openRowEditor = function openRowEditor(row) {
        var modal = document.getElementById('db-cell-edit-modal');
        if (!modal) return;
        if (!DB.columns.length || !DB.rows[row]) return;
        var columns = DB.columns.slice();
        var pkColumns = columns.filter(function (col) { return !!col.is_pk; });
        var saveButton = modal.querySelector('.db-save-btn');
        var stale = document.getElementById('db-stale-banner');
        modal.removeAttribute('data-new');
        modal.setAttribute('data-row', row);
        modal.setAttribute('aria-busy', 'false');
        DB.rowEditSaving = false;
        DB.rowEditIndex = row;
        DB.rowEditTable = DB.currentTable;
        DB.rowEditColumns = columns;
        DB.rowEditToken = (DB.rowEditToken || 0) + 1;
        if (pkColumns.length !== 1) {
            var message = t('db-composite-key-unsupported', 'This table has a composite primary key. Rows are read-only because the editor cannot identify one row safely.');
            DB.rowEditSnapshot = null;
            var body = document.getElementById('db-row-edit-body');
            if (body) {
                body.innerHTML = '<div class="db-error" role="alert">' + DB.sanitize(message) + '</div>';
            }
            if (stale) {
                stale.hidden = false;
                stale.setAttribute('role', 'alert');
                stale.textContent = message;
            }
            if (saveButton) saveButton.disabled = true;
            modal.style.display = 'flex';
            var cancel = modal.querySelector('.db-cancel-btn');
            if (cancel) cancel.focus();
            return;
        }
        if (stale) {
            stale.hidden = true;
            stale.textContent = '';
        }
        if (saveButton) saveButton.disabled = false;
        DB.rowEditSnapshot = Object.assign({}, DB.rows[row]);
        renderEditor(row, DB.rowEditSnapshot, 'edit', columns);
        modal.style.display = 'flex';
        var first = modal.querySelector('input[data-edit-col]:not([readonly]):not([disabled])');
        if (first) first.focus();
    };

    function contextForChat() {
        if (!DB.chatContext) return t('db-context-none', 'No field selected');
        var col = column(DB.chatContext.column);
        if (!col) return t('db-context-none', 'No field selected');
        return t('db-context-line', 'Database field {table}.{column} · type {type} · {nullability}', {
            table: DB.currentTable,
            column: col.name,
            type: typeLabel(col),
            nullability: DB.isNullable(col.name) ? t('db-nullable', 'nullable') : t('db-not-null', 'not null')
        });
    }

    DBApp.explainField = function explainField(name) {
        var col = column(name);
        if (!col) return;
        DB.chatContext = { column: name };
        openChat(t('db-chat-field-q', 'Explain this field type and what values it accepts.'));
    };

    function chatConfig(question) {
        var config = {
            id: 'database',
            entity: { type: 'app', id: 'database', name: t('db-database', 'Database') },
            question: question || t('db-chat-field-q', 'Explain this field type and what values it accepts.'),
            recheck: function () {
                if (!DB.chatContext || !column(DB.chatContext.column)) {
                    return { allowed: false, message: t('db-select-field', 'Select a field first.') };
                }
                return { allowed: true };
            }
        };
        Object.defineProperty(config, 'context', { get: contextForChat });
        return config;
    }

    function openChat(question) {
        if (!window.GBEntityChat || !window.GBEntityChat.mount) return;
        DB.chatHandle = window.GBEntityChat.mount(chatConfig(question));
    }

    function mountChat() {
        if (!window.GBEntityChat || !window.GBEntityChat.mount) return;
        var host = document.getElementById('db-chat-mount');
        if (!host || host.__gbChatBound) return;
        host.__gbChatBound = true;
        host.innerHTML = '';
        var button = document.createElement('button');
        button.type = 'button';
        button.className = 'db-btn db-chat-btn';
        button.textContent = t('db-explain-type', 'Explain this field type');
        button.addEventListener('click', function () {
            var name = DB.chatContext ? DB.chatContext.column : (DB.activeCell ? DB.activeCell.col : null);
            if (name) DBApp.explainField(name);
            else openChat();
        });
        host.appendChild(button);
        DB.openChat = openChat;
    }

    if (document.readyState !== 'loading') mountChat();
    document.addEventListener('htmx:afterSwap', mountChat);
})();
