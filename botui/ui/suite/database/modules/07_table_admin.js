(function () {
    'use strict';

    var DB = window.DB;
    var DBApp = window.DBApp = window.DBApp || {};

    Object.assign(DBApp, {
        showNewTableModal: function () {
            var modal = document.getElementById('db-new-table-modal');
            if (modal) modal.style.display = 'flex';
        },

        hideNewTableModal: function () {
            var modal = document.getElementById('db-new-table-modal');
            if (modal) modal.style.display = 'none';
        },

        addColumnRow: function () {
            var container = document.getElementById('new-table-columns');
            if (!container) return;
            var row = document.createElement('div');
            row.className = 'db-column-row';
            var types = [
                ['db-type-varchar-255', 'VARCHAR(255)'],
                ['db-type-text', 'TEXT'],
                ['db-type-integer', 'INTEGER'],
                ['db-type-bigint', 'BIGINT'],
                ['db-type-decimal', 'DECIMAL'],
                ['db-type-boolean', 'BOOLEAN'],
                ['db-type-date', 'DATE'],
                ['db-type-timestamptz', 'TIMESTAMPTZ'],
                ['db-type-jsonb', 'JSONB']
            ];
            var html = '<input type="text" placeholder="' + DB.sanitize(DB.t('db-placeholder-column-name-example', 'column_name')) + '" data-gb-field="Column Name" class="db-input">'
                + '<select class="db-select" data-gb-field="Column Type">';
            types.forEach(function (item) {
                html += '<option value="' + item[1] + '">' + DB.sanitize(DB.t(item[0], item[1])) + '</option>';
            });
            html += '</select>'
                + '<label class="db-checkbox"><input type="checkbox"> PK</label>'
                + '<label class="db-checkbox"><input type="checkbox" checked> ' + DB.sanitize(DB.t('db-not-null', 'NOT NULL')) + '</label>'
                + '<button class="db-btn-icon" onclick="this.closest(\'.db-column-row\').remove()">&#10005;</button>';
            row.innerHTML = html;
            container.appendChild(row);
        },

        createTable: async function () {
            var nameInput = document.getElementById('new-table-name');
            var name = nameInput ? nameInput.value.trim() : '';
            if (!name) return;
            var colRows = document.querySelectorAll('#new-table-columns .db-column-row');
            var cols = [];
            colRows.forEach(function (row) {
                var inputs = row.querySelectorAll('input');
                var sel = row.querySelector('select');
                var colName = inputs[0].value.trim();
                var colType = sel ? sel.value : '';
                var pk = inputs[1] && inputs[1].checked;
                var nn = inputs[2] && inputs[2].checked;
                if (colName) cols.push({ name: colName, data_type: colType, primary_key: pk, not_null: nn, nullable: !nn });
            });
            if (!cols.length) return;
            try {
                await DB.fetchJson(DB.API + '/table', {
                    method: 'POST',
                    headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ name: name, columns: cols })
                });
                DBApp.hideNewTableModal();
                DB.loadSchema();
            } catch (e) {
                var forbidden = e.status === 401 || e.status === 403;
                DB.toast(forbidden
                    ? DB.t('db-readonly-hint', 'Reads run in a read-only transaction. Row edits, imports and schema changes require an administrator.')
                    : DB.t('db-error-create-table', 'Error creating table: {error}', { error: e.message }));
            }
        }
    });
})();
