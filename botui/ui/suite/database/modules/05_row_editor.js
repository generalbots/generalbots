(function () {
    "use strict";

    var DB = window.DB;
    var DBApp = window.DBApp;

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function column(name) {
        for (var i = 0; i < DB.columns.length; i++) {
            if (DB.columns[i].name === name) return DB.columns[i];
        }
        return null;
    }

    function isGenerated(col) {
        var type = String(col.data_type || '');
        return !!(col.generated || col.is_generated || /identity|serial/i.test(type));
    }

    function isBool(col) {
        return String(col.data_type || '').toLowerCase().indexOf('bool') !== -1;
    }

    function isNumeric(col) {
        return DB.isNumericType(col.name);
    }

    function rawText(value) {
        if (value === null || value === undefined) return '';
        if (typeof value === 'object') return JSON.stringify(value);
        return String(value);
    }

    function typeLabel(col) {
        var type = String(col.data_type || 'unknown');
        return type.indexOf('(') === -1 ? type : type.slice(0, type.indexOf('('));
    }

    function buildRow(col, value, snapshot, index) {
        var generated = isGenerated(col);
        var pk = DB.isPK(col.name);
        var readOnly = pk || generated;
        var before = snapshot ? snapshot[col.name] : undefined;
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
            input.value = rawText(DB.rows[index] ? DB.rows[index][col.name] : value);
            input.readOnly = true;
            input.setAttribute('aria-readonly', 'true');
        } else if (isBool(col)) {
            input = document.createElement('input');
            input.type = 'checkbox';
            input.className = 'db-bool-input';
            input.checked = !!(DB.rows[index] ? DB.rows[index][col.name] : value);
        } else if (String(col.data_type || '').toLowerCase().indexOf('json') !== -1) {
            input = document.createElement('textarea');
            input.className = 'db-input db-diff-textarea';
            input.rows = 2;
            input.value = rawText(DB.rows[index] ? DB.rows[index][col.name] : value);
        } else {
            input = document.createElement('input');
            input.type = 'text';
            input.inputMode = isNumeric(col) ? 'decimal' : 'text';
            input.className = 'db-input';
            input.value = rawText(DB.rows[index] ? DB.rows[index][col.name] : value);
            if (isNumeric(col)) input.setAttribute('data-numeric', '1');
        }
        input.setAttribute('data-edit-col', col.name);
        input.setAttribute('aria-label', col.name);
        editor.appendChild(input);

        var nullToggle = document.createElement('label');
        nullToggle.className = 'db-null-toggle';
        var nullInput = document.createElement('input');
        nullInput.type = 'checkbox';
        nullInput.setAttribute('data-null-col', col.name);
        nullInput.disabled = readOnly || !DB.isNullable(col.name) || isBool(col);
        var current = DB.rows[index] ? DB.rows[index][col.name] : value;
        nullInput.checked = !readOnly && current === null;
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

    function renderEditor(index, snapshot, mode) {
        var body = document.getElementById('db-row-edit-body');
        if (!body) return;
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
        DB.columns.forEach(function (col) {
            var value = DB.rows[index] ? DB.rows[index][col.name] : null;
            grid.appendChild(buildRow(col, value, snapshot, index));
        });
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

    DBApp.openRowEditor = function openRowEditor(row) {
        var modal = document.getElementById('db-cell-edit-modal');
        if (!modal) return;
        if (!DB.columns.length || !DB.rows[row]) return;
        modal.removeAttribute('data-new');
        modal.setAttribute('data-row', row);
        DB.rowEditIndex = row;
        DB.rowEditSnapshot = Object.assign({}, DB.rows[row]);
        renderEditor(row, DB.rowEditSnapshot, 'edit');
        modal.style.display = 'flex';
        var first = modal.querySelector('input[data-edit-col]:not([readonly]):not([disabled])');
        if (first) first.focus();
    };

    DBApp.hideCellEdit = function hideCellEdit() {
        var modal = document.getElementById('db-cell-edit-modal');
        if (modal) modal.style.display = 'none';
        DB.rowEditSnapshot = null;
        DB.rowEditIndex = null;
    };

    function readValue(col, rowEl) {
        var input = rowEl.querySelector('[data-edit-col="' + CSS.escape(col.name) + '"]');
        var nullInput = rowEl.querySelector('[data-null-col="' + CSS.escape(col.name) + '"]');
        if (!input) return { changed: false };
        if (nullInput && nullInput.checked) return { value: null };
        if (input.type === 'checkbox') return { value: !!input.checked };
        var text = input.value;
        if (isNumeric(col)) return { value: text };
        return { value: text };
    }

    function sameValue(a, b) {
        if (a === null || a === undefined) return b === null || b === undefined;
        if (b === null || b === undefined) return false;
        return String(a) === String(b);
    }

    async function fetchCurrentRow(pkValue) {
        if (!DB.pkColumn) return null;
        var url = DB.API + '/table/' + encodeURIComponent(DB.currentTable) + '/data?page=1&page_size=1'
            + '&filter_col=' + encodeURIComponent(DB.pkColumn)
            + '&filter_op=eq&filter_val=' + encodeURIComponent(pkValue);
        var data = await DB.fetchJson(url);
        return (data && data.rows && data.rows[0]) || null;
    }

    function applyPending(pending) {
        var modal = document.getElementById('db-cell-edit-modal');
        if (!modal) return;
        pending.forEach(function (item) {
            var rowEl = modal.querySelector('[data-col="' + CSS.escape(item.col.name) + '"].db-diff-row');
            if (!rowEl) return;
            var input = rowEl.querySelector('[data-edit-col="' + CSS.escape(item.col.name) + '"]');
            var nullInput = rowEl.querySelector('[data-null-col="' + CSS.escape(item.col.name) + '"]');
            if (!input) return;
            if (item.value === null) {
                if (nullInput) nullInput.checked = true;
                if (input.type !== 'checkbox') { input.disabled = true; input.value = ''; }
            } else if (input.type === 'checkbox') {
                input.checked = !!item.value;
            } else {
                input.disabled = false;
                input.value = item.value == null ? '' : String(item.value);
            }
        });
    }

    DBApp.saveRowEdit = async function saveRowEdit() {
        var modal = document.getElementById('db-cell-edit-modal');
        if (!modal || !DB.rowEditSnapshot) return;
        var index = DB.rowEditIndex;
        var snapshot = DB.rowEditSnapshot;
        var pkValue = snapshot[DB.pkColumn];
        var pending = [];
        DB.columns.forEach(function (col) {
            if (DB.isPK(col.name) || isGenerated(col)) return;
            var rowEl = modal.querySelector('[data-col="' + CSS.escape(col.name) + '"].db-diff-row');
            if (!rowEl) return;
            var next = readValue(col, rowEl);
            if (!sameValue(next.value, snapshot[col.name])) pending.push({ col: col, value: next.value });
        });
        if (!pending.length) {
            DBApp.hideCellEdit();
            return;
        }
        try {
            var current = pkValue == null ? null : await fetchCurrentRow(pkValue);
            if (current) {
                var stale = pending.some(function (item) {
                    return !sameValue(current[item.col.name], snapshot[item.col.name]);
                });
                if (stale) {
                    DB.rowEditSnapshot = Object.assign({}, current);
                    renderEditor(index, current, 'edit');
                    applyPending(pending);
                    var banner = document.getElementById('db-stale-banner');
                    if (banner) {
                        banner.hidden = false;
                        banner.setAttribute('role', 'alert');
                        banner.textContent = t('db-stale-row', 'This row changed since you opened it. The current values are shown in Before; your edits were kept for review.');
                    }
                    return;
                }
            }
            for (var i = 0; i < pending.length; i++) {
                await DB.fetchJson(DB.API + '/table/' + encodeURIComponent(DB.currentTable) + '/row/' + encodeURIComponent(pkValue), {
                    method: 'PUT',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ column: pending[i].col.name, value: pending[i].value })
                });
            }
            DBApp.hideCellEdit();
            DB.loadTableData(DB.currentTable);
        } catch (e) {
            var msg = t('db-save-failed', 'Could not save the row:') + ' ' + e.message;
            if (window.GBToasts && window.GBToasts.show) window.GBToasts.show('Database', msg, 'error');
            else if (window.GBModal && window.GBModal.alert) window.GBModal.alert(msg, 'Database');
        }
    };

    function contextForChat() {
        if (!DB.chatContext) return null;
        var col = column(DB.chatContext.column);
        if (!col) return null;
        return {
            label: DB.currentTable + '.' + col.name,
            detail: 'type: ' + typeLabel(col) + ' · ' + (DB.isNullable(col.name) ? t('db-nullable', 'nullable') : t('db-not-null', 'not null'))
        };
    }

    DBApp.explainField = function explainField(name) {
        var col = column(name);
        if (!col) return;
        DB.chatContext = { column: name };
        var host = document.getElementById('db-chat-mount');
        var api = host && host.__gbEntityChat;
        if (api) api.open();
    };

    function mountChat() {
        if (!window.GBEntityChat) return;
        var host = document.getElementById('db-chat-mount');
        if (!host || host.__gbEntityChat) return;
        window.GBEntityChat.mount({
            appId: 'database',
            root: host,
            getContext: function () {
                if (!DB.chatContext && DB.activeCell) {
                    DB.chatContext = { column: DB.activeCell.col };
                }
                return contextForChat();
            },
            resolve: function (ctx) {
                if (!ctx) return null;
                var name = ctx.label.split('.').pop();
                return column(name) ? ctx : null;
            },
            suggestions: [
                {
                    label: t('db-explain-type', 'Explain this field type'),
                    onSelect: function (api) {
                        var ctx = contextForChat();
                        if (!ctx) {
                            api.showPreview({ message: t('db-select-field', 'Select a field first.') });
                            return;
                        }
                        api.setContext(ctx);
                        api.showPreview({ message: t('db-explain-type-hint', 'Only the table, column and type are shared. Queries, row contents and keys are never sent.') });
                    }
                }
            ]
        });
    }

    if (document.readyState !== 'loading') mountChat();
    document.addEventListener('htmx:afterSwap', mountChat);
})();
