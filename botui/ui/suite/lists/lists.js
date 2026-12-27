(function() {
'use strict';
if (window.GBAppLifecycle) GBAppLifecycle.begin("lists");
function escapeHtml(str) {
    if (str == null) return '';
    if (window.GBShared && window.GBShared.html && window.GBShared.html.escape) return window.GBShared.html.escape(str);
    return String(str).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;').replace(/'/g,'&#39;');
}
function t(key, fallback, params) {
    let text = typeof window.gbT === 'function' ? window.gbT(key, fallback) : (fallback === undefined ? key : fallback);
    if (params) Object.keys(params).forEach(function(name) { text = String(text).split('{' + name + '}').join(String(params[name])); });
    return text;
}
function toast(message, kind) {
    if (message && window.GBToasts && typeof window.GBToasts.show === 'function') window.GBToasts.show('Lists', message, kind || 'success');
}
function csvCell(v) {
    var s = String(v == null ? '' : v);
    if (/^[=+\-@\t\r]/.test(s)) s = "'" + s;
    return '"' + s.replace(/"/g, '""') + '"';
}
function parseCsvLine(line) {
    const cells = []; let value = '', quoted = false;
    for (let i = 0; i < line.length; i += 1) {
        const ch = line[i];
        if (ch === '"') { if (quoted && line[i + 1] === '"') { value += '"'; i += 1; } else quoted = !quoted; }
        else if (ch === ',' && !quoted) { cells.push(value.trim()); value = ''; }
        else value += ch;
    }
    cells.push(value.trim());
    return cells;
}
async function readResponse(resp) {
    let raw = ''; try { if (resp && typeof resp.text === 'function') raw = await resp.text(); } catch (e) { void e; }
    let body = null; if (raw) { try { body = JSON.parse(raw); } catch (e) { body = null; } }
    return { raw: raw, body: body };
}
function responseError(resp, raw, body, fallback) {
    if (body && typeof body === 'object') return String(body.message || body.error || body.code || fallback);
    const text = String(raw || '').trim();
    if (text && text.charAt(0) !== '<' && text.length <= 300) return text;
    return resp && resp.status ? fallback + ' (' + resp.status + ')' : fallback;
}
let allLists = [], currentFilter = 'all', currentSearch = '', selectedListId = null;
let listModalOpener = null, deleteConfirmHandler = null, importBusy = false;

function selectedList() {
    return selectedListId ? allLists.find(function(l) { return String(l.id) === String(selectedListId); }) || null : null;
}
function syncCardSelection() {
    const grid = document.getElementById('listsList');
    if (!grid) return;
    grid.querySelectorAll('.list-card').forEach(function(card) {
        const on = !!selectedListId && card.getAttribute('data-id') === String(selectedListId);
        card.classList.toggle('is-selected', on);
        card.setAttribute('aria-pressed', on ? 'true' : 'false');
    });
}
function renderListDetail() {
    if (window.GBListsDetail && typeof window.GBListsDetail.render === 'function') {
        window.GBListsDetail.render(selectedList(), {
            t: t, escapeHtml: escapeHtml, edit: showListModal,
            members: function(id) { if (typeof window.showMembersModal === 'function') window.showMembersModal(id); },
            exportList: exportSingleList, remove: showDeleteModal
        });
    }
}
function selectList(listId) {
    const list = allLists.find(function(l) { return String(l.id) === String(listId); });
    selectedListId = list ? String(list.id) : null;
    syncCardSelection();
    renderListDetail();
    const panel = document.getElementById('lists-detail');
    if (panel && !panel.hidden && typeof panel.scrollIntoView === 'function') {
        try { panel.scrollIntoView({ block: 'nearest' }); } catch (e) { void e; }
    }
}
function setFormStatus(message, kind) {
    const status = document.getElementById('list-form-status');
    if (status) { status.textContent = message || ''; status.className = 'lists-form-status' + (kind ? ' is-' + kind : ''); }
}
function setDeleteStatus(message, kind) {
    const status = document.getElementById('delete-modal-status');
    if (status) { status.textContent = message || ''; status.className = 'lists-form-status' + (kind ? ' is-' + kind : ''); }
}
function syncQueryGroup() {
    const select = document.getElementById('list-form-type');
    const group = document.getElementById('query-group');
    if (group) group.style.display = select && select.value === 'dynamic' ? 'block' : 'none';
}
function updateSegmentSummary() {
    const summary = document.getElementById('lists-segment-summary');
    if (!summary) return;
    const hidden = document.getElementById('list-form-segment-json');
    const ns = window.GBSegments;
    if (ns && typeof ns.renderSummary === 'function') ns.renderSummary(hidden ? hidden.value : '');
    else if (!hidden || !hidden.value) summary.textContent = t('segments-summary-empty', 'No structured segment yet.');
}
function showListModal(listId) {
    const modal = document.getElementById('list-modal');
    if (!modal) return;
    const title = document.getElementById('list-modal-title');
    const submit = document.getElementById('list-form-submit');
    const nameInput = document.getElementById('list-form-name');
    const typeSelect = document.getElementById('list-form-type');
    const queryInput = document.getElementById('list-form-query');
    const segInput = document.getElementById('list-form-segment-json');
    listModalOpener = document.activeElement;
    if (listId) {
        if (title) title.textContent = t('lists-edit-title', 'Edit List');
        if (submit) submit.textContent = t('lists-save-changes', 'Save Changes');
        const list = allLists.find(function(l) { return String(l.id) === String(listId); });
        if (list) {
            document.getElementById('list-form-id').value = list.id || listId;
            if (nameInput) nameInput.value = list.name || '';
            if (typeSelect) typeSelect.value = list.list_type || 'static';
            if (queryInput) queryInput.value = list.query_text || '';
            if (segInput) segInput.value = list.criteria ? JSON.stringify(list.criteria) : '';
            selectedListId = String(list.id);
            syncCardSelection();
            renderListDetail();
        }
    } else {
        if (title) title.textContent = t('lists-create-title', 'Create List');
        if (submit) submit.textContent = t('lists-create-submit', 'Create List');
        const form = document.getElementById('list-form');
        if (form && typeof form.reset === 'function') form.reset();
        document.getElementById('list-form-id').value = '';
        if (segInput) segInput.value = '';
    }
    syncQueryGroup();
    updateSegmentSummary();
    setFormStatus('', '');
    if (submit) submit.disabled = false;
    modal.style.display = 'flex';
    if (nameInput && typeof nameInput.focus === 'function') nameInput.focus();
}
function hideListModal() {
    const modal = document.getElementById('list-modal');
    if (modal) modal.style.display = 'none';
    setFormStatus('', '');
    const target = listModalOpener;
    listModalOpener = null;
    if (target && typeof target.focus === 'function') { try { target.focus(); } catch (e) { void e; } }
}
function showMembersModal(listId) {
    if (window.GBListsMembers && typeof window.GBListsMembers.open === 'function') return window.GBListsMembers.open(listId);
}
function hideMembersModal() {
    if (window.GBListsMembers && typeof window.GBListsMembers.close === 'function') return window.GBListsMembers.close();
}
function loadMembers(listId) {
    if (window.GBListsMembers && typeof window.GBListsMembers.load === 'function') return window.GBListsMembers.load(listId);
    return Promise.resolve();
}
function addMemberToList() {
    return window.GBListsMembers && typeof window.GBListsMembers.add === 'function' ? window.GBListsMembers.add() : Promise.resolve();
}
function showDeleteModal(listId) {
    const list = allLists.find(function(l) { return String(l.id) === String(listId); });
    const nameEl = document.getElementById('delete-list-name');
    if (nameEl) nameEl.textContent = list ? list.name : '';
    setDeleteStatus('', '');
    const btn = document.getElementById('btn-confirm-delete');
    if (btn) {
        btn.disabled = false;
        if (deleteConfirmHandler && typeof btn.removeEventListener === 'function') btn.removeEventListener('click', deleteConfirmHandler);
        deleteConfirmHandler = function() { deleteList(listId); };
        if (typeof btn.addEventListener === 'function') btn.addEventListener('click', deleteConfirmHandler);
        else btn.onclick = deleteConfirmHandler;
    }
    const modal = document.getElementById('delete-modal');
    if (modal) modal.style.display = 'flex';
}
function hideDeleteModal() {
    const modal = document.getElementById('delete-modal');
    if (modal) modal.style.display = 'none'; setDeleteStatus('', '');
}
function showImportModal() {
    const sel = document.getElementById('import-target-list');
    if (sel) {
        sel.innerHTML = allLists.map(function(l) {
            return '<option value="' + escapeHtml(String(l.id || '')) + '">' + escapeHtml(l.name || '') + '</option>';
        }).join('');
        if (selectedListId) sel.value = String(selectedListId);
    }
    const preview = document.getElementById('import-preview');
    if (preview) preview.innerHTML = '';
    const modal = document.getElementById('import-modal');
    if (modal) modal.style.display = 'flex';
}
function hideImportModal() {
    const modal = document.getElementById('import-modal');
    if (modal) modal.style.display = 'none';
}
function filterLists(view, btn) {
    currentFilter = view;
    document.querySelectorAll('.xrm-tab').forEach(function(tab) { tab.classList.remove('active'); });
    if (btn) btn.classList.add('active'); renderLists();
}
function searchLists(q) { currentSearch = String(q || '').toLowerCase(); renderLists(); }
function renderLists(searchQuery) {
    searchQuery = searchQuery == null ? currentSearch : searchQuery;
    window.allLists = allLists;
    const grid = document.getElementById('listsList');
    if (!grid) return;
    let filtered = allLists;
    if (currentFilter !== 'all') filtered = filtered.filter(function(l) { return l.list_type === currentFilter; });
    if (searchQuery) filtered = filtered.filter(function(l) { return String(l.name || '').toLowerCase().includes(searchQuery); });
    if (filtered.length === 0) {
        grid.innerHTML = '<div style="grid-column:1/-1;padding:40px;text-align:center;color:var(--text-secondary)">' + escapeHtml(t('lists-search-empty', 'No lists match this filter.')) + '</div>';
        renderListDetail();
        return;
    }
    grid.innerHTML = filtered.map(function(list) {
        const id = String(list.id || '');
        const name = list.name || t('lists-unnamed', 'Unnamed');
        const type = list.list_type || 'static';
        const on = !!selectedListId && selectedListId === id;
        return '<div class="list-card' + (on ? ' is-selected' : '') + '" data-action="open" data-id="' + escapeHtml(id)
            + '" role="button" tabindex="0" aria-pressed="' + (on ? 'true' : 'false') + '" aria-controls="lists-detail" aria-label="'
            + escapeHtml(name) + '"><div class="list-card-header"><h3 class="list-card-title">' + escapeHtml(name)
            + '</h3><span class="list-type ' + escapeHtml(type) + '">' + escapeHtml(type === 'dynamic' ? t('lists-dynamic', 'Dynamic') : t('lists-static', 'Static')) + '</span></div>'
            + '<div class="list-stats"><div class="list-stat"><span class="list-stat-value">'
            + escapeHtml(String(list.member_count || 0)) + '</span><span class="list-stat-label">' + escapeHtml(t('lists-members-title', 'Members')) + '</span></div></div>'
            + '<div class="list-card-actions" data-stop="1">'
            + '<button type="button" data-action="edit" data-id="' + escapeHtml(id) + '">' + escapeHtml(t('action-edit', 'Edit')) + '</button>'
            + '<button type="button" data-action="export" data-id="' + escapeHtml(id) + '">' + escapeHtml(t('action-export', 'Export')) + '</button>'
            + '<button type="button" class="danger" data-action="delete" data-id="' + escapeHtml(id) + '">' + escapeHtml(t('action-delete', 'Delete')) + '</button>'
            + '</div></div>';
    }).join('');
    grid.querySelectorAll('[data-action="open"]').forEach(function(card) {
        const openCard = function() { selectList(card.getAttribute('data-id')); };
        card.addEventListener('click', openCard);
        card.addEventListener('keydown', function(event) {
            if (event.target !== card) return;
            if (event.key === 'Enter' || event.key === ' ' || event.key === 'Spacebar') { event.preventDefault(); openCard(); }
        });
    });
    grid.querySelectorAll('[data-action="edit"]').forEach(function(btn) {
        btn.addEventListener('click', function(e) { e.stopPropagation(); showListModal(this.getAttribute('data-id')); });
    });
    grid.querySelectorAll('[data-action="export"]').forEach(function(btn) {
        btn.addEventListener('click', function(e) { e.stopPropagation(); exportSingleList(this.getAttribute('data-id')); });
    });
    grid.querySelectorAll('[data-action="delete"]').forEach(function(btn) {
        btn.addEventListener('click', function(e) { e.stopPropagation(); showDeleteModal(this.getAttribute('data-id')); });
    });
    renderListDetail();
}
function renderListLoadError(grid) {
    if (!grid) return;
    grid.innerHTML = '<div style="grid-column:1/-1;padding:40px;text-align:center;color:var(--id-danger-icon)">'
        + escapeHtml(t('lists-load-failed', 'Failed to load lists.')) + ' <button type="button" id="lists-retry-btn" style="margin-left:8px;">'
        + escapeHtml(t('action-retry', 'Retry')) + '</button></div>';
    const btn = document.getElementById('lists-retry-btn');
    if (btn) btn.addEventListener('click', loadLists);
}
async function loadLists() {
    const grid = document.getElementById('listsList');
    try {
        const resp = await fetch('/api/xrm/lists');
        if (resp.ok) {
            const data = await resp.json();
            allLists = Array.isArray(data) ? data : (data && Array.isArray(data.lists) ? data.lists : []);
            if (selectedListId && !selectedList()) selectedListId = null;
            renderLists();
        } else renderListLoadError(grid);
    } catch (e) {
        console.error('loadLists:', e);
        renderListLoadError(grid);
    }
}
async function deleteList(listId) {
    try {
        const resp = await fetch('/api/xrm/lists/' + encodeURIComponent(listId), { method: 'DELETE' });
        if (resp.ok) {
            allLists = allLists.filter(function(l) { return String(l.id) !== String(listId); });
            if (String(selectedListId) === String(listId)) selectedListId = null;
            hideDeleteModal();
            renderLists();
            toast(t('lists-delete-success', 'List deleted.'), 'success');
        } else {
            const parsed = await readResponse(resp);
            const msg = responseError(resp, parsed.raw, parsed.body, t('lists-delete-failed', 'Delete failed.'));
            setDeleteStatus(msg, 'error');
            toast(msg, 'error');
        }
    } catch (e) {
        console.error('deleteList:', e);
        toast(t('lists-delete-failed', 'Delete failed.'), 'error');
    }
}
function exportLists() {
    const csv = 'Name,Type,Members\n' + allLists.map(function(l) {
        return csvCell(l.name || '') + ',' + csvCell(l.list_type || '') + ',' + csvCell(l.member_count || 0);
    }).join('\n');
    downloadFile(csv, 'lists-export.csv', 'text/csv');
    toast(t('lists-export-success', 'Export started.'), 'success');
}
function exportSingleList(listId) {
    if (window.GBListsExport && typeof window.GBListsExport.exportList === 'function') return window.GBListsExport.exportList(listId);
    const list = allLists.find(function(l) { return String(l.id) === String(listId); });
    if (!list) return;
    const csv = 'Name,Type,Members\n' + csvCell(list.name || '') + ',' + csvCell(list.list_type || '') + ',' + csvCell(list.member_count || 0);
    downloadFile(csv, String(list.name || 'list').replace(/[^a-zA-Z0-9._-]+/g, '_') + '.csv', 'text/csv');
    toast(t('lists-export-success', 'Export started.'), 'success');
}
function downloadFile(content, filename, mime) {
    const blob = new Blob([content], { type: mime });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob); a.download = filename;
    a.click(); URL.revokeObjectURL(a.href);
}
function importLists() { showImportModal(); }
function processImport() {
    const fileInput = document.getElementById('import-csv-file');
    const file = fileInput && fileInput.files && fileInput.files[0];
    const sel = document.getElementById('import-target-list');
    const listId = sel && sel.value;
    const preview = document.getElementById('import-preview');
    if (!file) {
        const msg = t('lists-import-no-file', 'Choose a CSV file to import.');
        if (preview) preview.textContent = msg;
        toast(msg, 'error');
        return;
    }
    if (!listId) {
        const msg = t('lists-import-no-list', 'Choose a target list.');
        if (preview) preview.textContent = msg;
        toast(msg, 'error');
        return;
    }
    if (importBusy) return;
    importBusy = true;
    if (preview) preview.textContent = t('lists-import-running', 'Importing…');
    const reader = new FileReader();
    reader.onload = async function(e) {
        try {
            const lines = String(e.target.result || '').split(/\r?\n/).filter(function(l) { return l.trim(); });
            let added = 0, failed = 0;
            for (let i = 1; i < lines.length; i++) {
                const cols = parseCsvLine(lines[i]);
                if (cols[0] || cols[1]) {
                    try {
                        const resp = await fetch('/api/xrm/lists/' + encodeURIComponent(listId) + '/members', {
                            method: 'POST', headers: { 'Content-Type': 'application/json' },
                            body: JSON.stringify({ name: cols[0] || '', email: cols[1] || '' })
                        });
                        if (resp.ok) added++; else failed++;
                    } catch (err) { failed++; }
                }
            }
            hideImportModal();
            const msg = failed
                ? t('lists-import-complete-partial', 'Imported {added}, failed {failed}', { added: added, failed: failed })
                : t('lists-import-complete', 'Imported {added}', { added: added });
            toast(msg, failed ? 'error' : 'success');
            await loadLists();
        } catch (err) {
            console.error('processImport:', err);
            toast(t('lists-import-failed', 'Import failed.'), 'error');
        } finally { importBusy = false; }
    };
    reader.onerror = function() {
        importBusy = false;
        const msg = t('lists-import-failed', 'Import failed.');
        if (preview) preview.textContent = msg;
        toast(msg, 'error');
    };
    reader.readAsText(file);
}
async function saveListForm(form) {
    const data = Object.fromEntries(new FormData(form));
    const id = String(data.id || '').trim();
    const name = String(data.name || '').trim();
    if (!name) {
        setFormStatus(t('lists-name-required', 'Enter a name for this list.'), 'error');
        const input = document.getElementById('list-form-name'); if (input && typeof input.focus === 'function') input.focus();
        return;
    }
    let segment = null;
    try { segment = data.segment_json ? JSON.parse(data.segment_json) : null; } catch (err) { segment = null; }
    if (!segment || typeof segment !== 'object' || Array.isArray(segment)) segment = null;
    const payload = { name: name, list_type: data.list_type === 'dynamic' ? 'dynamic' : 'static', query_text: data.query_text || '' };
    if (segment && payload.list_type === 'dynamic') payload.segment = segment;
    const submit = document.getElementById('list-form-submit'), original = submit ? submit.textContent : '';
    if (submit) { submit.disabled = true; submit.textContent = t('lists-saving', 'Saving…'); }
    setFormStatus(t('lists-saving', 'Saving…'), '');
    const url = id ? '/api/xrm/lists/' + encodeURIComponent(id) : '/api/xrm/lists';
    try {
        const resp = await fetch(url, {
            method: id ? 'PUT' : 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload)
        });
        const parsed = await readResponse(resp);
        if (!resp.ok) {
            const msg = responseError(resp, parsed.raw, parsed.body, t('lists-save-failed', 'Could not save the list. Check the details and try again.'));
            setFormStatus(msg, 'error');
            toast(msg, 'error');
            return;
        }
        const savedId = parsed.body && parsed.body.id ? String(parsed.body.id) : id;
        hideListModal();
        toast(id ? t('segments-save-success', 'List saved.') : t('lists-create-success', 'List created.'), 'success');
        if (savedId) selectedListId = savedId;
        await loadLists();
        if (savedId && selectedList()) selectList(savedId);
    } catch (err) {
        const msg = t('lists-save-failed', 'Could not save the list. Check the details and try again.');
        console.error('saveList:', err); setFormStatus(msg, 'error'); toast(msg, 'error');
    } finally {
        if (submit) { submit.disabled = false; submit.textContent = original; }
    }
}
function onListsSubmit(event) {
    const form = event && event.target;
    if (!form || form.getAttribute('id') !== 'list-form') return;
    event.preventDefault();
    if (typeof event.stopPropagation === 'function') event.stopPropagation();
    saveListForm(form);
}
function onListsTypeChange(event) {
    const select = event && event.target;
    if (select && select.id === 'list-form-type') syncQueryGroup();
}
if (!document.__gbListsDelegated) {
    document.__gbListsDelegated = true;
    document.addEventListener('submit', onListsSubmit, true);
    document.addEventListener('change', onListsTypeChange);
}
window.GBListsRefresh = loadLists;
window.selectList = selectList;
window.showListModal = showListModal;
window.hideListModal = hideListModal;
window.showMembersModal = showMembersModal;
window.hideMembersModal = hideMembersModal;
window.showDeleteModal = showDeleteModal;
window.hideDeleteModal = hideDeleteModal;
window.showImportModal = showImportModal;
window.hideImportModal = hideImportModal;
window.filterLists = filterLists;
window.searchLists = searchLists;
window.importLists = importLists;
window.exportLists = exportLists;
window.processImport = processImport;
window.addMemberToList = addMemberToList;
window.deleteList = deleteList;
loadLists();
})();
