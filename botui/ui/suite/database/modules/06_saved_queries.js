(function () {
    'use strict';

    var DB = window.DB;
    var DBApp = window.DBApp = window.DBApp || {};

    function statusEl(id, message, isError) {
        var el = document.getElementById(id);
        if (!el) return;
        el.textContent = message || '';
        el.className = isError ? 'db-status db-error' : 'db-status';
    }

    function selectedSavedQuery() {
        var select = document.getElementById('db-saved-query-select');
        if (!select || !select.value) return null;
        for (var i = 0; i < DB.savedQueries.length; i++) {
            if (String(DB.savedQueries[i].id) === select.value) return DB.savedQueries[i];
        }
        return null;
    }

    function renderSavedQueries() {
        var select = document.getElementById('db-saved-query-select');
        if (!select) return;
        select.replaceChildren();
        if (!DB.savedQueries.length) {
            var empty = document.createElement('option');
            empty.value = '';
            empty.textContent = DB.t('db-saved-empty', 'No saved queries yet.');
            select.appendChild(empty);
            return;
        }
        var placeholder = document.createElement('option');
        placeholder.value = '';
        placeholder.textContent = DB.t('db-saved-select', 'Select a saved query');
        select.appendChild(placeholder);
        DB.savedQueries.forEach(function (query) {
            var option = document.createElement('option');
            option.value = String(query.id);
            option.textContent = query.name;
            select.appendChild(option);
        });
    }

    DBApp.loadSavedQueries = async function () {
        try {
            var data = await DB.fetchJson(DB.API + '/saved-queries');
            DB.savedQueries = data.queries || [];
            renderSavedQueries();
            statusEl('db-saved-query-status', '');
        } catch (e) {
            statusEl('db-saved-query-status', DB.t('db-saved-load-failed', 'Could not load saved queries: {error}', { error: e.message }), true);
        }
    };

    DBApp.saveCurrentQuery = async function () {
        var nameInput = document.getElementById('db-save-query-name');
        var sqlInput = document.getElementById('db-sql-input');
        var name = nameInput ? nameInput.value.trim() : '';
        var queryText = sqlInput ? sqlInput.value.trim() : '';
        if (!name) {
            statusEl('db-saved-query-status', DB.t('db-query-name-required', 'Enter a name for the saved query.'), true);
            if (nameInput) nameInput.focus();
            return;
        }
        if (!queryText) {
            statusEl('db-saved-query-status', DB.t('db-empty-query', 'Execute a query to see results'), true);
            return;
        }
        try {
            await DB.fetchJson(DB.API + '/saved-queries', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ name: name, query_text: queryText, is_shared: true })
            });
            if (nameInput) nameInput.value = '';
            await DBApp.loadSavedQueries();
            statusEl('db-saved-query-status', DB.t('db-saved-created', 'Saved query "{name}".', { name: name }));
        } catch (e) {
            var forbidden = e.status === 401 || e.status === 403;
            var message = forbidden
                ? DB.t('db-saved-readonly-hint', 'Saved queries are read-only SQL; edits and imports require an administrator.')
                : DB.t('db-saved-save-failed', 'Could not save query: {error}', { error: e.message });
            statusEl('db-saved-query-status', message, true);
        }
    };

    DBApp.runSelectedSavedQuery = function () {
        var query = selectedSavedQuery();
        if (!query) {
            statusEl('db-saved-query-status', DB.t('db-select-query-first', 'Select a saved query first.'), true);
            return;
        }
        var sqlInput = document.getElementById('db-sql-input');
        if (sqlInput) sqlInput.value = query.query_text;
        statusEl('db-saved-query-status', '');
        DBApp.executeQuery();
    };

    DBApp.deleteSelectedSavedQuery = async function () {
        var query = selectedSavedQuery();
        if (!query) {
            statusEl('db-saved-query-status', DB.t('db-select-query-first', 'Select a saved query first.'), true);
            return;
        }
        var doDelete = async function () {
            try {
                await DB.fetchJson(DB.API + '/saved-queries/' + encodeURIComponent(query.id), { method: 'DELETE' });
                await DBApp.loadSavedQueries();
                statusEl('db-saved-query-status', DB.t('db-saved-deleted', 'Saved query deleted.'));
            } catch (e) {
                var forbidden = e.status === 401 || e.status === 403;
                var message = forbidden
                    ? DB.t('db-saved-readonly-hint', 'Saved queries are read-only SQL; edits and imports require an administrator.')
                    : DB.t('db-saved-delete-failed', 'Could not delete saved query: {error}', { error: e.message });
                statusEl('db-saved-query-status', message, true);
            }
        };
        var question = DB.t('db-saved-delete-confirm', 'Delete the saved query "{name}"?', { name: query.name });
        if (window.GBModal && window.GBModal.confirm) {
            window.GBModal.confirm(question, DB.t('db-confirm-title', 'Confirm'), doDelete);
        } else {
            doDelete();
        }
    };

    DBApp.loadQueryHistory = async function () {
        var host = document.getElementById('db-sql-history');
        if (!host) return;
        try {
            var data = await DB.fetchJson(DB.API + '/query-history');
            DB.queryHistory = data.history || [];
            host.replaceChildren();
            var label = document.createElement('div');
            label.className = 'db-history-label';
            label.textContent = DB.t('db-history-label', 'Recent queries');
            host.appendChild(label);
            if (!DB.queryHistory.length) {
                var empty = document.createElement('div');
                empty.className = 'db-history-empty';
                empty.textContent = DB.t('db-history-empty', 'No recent queries.');
                host.appendChild(empty);
                return;
            }
            var list = document.createElement('ul');
            list.className = 'db-history-list';
            DB.queryHistory.forEach(function (entry) {
                var item = document.createElement('li');
                var meta = DB.t('db-history-meta', '{rows} rows · {duration} ms', {
                    rows: entry.row_count == null ? 0 : entry.row_count,
                    duration: entry.duration_ms == null ? 0 : entry.duration_ms
                });
                item.textContent = entry.executed_at + ' · ' + meta + ' · ' + entry.query_text;
                list.appendChild(item);
            });
            host.appendChild(list);
        } catch (e) {
            host.replaceChildren();
            var failed = document.createElement('div');
            failed.className = 'db-error';
            failed.setAttribute('role', 'alert');
            failed.textContent = e.status === 401 || e.status === 403
                ? DB.t('db-readonly-hint', 'Reads run in a read-only transaction. Row edits, imports and schema changes require an administrator.')
                : DB.t('db-history-failed', 'Could not load recent queries: {error}', { error: e.message });
            host.appendChild(failed);
        }
    };

    DBApp.loadDatabaseFixture = async function () {
        if (DB.fixtureLoading) return;
        DB.fixtureLoading = true;
        var button = document.getElementById('db-fixture-btn');
        if (button) button.disabled = true;
        statusEl('db-fixture-status', DB.t('db-fixture-loading', 'Loading sample data...'));
        try {
            await DB.fetchJson(DB.API + '/fixture', { method: 'POST' });
            statusEl('db-fixture-status', DB.t('db-fixture-ready', 'Sample database data is ready.'));
            await DB.loadSchema();
            if (DB.currentTable) await DB.loadTableData(DB.currentTable);
            await DBApp.loadSavedQueries();
            await DBApp.loadQueryHistory();
        } catch (e) {
            var forbidden = e.status === 401 || e.status === 403;
            statusEl('db-fixture-status', forbidden
                ? DB.t('db-fixture-forbidden', 'Administrator access is required to load the sample data.')
                : DB.t('db-fixture-failed', 'Could not load sample data: {error}', { error: e.message }), true);
        } finally {
            DB.fixtureLoading = false;
            if (button) button.disabled = false;
        }
    };
})();
