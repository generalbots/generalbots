(function () {
    "use strict";

    var DB = window.DB;
    var DBApp = window.DBApp;
    var V = DB.rowEditValues;

    function t(key, fallback, params) {
        return window.gbT ? window.gbT(key, fallback, params) : fallback;
    }

    function modalEl() {
        return document.getElementById('db-cell-edit-modal');
    }

    function rowElement(modal, colName) {
        return modal.querySelector('[data-col="' + CSS.escape(colName) + '"].db-diff-row');
    }

    function notify(message) {
        if (window.GBToasts && window.GBToasts.show) {
            window.GBToasts.show('Database', message, 'error');
        } else if (window.GBModal && window.GBModal.alert) {
            window.GBModal.alert(message, 'Database');
        }
    }

    function collectPending(modal, snapshot) {
        var pending = [];
        DB.columns.forEach(function (col) {
            if (DB.isPK(col.name) || V.isGenerated(col)) return;
            var rowEl = rowElement(modal, col.name);
            if (!rowEl) return;
            var next = V.readValue(col, rowEl);
            if (next.error) {
                pending.push({ col: col, value: next.value, error: next.error });
                return;
            }
            if (!V.sameValue(col, next.value, snapshot[col.name])) {
                pending.push({ col: col, value: next.value, error: null });
            }
        });
        return pending;
    }

    function clearFieldMarks(modal) {
        modal.querySelectorAll('.db-diff-row').forEach(function (rowEl) {
            rowEl.removeAttribute('data-invalid');
            var input = rowEl.querySelector('[data-edit-col]');
            if (!input) return;
            input.removeAttribute('aria-invalid');
            input.removeAttribute('title');
        });
    }

    function showErrors(modal, items) {
        clearFieldMarks(modal);
        var box = document.getElementById('db-diff-errors');
        var messages = [];
        items.forEach(function (item) {
            if (!item.error) return;
            messages.push(item.error);
            var rowEl = rowElement(modal, item.col.name);
            if (!rowEl) return;
            rowEl.setAttribute('data-invalid', '1');
            var input = rowEl.querySelector('[data-edit-col]');
            if (input) {
                input.setAttribute('aria-invalid', 'true');
                input.setAttribute('title', item.error);
            }
        });
        if (box) {
            box.textContent = messages.join(' ');
            box.hidden = messages.length === 0;
        }
        var first = modal.querySelector('.db-diff-row[data-invalid="1"] [data-edit-col]');
        if (first) first.focus();
    }

    function setSaving(modal, saving) {
        DB.rowEditSaving = saving;
        modal.setAttribute('aria-busy', saving ? 'true' : 'false');
        var save = modal.querySelector('.db-save-btn');
        if (save) save.disabled = saving;
    }

    function closeNow(modal) {
        modal.style.display = 'none';
        modal.removeAttribute('data-new');
        modal.removeAttribute('aria-busy');
        DB.rowEditSnapshot = null;
        DB.rowEditIndex = null;
        DB.rowEditSaving = false;
    }

    DBApp.hideCellEdit = function hideCellEdit(force) {
        var modal = modalEl();
        if (!modal || DB.rowEditSaving) return;
        if (!force && modal.style.display !== 'none' && DB.rowEditSnapshot) {
            var changed = collectPending(modal, DB.rowEditSnapshot);
            if (changed.length) {
                var discard = function () { closeNow(modal); };
                var question = t('db-discard-changes', 'Discard the unsaved changes to this row?');
                if (window.GBModal && window.GBModal.confirm) {
                    window.GBModal.confirm(
                        question,
                        t('db-discard-title', 'Unsaved changes'),
                        discard
                    );
                    return;
                }
                if (typeof window.confirm === 'function' && window.confirm(question)) {
                    discard();
                }
                return;
            }
        }
        closeNow(modal);
    };

    async function fetchCurrentRow(pkValue) {
        if (!DB.pkColumn) return null;
        var url = DB.API + '/table/' + encodeURIComponent(DB.currentTable) + '/data?page=1&page_size=1'
            + '&filter_col=' + encodeURIComponent(DB.pkColumn)
            + '&filter_op=eq&filter_val=' + encodeURIComponent(pkValue);
        var data = await DB.fetchJson(url);
        return (data && data.rows && data.rows[0]) || null;
    }

    function applyPending(modal, pending) {
        pending.forEach(function (item) {
            var rowEl = rowElement(modal, item.col.name);
            if (!rowEl) return;
            var input = rowEl.querySelector('[data-edit-col="' + CSS.escape(item.col.name) + '"]');
            var nullInput = rowEl.querySelector('[data-null-col="' + CSS.escape(item.col.name) + '"]');
            if (!input) return;
            if (item.value === null) {
                if (nullInput) nullInput.checked = true;
                if (input.type !== 'checkbox') {
                    input.disabled = true;
                    input.value = '';
                }
            } else if (input.type === 'checkbox') {
                input.checked = V.toBool(item.value);
            } else {
                input.disabled = false;
                input.value = V.toText(item.value);
            }
        });
    }

    DBApp.saveRowEdit = async function saveRowEdit() {
        var modal = modalEl();
        if (!modal || !DB.rowEditSnapshot || DB.rowEditSaving) return;
        var index = DB.rowEditIndex;
        var snapshot = DB.rowEditSnapshot;
        var pkValue = snapshot[DB.pkColumn];
        if (pkValue == null && DB.rows[index]) pkValue = DB.rows[index][DB.pkColumn];
        if (!DB.pkColumn || pkValue == null) {
            notify(t('db-row-missing', 'This row no longer exists. Refresh the table and try again.'));
            return;
        }

        var pending = collectPending(modal, snapshot);
        if (pending.some(function (item) { return !!item.error; })) {
            showErrors(modal, pending);
            return;
        }
        showErrors(modal, []);
        if (!pending.length) {
            DBApp.hideCellEdit(true);
            return;
        }

        setSaving(modal, true);
        try {
            var current = await fetchCurrentRow(pkValue);
            if (!current) {
                throw new Error(t('db-row-missing', 'This row no longer exists. Refresh the table and try again.'));
            }
            var stale = pending.some(function (item) {
                return !V.sameValue(item.col, current[item.col.name], snapshot[item.col.name]);
            });
            if (stale) {
                DB.rowEditSnapshot = Object.assign({}, current);
                DB.renderRowEditor(index, current, 'edit');
                applyPending(modal, pending);
                var banner = document.getElementById('db-stale-banner');
                if (banner) {
                    banner.hidden = false;
                    banner.setAttribute('role', 'alert');
                    banner.textContent = t('db-stale-row', 'This row changed since you opened it. The current values are shown in Before; your edits were kept for review.');
                }
                return;
            }

            var data = {};
            pending.forEach(function (item) { data[item.col.name] = item.value; });
            await DB.fetchJson(DB.API + '/table/' + encodeURIComponent(DB.currentTable) + '/row', {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ pk_value: String(pkValue), data: data })
            });
            closeNow(modal);
            DB.loadTableData(DB.currentTable);
        } catch (e) {
            notify(t('db-save-failed', 'Could not save the row:') + ' ' + e.message);
        } finally {
            if (DB.rowEditSnapshot) setSaving(modal, false);
        }
    };

    document.addEventListener('keydown', function (e) {
        var modal = modalEl();
        if (!modal || modal.style.display === 'none') return;
        if (e.key === 'Escape') {
            e.preventDefault();
            DBApp.hideCellEdit();
        } else if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
            e.preventDefault();
            DBApp.saveRowEdit();
        }
    });
})();
