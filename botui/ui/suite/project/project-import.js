
function projectCsrfHeaders(extra) {
    var headers = Object.assign({}, extra || {});
    try {
        var match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    } catch (e) { }
    return headers;
}

function projectAlert(message, title) {
    if (window.GBModal && typeof window.GBModal.alert === 'function') {
        window.GBModal.alert(message, title || (typeof projectT === 'function' ? projectT('project-alert-title', 'Project') : 'Project'));
    } else if (window.GBToasts && typeof window.GBToasts.show === 'function') {
        window.GBToasts.show(title || (typeof projectT === 'function' ? projectT('project-alert-title', 'Project') : 'Project'), String(message), 'error');
    } else {
        console.error(title || 'Project', message);
    }
}

async function removeDependency(taskId, predecessorId) {
    if (typeof projectIsLoaded === 'function' && !projectIsLoaded()) return;
    try {
        const body = typeof projectMutationBody === 'function'
            ? projectMutationBody({ predecessor_id: predecessorId })
            : { predecessor_id: predecessorId };
        const resp = await fetch(`/api/tasks/${taskId}/dependencies/remove`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(body)
        });
        if (resp.ok) {
            await loadProjectData(currentProjectId);
            showTaskDetail(taskId);
        } else {
            let data = null;
            if (typeof resp.text === 'function') {
                try { const text = await resp.text(); data = text ? JSON.parse(text) : null; } catch (e) { data = null; }
            }
            const conflict = typeof projectIsConflict === 'function'
                ? projectIsConflict(resp.status, data)
                : resp.status === 409;
            projectAlert(conflict && typeof projectConflictMessage === 'function'
                ? projectConflictMessage(data)
                : projectT('project-dependency-remove-failed', 'Failed to remove dependency'));
        }
    } catch (e) {
        projectAlert(projectT('project-error', 'Error: ' + e.message, { error: e.message }));
    }
}

/* #3771 — task progress is only confirmed after the write is acknowledged.
 * A failed or late response must never leave the slider showing a value the
 * server rejected; the last confirmed value is restored and Retry is offered. */
var taskProgressEditSeq = {};

function findCurrentTask(taskId) {
    var tasks = (typeof currentTasks !== 'undefined' && currentTasks) || [];
    for (var i = 0; i < tasks.length; i += 1) {
        if (String(tasks[i].id) === String(taskId)) return tasks[i];
    }
    return null;
}

function confirmedTaskProgress(taskId) {
    var task = findCurrentTask(taskId);
    if (!task) return null;
    var value = task.percent_complete != null ? task.percent_complete : task.percentComplete;
    var pct = parseInt(value, 10);
    if (isNaN(pct)) pct = 0;
    return Math.max(0, Math.min(100, pct));
}

function taskProgressPanel(taskId) {
    var panel = document.getElementById('task-details');
    if (!panel) return null;
    var shown = panel.getAttribute('data-task-id');
    if (shown != null && String(shown) !== String(taskId)) return null;
    return panel;
}

function setTaskProgressFeedback(taskId, message, tone, retryPct) {
    if (!taskProgressPanel(taskId)) return;
    var node = document.getElementById('td-progress-feedback');
    if (!node) return;
    node.textContent = message || '';
    if (tone) node.setAttribute('data-tone', tone);
    else node.removeAttribute('data-tone');
    if (retryPct == null) return;
    var retry = document.createElement('button');
    retry.setAttribute('type', 'button');
    retry.className = 'btn-secondary td-progress-retry';
    retry.textContent = projectT('project-task-progress-retry', 'Retry');
    retry.addEventListener('click', function () {
        updateTaskProgress(taskId, retryPct);
    });
    node.appendChild(retry);
}

function setTaskProgressSlider(taskId, pct) {
    if (!taskProgressPanel(taskId)) return;
    var input = document.getElementById('td-progress-input');
    if (input && String(input.getAttribute('data-task-id')) === String(taskId)) {
        input.value = String(pct);
    }
    var label = document.getElementById('td-progress-label');
    if (label) label.textContent = pct + '%';
    var val = document.getElementById('td-progress-val');
    if (val) val.textContent = pct + '%';
}

function commitTaskProgress(taskId, pct) {
    var task = findCurrentTask(taskId);
    if (!task) return;
    task.percent_complete = pct;
    task.percentComplete = pct;
}

async function updateTaskProgress(taskId, pct) {
    if (typeof projectIsLoaded === 'function' && !projectIsLoaded()) return;
    var requested = parseInt(pct, 10);
    if (isNaN(requested)) return;
    requested = Math.max(0, Math.min(100, requested));
    var seq = (taskProgressEditSeq[String(taskId)] || 0) + 1;
    taskProgressEditSeq[String(taskId)] = seq;
    setTaskProgressSlider(taskId, requested);
    setTaskProgressFeedback(
        taskId,
        projectT('project-task-progress-saving', 'Saving ' + requested + '%…', { percent: requested }),
        'info',
        null
    );
    try {
        const body = typeof projectMutationBody === 'function'
            ? projectMutationBody({ percent_complete: requested })
            : { percent_complete: requested };
        const resp = await fetch(`/api/tasks/${taskId}/progress`, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(body)
        });
        // A newer edit for this task owns the UI now; a late failure from an
        // older write must not undo the newer acknowledgement.
        if (taskProgressEditSeq[String(taskId)] !== seq) return;
        if (!resp.ok) {
            let data = null;
            if (typeof resp.text === 'function') {
                try { const text = await resp.text(); data = text ? JSON.parse(text) : null; } catch (e) { data = null; }
            }
            const conflict = typeof projectIsConflict === 'function'
                ? projectIsConflict(resp.status, data)
                : resp.status === 409;
            if (conflict && typeof projectConflictMessage === 'function') {
                throw new Error(projectConflictMessage(data));
            }
            throw new Error('HTTP ' + resp.status);
        }
        commitTaskProgress(taskId, requested);
        setTaskProgressSlider(taskId, requested);
        setTaskProgressFeedback(
            taskId,
            projectT('project-task-progress-saved', 'Progress saved: ' + requested + '%.', { percent: requested }),
            'success',
            null
        );
        // Reload so the detail, rollup and reopened task agree on the write.
        loadProjectData(currentProjectId);
    } catch (e) {
        if (taskProgressEditSeq[String(taskId)] !== seq) return;
        var confirmed = confirmedTaskProgress(taskId);
        if (confirmed == null) confirmed = 0;
        var reason = e && e.message ? e.message : 'network error';
        setTaskProgressSlider(taskId, confirmed);
        setTaskProgressFeedback(
            taskId,
            projectT(
                'project-task-progress-failed',
                'Could not save progress: ' + reason + '. The task is still at ' + confirmed + '%.',
                { error: reason, percent: confirmed }
            ),
            'error',
            requested
        );
        console.error('Failed to update progress:', e);
    }
}


/* #3726 — the importer reports conversions as warnings with stable codes.
 * Show every one, but order the schedule fidelity codes first so a sub-day lag
 * or a non-default calendar is not buried under a generic message. An unknown
 * code is still disclosed, never dropped. */
var projectImportFidelityOrder = [
    'SUBDAY_LAG',
    'SUBDAY_DURATION',
    'DURATION_UNIT',
    'TIME_OF_DAY',
    'PROJECT_START_TIME',
    'CALENDAR',
    'RESOURCE_CALENDAR',
    'UNSUPPORTED_XML'
];

function projectImportWarningRank(code) {
    var value = String(code || '');
    for (var i = 0; i < projectImportFidelityOrder.length; i += 1) {
        if (value.indexOf(projectImportFidelityOrder[i]) === 0) return i;
    }
    return projectImportFidelityOrder.length;
}

function projectImportWarnings(result) {
    var warnings = result && Array.isArray(result.warnings) ? result.warnings.slice() : [];
    return warnings.sort(function (a, b) {
        return projectImportWarningRank(a && a.code) - projectImportWarningRank(b && b.code);
    });
}

function projectImportWarningText(result) {
    return projectImportWarnings(result)
        .map(function (warning) {
            if (warning && warning.message) return String(warning.message);
            return warning == null ? '' : String(warning);
        })
        .filter(function (line) { return line !== ''; })
        .join('\n');
}

var PROJECT_IMPORT_DEFAULT_ACCEPT = '.xml,.csv,.json';

function triggerImportPicker(accept) {
    const input = document.getElementById('project-import-input');
    if (!input) return;
    const target = accept || PROJECT_IMPORT_DEFAULT_ACCEPT;
    input.setAttribute('accept', target);
    if (target === '.mpp') input.setAttribute('data-allow-mpp', '1');
    else input.removeAttribute('data-allow-mpp');
    input.click();
}

/* #3699 — native .mpp has its own menu entry so the default Open picker keeps
 * listing only formats whose import never needs a version decision. */
function triggerMppImportPicker() {
    triggerImportPicker('.mpp');
}

function projectImportNotice() {
    return document.getElementById('project-import-notice');
}

function hideProjectImportNotice() {
    const notice = projectImportNotice();
    if (!notice) return;
    notice.textContent = '';
    notice.removeAttribute('data-tone');
    notice.removeAttribute('role');
    notice.removeAttribute('aria-live');
    notice.setAttribute('hidden', 'hidden');
    notice.hidden = true;
}

function projectImportButton(label, action, handler) {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = (action === 'xml' || action === 'xml-regenerated' || action === 'restore' || action === 'preserved') ? 'btn-secondary' : 'btn-cancel';
    button.setAttribute('data-project-import-action', action);
    button.textContent = label;
    button.addEventListener('click', handler);
    return button;
}

/* #3698 — an inline, XRM-style notice so a refused import never blocks the
 * project view or replaces the selection with an empty project. */
function showProjectImportNotice(message, actions, tone) {
    const notice = projectImportNotice();
    if (!notice) {
        projectAlert(message);
        return;
    }
    notice.textContent = '';
    notice.setAttribute('role', 'alert');
    notice.setAttribute('aria-live', 'assertive');
    notice.setAttribute('aria-atomic', 'true');
    notice.setAttribute('data-tone', tone || 'error');
    notice.removeAttribute('hidden');
    notice.hidden = false;

    const text = document.createElement('p');
    text.className = 'project-import-notice-text';
    text.textContent = String(message);
    notice.appendChild(text);

    if (!actions || !actions.length) return;
    const row = document.createElement('div');
    row.className = 'project-import-notice-actions';
    actions.forEach(function (spec) {
        row.appendChild(projectImportButton(spec.label, spec.action, spec.onClick));
    });
    notice.appendChild(row);
    const first = row.querySelector('button');
    if (first && typeof first.focus === 'function') first.focus();
}

function projectImportMppVersion(detail) {
    const match = String(detail || '').match(/\bMPP\d+\b(?:\s*\([^)]*\))?/);
    return match ? match[0] : '';
}

function showUnsupportedMppImportNotice(detail) {
    const version = projectImportMppVersion(detail);
    let message;
    if (version) {
        message = projectT(
            'project-import-mpp-version-unsupported',
            'This file is {version}. Only Microsoft Project 2010 and later can be read directly. In Microsoft Project, choose File > Save As > XML. No project was created.',
            { version: version }
        );
    } else if (/password protected/i.test(String(detail || ''))) {
        message = projectT(
            'project-import-mpp-password',
            'This Microsoft Project (.mpp) file is password protected, so its contents cannot be read. Remove the password in Microsoft Project, then try again or save it as XML. No project was created.'
        );
    } else {
        message = projectT(
            'project-import-mpp-unsupported',
            'Native Microsoft Project (.mpp) files cannot be read here. In Microsoft Project, choose File > Save As > XML, then choose Open again. No project was created.'
        );
    }
    showProjectImportNotice(
        message,
        [
            {
                label: projectT('project-import-choose-xml', 'Choose XML'),
                action: 'xml',
                onClick: function () {
                    hideProjectImportNotice();
                    triggerImportPicker('.xml');
                }
            },
            {
                label: projectT('action-cancel', 'Cancel'),
                action: 'cancel',
                onClick: hideProjectImportNotice
            }
        ]
    );
}

function projectImportIsNativeMpp(file) {
    if (window.GBProjectMpp && typeof window.GBProjectMpp.isMppFile === "function") {
        return window.GBProjectMpp.isMppFile(file);
    }
    const name = String((file && file.name) || '').toLowerCase();
    const type = String((file && file.type) || '').toLowerCase();
    return /\.mpp$/.test(name) || type === 'application/vnd.ms-project';
}

function projectImportCanReadMpp(file) {
    if (window.GBProjectMpp && typeof window.GBProjectMpp.canOpen === "function") {
        return window.GBProjectMpp.canOpen(file);
    }
    return projectImportIsNativeMpp(file);
}

function projectImportLooksUnsupportedMpp(detail) {
    return /\.mpp|\bmpp\d|mpp_unsupported|microsoft project/i.test(String(detail || ''));
}

function projectImportIdempotencyKey(file) {
    if (!file) return '';
    var raw = [file.name || '', file.size || 0, file.lastModified || 0].join(':');
    var hash = 0;
    for (var i = 0; i < raw.length; i += 1) {
        hash = ((hash << 5) - hash + raw.charCodeAt(i)) | 0;
    }
    return 'project-import-' + Math.abs(hash).toString(16) + '-' + (file.size || 0);
}

async function handleImportFile(input) {
    const file = input.files && input.files[0];
    if (!file) return;

    if (projectImportCanReadMpp(file) && input.getAttribute('data-allow-mpp') !== '1') {
        input.value = '';
        showUnsupportedMppImportNotice();
        return;
    }

    // #4267 — every import, including a new project without a current
    // selection, is previewed before it is committed. Cancel in the preview
    // closes without uploading or changing the current selection.
    if (window.ProjectImportRevision &&
        typeof window.ProjectImportRevision.offerMode === 'function') {
        window.ProjectImportRevision.offerMode(file, input, function () {
            performImportFile(file, input);
        });
        return;
    }
    return performImportFile(file, input);
}

async function performImportFile(file, input) {
    if (!file) return;

    if (projectImportCanReadMpp(file) && input.getAttribute('data-allow-mpp') !== '1') {
        input.value = '';
        showUnsupportedMppImportNotice();
        return;
    }

    const idempotencyKey = projectImportIdempotencyKey(file);
    const unsavedText = projectT('project-import-unsaved',
        'The import was not durably saved. The current plan is unchanged.');
    const retryNotice = function (message) {
        const retry = function () { submit(); };
        showProjectImportNotice(
            message + ' ' + unsavedText,
            [{
                label: projectT('action-retry', 'Retry'),
                action: 'retry',
                onClick: retry
            }, {
                label: projectT('action-cancel', 'Cancel'),
                action: 'cancel',
                onClick: hideProjectImportNotice
            }]
        );
    };
    const submit = function () {
        hideProjectImportNotice();
        const form = new FormData();
        form.append('file', file);
        return fetch('/api/projects/import', {
            method: 'POST',
            headers: projectCsrfHeaders({ 'Idempotency-Key': idempotencyKey }),
            body: form
        }).then(function (resp) {
            if (resp.ok) {
                return resp.json().then(function (result) {
                    // Only acknowledge after the server reports the durable commit.
                    if (result && result.durable === false) {
                        throw new Error(unsavedText);
                    }
                    input.value = '';
                    hideProjectImportNotice();
                    if (result.warnings && result.warnings.length) {
                        projectAlert(projectImportWarningText(result), projectT('project-import-warnings-title', 'Import warnings'));
                    }
                    loadProjectList();
                    if (result.project && result.project.id) {
                        selectProject(result.project.id);
                    }
                });
            }
            return resp.json().catch(function () { return {}; }).then(function (err) {
                if (projectImportIsNativeMpp(file) || projectImportLooksUnsupportedMpp(err.error)) {
                    input.value = '';
                    showUnsupportedMppImportNotice(err.error);
                } else {
                    retryNotice(projectT(
                        'project-import-failed',
                        'Import failed: {error}',
                        { error: err.error || resp.status }
                    ));
                }
            });
        }).catch(function (e) {
            const reason = e && e.message ? e.message : String(e);
            retryNotice(projectT('project-error', 'Error: ' + reason, { error: reason }));
        });
    };
    await submit();
}

function projectExportNotice() {
    return document.getElementById('project-export-notice');
}

function hideProjectExportNotice() {
    const notice = projectExportNotice();
    if (!notice) return;
    notice.textContent = '';
    notice.removeAttribute('data-tone');
    notice.removeAttribute('role');
    notice.removeAttribute('aria-live');
    notice.setAttribute('hidden', 'hidden');
    notice.hidden = true;
}

function showProjectExportNotice(message, actions, tone, taskLinks) {
    const notice = projectExportNotice();
    if (!notice) {
        projectAlert(message);
        return;
    }
    notice.textContent = '';
    notice.setAttribute('role', 'alert');
    notice.setAttribute('aria-live', 'assertive');
    notice.setAttribute('aria-atomic', 'true');
    notice.setAttribute('data-tone', tone || 'error');
    notice.removeAttribute('hidden');
    notice.hidden = false;

    const text = document.createElement('p');
    text.className = 'project-import-notice-text';
    text.textContent = String(message);
    notice.appendChild(text);

    if (taskLinks && taskLinks.length) {
        const list = document.createElement('ul');
        list.className = 'project-export-task-links';
        taskLinks.forEach(function (link) {
            if (!link || !link.href) return;
            const item = document.createElement('li');
            const anchor = document.createElement('a');
            anchor.href = String(link.href);
            anchor.textContent = String(link.label || link.href);
            anchor.addEventListener('click', function (event) {
                if (typeof showTaskDetail === 'function' && link.task_id) {
                    if (event && typeof event.preventDefault === 'function') event.preventDefault();
                    showTaskDetail(link.task_id);
                }
            });
            item.appendChild(anchor);
            list.appendChild(item);
        });
        if (list.children && list.children.length) notice.appendChild(list);
    }

    const row = document.createElement('div');
    row.className = 'project-import-notice-actions';
    (actions || []).forEach(function (spec) {
        row.appendChild(projectImportButton(spec.label, spec.action, spec.onClick));
    });
    if (row.children && row.children.length) {
        notice.appendChild(row);
        const first = row.querySelector('button');
        if (first && typeof first.focus === 'function') first.focus();
    }
}

function projectExportXmlAction() {
    return {
        label: projectT('project-export-xml-action', 'Export Project XML'),
        action: 'xml',
        onClick: function () {
            hideProjectExportNotice();
            exportProject('xml');
        }
    };
}

function projectExportCancelAction() {
    return {
        label: projectT('action-cancel', 'Cancel'),
        action: 'cancel',
        onClick: hideProjectExportNotice
    };
}

function projectExportRegeneratedXmlAction() {
    return {
        label: projectT('project-export-regenerated-xml-action', 'Export regenerated Project XML'),
        action: 'xml-regenerated',
        onClick: function () {
            hideProjectExportNotice();
            exportProject('xml');
        }
    };
}

function projectExportPreservedAction() {
    return {
        label: projectT('project-export-preserved-action', 'Download preserved Project XML'),
        action: 'preserved',
        onClick: function () {
            hideProjectExportNotice();
            downloadProjectExport('preserved');
        }
    };
}

function projectExportSaveCopyAnywayAction() {
    return {
        label: projectT('project-export-save-copy-anyway', 'Save a copy anyway'),
        action: 'save-copy',
        onClick: function () {
            hideProjectExportNotice();
            downloadProjectExport('mpp', true);
        }
    };
}

function projectExportTaskLabel(taskId, field) {
    const tasks = (typeof currentTasks !== 'undefined' && currentTasks) || [];
    for (let i = 0; i < tasks.length; i += 1) {
        if (String(tasks[i].id) === String(taskId)) {
            const name = tasks[i].name || tasks[i].wbs || String(taskId);
            return String(field || 'field') + ' · ' + String(name);
        }
    }
    return String(field || 'field') + ' · ' + String(taskId);
}

function projectExportFieldLinks(preflight) {
    const out = [];
    const fields = (preflight && Array.isArray(preflight.unsupported_fields)) ? preflight.unsupported_fields : [];
    fields.forEach(function (field) {
        const ids = Array.isArray(field.task_ids) ? field.task_ids : [];
        const links = Array.isArray(field.task_links) ? field.task_links : [];
        ids.forEach(function (id, index) {
            out.push({
                href: links[index] || ('#task-' + id),
                label: projectExportTaskLabel(id, field.field),
                task_id: id
            });
        });
    });
    return out;
}

function projectExportUnsupportedFieldText(preflight) {
    const fields = ((preflight && Array.isArray(preflight.unsupported_fields))
        ? preflight.unsupported_fields : []).map(function (field) {
        return String(field.field || 'field') + ' (' + String(field.affected_count || 0) + ')';
    }).join(', ');
    return projectT(
        'project-export-unsupported-fields',
        '{count} field(s) cannot be saved at full fidelity: {fields}. Save a copy or export Project XML instead.',
        { count: (preflight && preflight.affected_total) || 0, fields: fields }
    );
}

async function projectExportCapabilities() {
    const resp = await fetch(`/api/projects/${currentProjectId}/export?format=capabilities`);
    if (!resp.ok) throw new Error('HTTP ' + resp.status);
    return resp.json();
}

async function projectExportPreflight() {
    const resp = await fetch(`/api/projects/${currentProjectId}/export?format=mpp-preflight`);
    if (!resp.ok) throw new Error('HTTP ' + resp.status);
    return resp.json();
}

/* P01/P08 — the original upload is offered only when the server retained its
 * exact bytes for this project. An unavailable source stays hidden, never
 * advertised as an edited MPP. */
async function refreshProjectExportOriginalAction() {
    const button = document.getElementById('project-export-original-menu-btn');
    const preservedButton = document.getElementById('project-export-preserved-menu-btn');
    if (!button && !preservedButton) return;
    const projectId = currentProjectId;
    const hideButtons = function () {
        window.__projectExportOriginalInfo = null;
        if (button) {
            button.hidden = true;
            button.disabled = true;
        }
        if (preservedButton) {
            preservedButton.hidden = true;
            preservedButton.disabled = true;
        }
    };
    if (!projectId) {
        hideButtons();
        return;
    }
    try {
        const resp = await fetch(`/api/projects/${projectId}/export?format=original-info`);
        if (!resp.ok) throw new Error('HTTP ' + resp.status);
        const info = await resp.json();
        if (currentProjectId !== projectId) return;
        const available = !!(info && info.available === true);
        const preservedAvailable = !!(info && info.preserved_available === true);
        window.__projectExportOriginalInfo = available ? info : null;
        if (button) {
            button.hidden = !available;
            button.disabled = !available;
        }
        if (preservedButton) {
            preservedButton.hidden = !preservedAvailable;
            preservedButton.disabled = !preservedAvailable;
        }
    } catch (e) {
        if (currentProjectId !== projectId) return;
        hideButtons();
    }
}

/* The native .mpp save entry only appears when the server advertises a verified
 * writer for this build. An unavailable writer is never advertised as a button. */
var projectMppCapabilityRefreshSeq = 0;
async function refreshProjectExportMppAction() {
    refreshProjectExportOriginalAction();
    const button = document.getElementById('project-export-mpp-menu-btn');
    if (!button) return;
    const projectId = currentProjectId;
    const refreshSeq = ++projectMppCapabilityRefreshSeq;
    if (!projectId) {
        button.hidden = true;
        button.disabled = true;
        return;
    }
    try {
        const caps = await projectExportCapabilities();
        // Project identity alone is insufficient: two refreshes for the same
        // project can finish out of order after a capability/config change.
        if (currentProjectId !== projectId || refreshSeq !== projectMppCapabilityRefreshSeq) return;
        const mpp = caps && caps.export && caps.export.mpp;
        const verified = !!(mpp && mpp.write === true && mpp.write_verified === true);
        button.hidden = !verified;
        button.disabled = !verified;
    } catch (e) {
        if (currentProjectId !== projectId || refreshSeq !== projectMppCapabilityRefreshSeq) return;
        button.hidden = true;
        button.disabled = true;
    }
}

async function downloadProjectExport(fmt, acknowledgeLoss) {
    const suffix = acknowledgeLoss ? '&acknowledge_loss=true' : '';
    const saveMode = fmt === 'mpp' ? '&save_mode=copy' : '';
    const resp = await fetch(`/api/projects/${currentProjectId}/export?format=${encodeURIComponent(fmt)}${saveMode}${suffix}`);
    if (!resp.ok) {
        let detail = null;
        try { detail = await resp.json(); } catch (e) { detail = null; }
        if (resp.status === 409 && detail && detail.required_decision) {
            const rows = Array.isArray(detail.affected_rows) ? detail.affected_rows : [];
            const message = projectT(
                'project-export-csv-loss',
                'This format cannot carry approved baselines or tracking fields. Affected rows: {rows}',
                { rows: rows.join(', ') }
            );
            showProjectExportNotice(
                message,
                [
                    {
                        label: projectT('project-export-csv-ack', 'Export reduced CSV anyway'),
                        action: 'ack',
                        onClick: function () {
                            hideProjectExportNotice();
                            downloadProjectExport(fmt, true);
                        }
                    },
                    projectExportXmlAction(),
                    projectExportCancelAction()
                ],
                'warning'
            );
            return;
        }
        const preservedRefused = fmt === 'preserved' && detail && (
            ['preserved_xml_missing', 'xml_source_stale', 'byte_preserving_rename_unavailable', 'retained_source_corrupt'].indexOf(detail.code) >= 0 ||
            detail.error === 'preserved_xml_unavailable' || detail.fallback_is_regenerated === true);
        if (preservedRefused) {
            showProjectExportNotice(
                detail.message || projectT(
                    'project-export-preserved-unavailable',
                    'No fresh byte-preserving XML candidate matches the current project revision. Export Project XML regenerates the document instead.'
                ),
                [projectExportRegeneratedXmlAction(), projectExportCancelAction()],
                'warning'
            );
        } else if (detail && detail.error === 'destructive_overwrite_refused') {
            showProjectExportNotice(
                projectT(
                    'project-export-overwrite-refused',
                    'Destructive overwrite was refused because native Microsoft Project save fidelity could not be established. The original file was left untouched; save a copy or export Project XML instead.'
                ),
                [projectExportXmlAction(), projectExportCancelAction()],
                'error',
                projectExportFieldLinks(detail.preflight)
            );
        } else if (detail && detail.error === 'unsupported_format') {
            showProjectExportNotice(
                detail.message || projectT(
                    'project-export-mpp-unavailable',
                    'Native Microsoft Project (.mpp) save is not available in this build. Export Project XML (.xml) instead; nothing was overwritten.'
                ),
                [projectExportXmlAction(), projectExportCancelAction()],
                'error',
                projectExportFieldLinks(detail.preflight)
            );
        } else if (detail && detail.error === 'original_source_not_retained') {
            showProjectExportNotice(
                projectT(
                    'project-export-original-unavailable',
                    'The original uploaded file was not retained for this project. Export Project XML (.xml) instead; no edited .mpp was written.'
                ),
                [projectExportXmlAction(), projectExportCancelAction()],
                'error'
            );
        } else if (detail && detail.error === 'retained_source_corrupt') {
            showProjectExportNotice(
                projectT(
                    'project-export-original-corrupt',
                    'The retained original file failed its integrity check and will not be downloaded. Export Project XML (.xml) instead.'
                ),
                [projectExportXmlAction(), projectExportCancelAction()],
                'error'
            );
        } else {
            const reason = (detail && (detail.message || detail.error)) || resp.status;
            projectAlert(projectT('project-export-failed', 'Export failed: ' + resp.status, { error: reason }));
        }
        return;
    }
    const blob = await resp.blob();
    const name = (currentProjectData && (currentProjectData.name || 'project')) || 'project';
    const originalInfo = window.__projectExportOriginalInfo;
    const fallbackName = fmt === 'original'
        ? ((originalInfo && originalInfo.filename) || (name + '.original'))
        : fmt === 'preserved'
            ? name + '.xml'
            : name + '.' + (fmt === 'mpp-legacy-xml' || fmt === 'mpp_xml_v1' ? 'xml' : fmt);
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = projectExportFilenameFromResponse(resp, fallbackName);
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
}

/* P08 — the server Content-Disposition filename is authoritative. The old
 * code always forced name + '.' + fmt, so a sanitized export name was lost. */
function projectExportFilenameFromResponse(resp, fallback) {
    let header = '';
    try {
        header = (resp && resp.headers && typeof resp.headers.get === 'function')
            ? (resp.headers.get('Content-Disposition') || resp.headers.get('content-disposition') || '')
            : '';
    } catch (e) {
        header = '';
    }
    if (!header) return fallback;
    const starred = header.match(/filename\*\s*=\s*([^;]+)/i);
    if (starred && starred[1]) {
        let value = starred[1].trim().replace(/^"|"$/g, '');
        const encoded = value.match(/^[A-Za-z0-9!#$&+.^_`|~-]+'[^']*'(.*)$/);
        if (encoded) value = encoded[1].replace(/^"|"$/g, '');
        try { return decodeURIComponent(value); } catch (e) { return value; }
    }
    const plain = header.match(/filename\s*=\s*"([^"]+)"/i) || header.match(/filename\s*=\s*([^;]+)/i);
    if (plain && plain[1]) return plain[1].trim().replace(/^"|"$/g, '');
    return fallback;
}

async function refreshAfterTaskXmlRename(taskId) {
    if (currentProjectId && typeof loadProjectData === 'function') {
        try { await loadProjectData(currentProjectId); } catch (e) { /* reload best effort */ }
    }
    if (taskId && typeof showTaskDetail === 'function') showTaskDetail(taskId);
}

async function renameTaskInProjectModel(taskId, requestedName) {
    if (!currentProjectId || !taskId) return;
    const projectId = currentProjectId;
    const body = typeof projectMutationBody === 'function'
        ? projectMutationBody({ name: requestedName })
        : { name: requestedName };
    try {
        const resp = await fetch(`/api/projects/${encodeURIComponent(projectId)}/tasks/${encodeURIComponent(taskId)}`, {
            method: 'PUT',
            headers: projectCsrfHeaders({ 'Content-Type': 'application/json' }),
            credentials: 'same-origin',
            body: JSON.stringify(body)
        });
        let data = null;
        try { data = await resp.json(); } catch (e) { data = null; }
        if (!resp.ok) {
            const detail = data || {};
            const message = (detail.code === 'revision_conflict' && typeof projectConflictMessage === 'function')
                ? projectConflictMessage(detail)
                : (detail.error || detail.message || ('HTTP ' + resp.status));
            showProjectExportNotice(
                projectT('project-task-update-failed', 'Could not save the task change.') + ' ' + message,
                [projectExportCancelAction()],
                'error'
            );
            return;
        }
        await refreshAfterTaskXmlRename(taskId);
        showProjectExportNotice(
            projectT(
                'project-task-xml-rename-fallback-success',
                'Task renamed in the project model. Exported Project XML will be regenerated, not byte-for-byte preserved.'
            ),
            [projectExportRegeneratedXmlAction(), projectExportCancelAction()],
            'warning'
        );
    } catch (error) {
        projectAlert(projectT('project-error', 'Error: ' + (error && error.message ? error.message : String(error)), {
            error: error && error.message ? error.message : String(error)
        }));
    }
}

/* P03 — rename from the task details panel by patching one Task/Name span in
 * the retained Project XML candidate. Refusals never silently regenerate XML:
 * only a missing/unsupported source offers an explicit model-only rename
 * whose export is labelled regenerated. */
async function renameTaskPreservingXml(taskId) {
    if (!currentProjectId || !taskId) {
        projectAlert(projectT('project-select-project-first', 'Select a project first'));
        return;
    }
    const input = document.getElementById('td-xml-rename-input');
    const feedback = document.getElementById('td-xml-rename-feedback');
    const requestedName = input ? String(input.value || '').trim() : '';
    if (!requestedName) {
        if (feedback) feedback.textContent = projectT('project-task-name-required', 'Please enter a task name');
        return;
    }
    if (feedback) feedback.textContent = '';
    const projectId = currentProjectId;
    const body = typeof projectMutationBody === 'function'
        ? projectMutationBody({ name: requestedName })
        : { name: requestedName };
    try {
        const resp = await fetch(`/api/projects/${encodeURIComponent(projectId)}/tasks/${encodeURIComponent(taskId)}/rename-xml`, {
            method: 'PUT',
            headers: projectCsrfHeaders({ 'Content-Type': 'application/json' }),
            credentials: 'same-origin',
            body: JSON.stringify(body)
        });
        let data = null;
        try { data = await resp.json(); } catch (e) { data = null; }
        if (!resp.ok) {
            const detail = data || {};
            if (resp.status === 409 && detail.code === 'revision_conflict') {
                const message = typeof projectConflictMessage === 'function'
                    ? projectConflictMessage(detail)
                    : (detail.error || detail.message || ('HTTP ' + resp.status));
                showProjectExportNotice(
                    message,
                    [{
                        label: projectT('action-retry', 'Retry'),
                        action: 'retry',
                        onClick: function () {
                            hideProjectExportNotice();
                            renameTaskPreservingXml(taskId);
                        }
                    }, projectExportCancelAction()],
                    'warning'
                );
                return;
            }
            const modelOnlyFallback = detail.code === 'byte_preserving_rename_unavailable' &&
                (detail.reason === 'unsupported_source_kind' || detail.reason === 'missing_source');
            if (modelOnlyFallback) {
                showProjectExportNotice(
                    projectT(
                        'project-task-xml-rename-unavailable',
                        'This project has no retained Project XML source to patch in place. The task can be renamed in the project model, but exported XML will be regenerated.'
                    ),
                    [{
                        label: projectT('project-task-xml-rename-fallback-action', 'Rename in project model only'),
                        action: 'model-fallback',
                        onClick: function () {
                            hideProjectExportNotice();
                            renameTaskInProjectModel(taskId, requestedName);
                        }
                    }, projectExportCancelAction()],
                    'warning'
                );
                return;
            }
            const reason = detail.message || detail.error || ('HTTP ' + resp.status);
            if (feedback) feedback.textContent = reason;
            showProjectExportNotice(
                projectT(
                    'project-task-xml-rename-failed',
                    'Byte-preserving XML rename refused: {error}. No task or source bytes were changed.',
                    { error: reason }
                ),
                [projectExportCancelAction()],
                'error'
            );
            return;
        }
        if (data && data.task) {
            const local = findCurrentTask(taskId);
            if (local) Object.assign(local, data.task);
            if (currentProjectData && data.revision != null) currentProjectData.revision = data.revision;
        }
        await refreshAfterTaskXmlRename(taskId);
        if (feedback) feedback.textContent = '';
        showProjectExportNotice(
            projectT(
                'project-task-xml-rename-success',
                'Renamed in the retained Project XML; only that Name span changed (revision {revision}).',
                { revision: data && data.revision != null ? data.revision : '' }
            ),
            [projectExportPreservedAction(), projectExportCancelAction()],
            'success'
        );
    } catch (error) {
        const message = error && error.message ? error.message : String(error);
        if (feedback) feedback.textContent = message;
        projectAlert(projectT('project-error', 'Error: ' + message, { error: message }));
    }
}

async function exportProject(format) {
    if (!currentProjectId) { projectAlert(projectT('project-select-project-first', 'Select a project first')); return; }
    if (typeof projectIsLoaded === 'function' && !projectIsLoaded()) {
        projectAlert(projectT('project-not-loaded', 'Wait for the project to finish loading, then try again.'));
        return;
    }
    const fmt = String(format || 'xml').toLowerCase();
    try {
        if (fmt === 'original') {
            await downloadProjectExport('original');
            return;
        }
        if (fmt === 'mpp') {
            const caps = await projectExportCapabilities();
            const mppCap = caps && caps.export && caps.export.mpp;
            if (!mppCap || mppCap.write !== true || mppCap.write_verified !== true) {
                let preflight = null;
                try { preflight = await projectExportPreflight(); } catch (e) { preflight = null; }
                let message = projectT(
                    'project-export-mpp-unavailable',
                    'Native Microsoft Project (.mpp) save is not available in this build. Export Project XML (.xml) instead; nothing was overwritten.'
                );
                let links = [];
                if (preflight && Array.isArray(preflight.unsupported_fields) && preflight.unsupported_fields.length) {
                    message += ' ' + projectExportUnsupportedFieldText(preflight);
                    links = projectExportFieldLinks(preflight);
                }
                showProjectExportNotice(
                    message,
                    [projectExportXmlAction(), projectExportCancelAction()],
                    'error',
                    links
                );
                return;
            }
            const preflight = await projectExportPreflight();
            if (preflight && preflight.affected_total > 0) {
                showProjectExportNotice(
                    projectExportUnsupportedFieldText(preflight),
                    [projectExportSaveCopyAnywayAction(), projectExportXmlAction(), projectExportCancelAction()],
                    'warning',
                    projectExportFieldLinks(preflight)
                );
                return;
            }
            if (!preflight || preflight.native_write_available !== true) {
                showProjectExportNotice(
                    projectT(
                        'project-export-overwrite-refused',
                        'Destructive overwrite was refused because native Microsoft Project save fidelity could not be established. The original file was left untouched; save a copy or export Project XML instead.'
                    ),
                    [projectExportXmlAction(), projectExportCancelAction()],
                    'error'
                );
                return;
            }
            await downloadProjectExport('mpp');
            return;
        }
        await downloadProjectExport(fmt);
    } catch (e) {
        projectAlert(projectT('project-error', 'Error: ' + e.message, { error: e.message }));
    }
}

async function openNewProjectForm() {
    const modal = document.getElementById('project-modal');
    if (!modal) return;
    try {
        const response = await fetch('/api/ui/project/new', { credentials: 'same-origin' });
        if (!response.ok) throw new Error('HTTP ' + response.status);
        modal.innerHTML = await response.text();
    } catch (error) {
        projectAlert(projectT(
            'project-create-form-failed',
            'Could not open the project form: ' + (error.message || String(error)),
            { error: error.message || String(error) }
        ));
    }
}

function showNewTaskForm() {
    if (!currentProjectId) return;
    if (typeof projectIsLoaded === 'function' && !projectIsLoaded()) {
        projectAlert(projectT('project-not-loaded', 'Wait for the project to finish loading, then try again.'));
        return;
    }

    const modal = document.getElementById('project-modal');
    if (!modal) return;
    modal.innerHTML = `
        <div class="modal" style="display:flex">
            <div class="modal-backdrop" onclick="closeNewTaskForm()"></div>
            <div class="modal-content" style="max-width:480px;padding:1.5rem">
                <h3>${projectT('project-task-form-title', 'New Task')}</h3>
                <div class="form-group">
                    <label for="new-task-name">${projectT('project-col-task-name', 'Task Name')}</label>
                    <input type="text" id="new-task-name" class="form-input" placeholder="${projectT('project-task-form-name-placeholder', 'Enter task name')}" />
                </div>
                <div class="form-group">
                    <label for="new-task-type">${projectT('project-task-type', 'Task type')}</label>
                    <select id="new-task-type" class="form-input">
                        <option value="task">${projectT('project-task-type-task', 'Task')}</option>
                        <option value="milestone">${projectT('project-task-type-milestone', 'Milestone')}</option>
                    </select>
                </div>
                <div class="form-group">
                    <label for="new-task-start">${projectT('project-col-start', 'Start Date')}</label>
                    <input type="date" id="new-task-start" class="form-input" />
                </div>
                <div class="form-group">
                    <label for="new-task-end">${projectT('project-col-finish', 'End Date')}</label>
                    <input type="date" id="new-task-end" class="form-input" />
                </div>
                <div class="form-group">
                    <label for="new-task-mode">${projectT('project-col-mode', 'Task mode')}</label>
                    <select id="new-task-mode" class="form-input">
                        <option value="auto">${projectT('project-task-mode-auto', 'Auto scheduled')}</option>
                        <option value="manual">${projectT('project-task-mode-manual', 'Manual')}</option>
                    </select>
                </div>
                <div class="form-group">
                    <label for="new-task-constraint">${projectT('project-task-constraint', 'Constraint')}</label>
                    <select id="new-task-constraint" class="form-input">
                        <option value="as_soon_as_possible">${projectT('project-constraint-asap', 'As soon as possible')}</option>
                        <option value="as_late_as_possible">${projectT('project-constraint-alap', 'As late as possible')}</option>
                        <option value="start_no_earlier_than">${projectT('project-constraint-snet', 'Start no earlier than')}</option>
                        <option value="start_no_later_than">${projectT('project-constraint-snlt', 'Start no later than')}</option>
                        <option value="finish_no_earlier_than">${projectT('project-constraint-fnet', 'Finish no earlier than')}</option>
                        <option value="finish_no_later_than">${projectT('project-constraint-fnlt', 'Finish no later than')}</option>
                        <option value="must_start_on">${projectT('project-constraint-mso', 'Must start on')}</option>
                        <option value="must_finish_on">${projectT('project-constraint-mfo', 'Must finish on')}</option>
                    </select>
                </div>
                <div class="form-group">
                    <label for="new-task-constraint-date">${projectT('project-task-constraint-date', 'Constraint date')}</label>
                    <input type="date" id="new-task-constraint-date" class="form-input" />
                </div>
                <div class="form-group">
                    <label for="new-task-deadline">${projectT('project-task-deadline', 'Deadline')}</label>
                    <input type="date" id="new-task-deadline" class="form-input" />
                </div>
                <div class="form-actions" style="display:flex;gap:0.5rem;margin-top:1rem">
                    <button class="btn-cancel" onclick="closeNewTaskForm()">${projectT('action-cancel', 'Cancel')}</button>
                    <button class="btn-primary" onclick="createTask()">${projectT('project-task-form-create', 'Create Task')}</button>
                </div>
            </div>
        </div>
    `;
}

function closeNewTaskForm() {
    const modal = document.getElementById('project-modal');
    if (modal) modal.innerHTML = '';
}

function closeProjectModal() {
    const modal = document.getElementById('project-modal');
    if (modal) modal.innerHTML = '';
}

function projectToday() {
    if (window.GBDateTime && window.GBDateTime.dateOnly) return window.GBDateTime.dateOnly(new Date());
    var d = new Date();
    var pad = function (n) { return String(n).padStart(2, '0'); };
    return d.getFullYear() + '-' + pad(d.getMonth() + 1) + '-' + pad(d.getDate());
}

async function createProjectFromForm() {
    const nameEl = document.getElementById('new-project-name');
    if (!nameEl) return;
    const name = nameEl.value.trim();
    if (!name) { projectAlert(projectT('project-name-required', 'Please enter a project name')); return; }

    const startEl = document.getElementById('new-project-start');
    const endEl = document.getElementById('new-project-end');
    const descEl = document.getElementById('new-project-description');
    const start = (startEl && startEl.value) || projectToday();
    const end = endEl ? (endEl.value || null) : null;

    try {
        const resp = await fetch('/api/projects', {
            method: 'POST',
            headers: projectCsrfHeaders({ 'Content-Type': 'application/json' }),
            body: JSON.stringify({
                name: name,
                description: descEl ? (descEl.value.trim() || null) : null,
                start_date: start,
                end_date: end
            })
        });
        if (resp.ok) {
            closeProjectModal();
            loadProjectList();
        } else {
            projectAlert(projectT('project-create-failed', 'Failed to create project: ' + resp.status, { error: resp.status }));
        }
    } catch (e) {
        projectAlert(projectT('project-error', 'Error: ' + e.message, { error: e.message }));
    }
}

async function createTask() {
    if (typeof projectIsLoaded === 'function' && !projectIsLoaded()) {
        projectAlert(projectT('project-not-loaded', 'Wait for the project to finish loading, then try again.'));
        return;
    }
    const nameEl = document.getElementById('new-task-name');
    if (!nameEl) return;
    const name = nameEl.value.trim();
    if (!name) { projectAlert(projectT('project-task-name-required', 'Please enter a task name')); return; }

    const startEl = document.getElementById('new-task-start');
    const endEl = document.getElementById('new-task-end');
    const start = (startEl && startEl.value) || projectToday();
    const typeEl = document.getElementById('new-task-type');
    const isMilestone = !!(typeEl && typeEl.value === 'milestone');
    const end = isMilestone ? start : (endEl ? endEl.value : '');
    const modeEl = document.getElementById('new-task-mode');
    const constraintEl = document.getElementById('new-task-constraint');
    const constraintDateEl = document.getElementById('new-task-constraint-date');
    const deadlineEl = document.getElementById('new-task-deadline');
    // #4277 — task dates are inclusive working days: Friday 4 Sep through
    // Monday 7 Sep is two working days on a Mon–Fri calendar, not four civil
    // days. Use the project calendar (weekends, holidays and working week).
    const settings = (currentProjectData && currentProjectData.settings) || {};
    const scheduleApi = window.GBProjectSchedule;
    let duration_days = 1;
    if (isMilestone) {
        duration_days = 0;
    } else if (scheduleApi && typeof scheduleApi.workingDurationDays === 'function' && end) {
        duration_days = scheduleApi.workingDurationDays(start, end, {
            working_days: settings.working_days || settings.workingDays,
            holidays: settings.holidays,
            hours_per_day: settings.hours_per_day != null ? settings.hours_per_day : settings.hoursPerDay,
            working_windows: settings.working_windows || settings.workingWindows,
            calendar_exceptions: settings.calendar_exceptions || settings.calendarExceptions
        });
        if (!duration_days) duration_days = 1;
    } else if (scheduleApi && typeof scheduleApi.inclusiveDurationDays === 'function') {
        duration_days = scheduleApi.inclusiveDurationDays(start, end || start);
    }

    try {
        const payload = {
            name: name,
            start_date: start,
            duration_days: duration_days,
            task_type: isMilestone ? 'milestone' : 'task',
            is_milestone: isMilestone
        };
        if (modeEl && modeEl.value) payload.task_mode = modeEl.value;
        if (constraintEl && constraintEl.value) payload.constraint_type = constraintEl.value;
        if (constraintDateEl && constraintDateEl.value) payload.constraint_date = constraintDateEl.value;
        if (deadlineEl && deadlineEl.value) payload.deadline = deadlineEl.value;
        const resp = await fetch(`/api/projects/${currentProjectId}/tasks`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(typeof projectMutationBody === 'function'
                ? projectMutationBody(payload) : payload)
        });
        if (resp.ok) {
            closeNewTaskForm();
            loadProjectData(currentProjectId);
        } else {
            let data = null;
            if (typeof resp.text === 'function') {
                try { const text = await resp.text(); data = text ? JSON.parse(text) : null; } catch (e) { data = null; }
            }
            const conflict = typeof projectIsConflict === 'function'
                ? projectIsConflict(resp.status, data)
                : resp.status === 409;
            projectAlert(conflict && typeof projectConflictMessage === 'function'
                ? projectConflictMessage(data)
                : projectT('project-create-task-failed', 'Failed to create task'));
        }
    } catch (e) {
        projectAlert(projectT('project-error', 'Error: ' + e.message, { error: e.message }));
    }
}

/* ── Project list request lifecycle (#3768) ──────────────────────────────
 * The sidebar list is a live region. Busy applies only while the newest
 * request for the current window is outstanding: every settled state clears
 * aria-busy, and a delayed earlier query can neither replace a newer query's
 * rows nor clear that newer request's busy state. Closing Project swaps the
 * list element, so an old request can never settle the next window's list.
 */
var projectListRequestSeq = 0;
var projectListRequestCurrent = null;

function projectListEsc(value) {
    return String(value == null ? '' : value)
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
        .replace(/'/g, '&#39;');
}

function projectListText(key, fallback) {
    return typeof projectT === 'function' ? projectT(key, fallback) : fallback;
}

function beginProjectListRequest(container, query) {
    projectListRequestSeq += 1;
    projectListRequestCurrent = {
        id: projectListRequestSeq,
        container: container,
        query: typeof query === 'string' ? query : ''
    };
    container.setAttribute('aria-busy', 'true');
    return projectListRequestCurrent;
}

function isCurrentProjectListRequest(request) {
    return !!request && request === projectListRequestCurrent &&
        document.getElementById('project-list') === request.container;
}

function clearProjectListBusy(request) {
    if (request && request.container && typeof request.container.setAttribute === 'function') {
        request.container.setAttribute('aria-busy', 'false');
    }
}

/* #3768 — exactly one live region may carry each result. The list container is
 * the persistent polite region for loading, empty and rows; a failure is an
 * assertive alert child, so the container is switched off first and the same
 * text is never carried by two live regions (a structural double
 * announcement). */
function announceProjectListState(container, mode) {
    container.setAttribute('aria-live', mode === 'alert' ? 'off' : 'polite');
}

function bindProjectListAction(request, selector, handler) {
    var button = request.container.querySelector(selector);
    if (button && typeof button.addEventListener === 'function') {
        button.addEventListener('click', function (event) {
            if (event && typeof event.preventDefault === 'function') event.preventDefault();
            handler();
        });
    }
    return button;
}

function renderProjectListLoading(container) {
    announceProjectListState(container, 'status');
    container.innerHTML = '<div class="loading-placeholder">' +
        projectListEsc(projectListText('project-loading-projects', 'Loading projects...')) + '</div>';
}

function renderProjectListEmpty(container) {
    announceProjectListState(container, 'status');
    container.innerHTML = '<div class="empty-state-inline project-list-state">' +
        projectListEsc(projectListText('project-list-empty', 'No projects found')) + '</div>';
}

function renderProjectListError(request, messageKey, fallback, unauthorized) {
    var container = request.container;
    var label = unauthorized
        ? projectListText('project-list-sign-in', 'Sign in')
        : projectListText('project-list-retry', 'Retry');
    var actionClass = unauthorized ? 'project-list-sign-in' : 'project-list-retry';
    announceProjectListState(container, 'alert');
    container.innerHTML =
        '<div class="empty-state-inline project-list-state project-list-error' +
            (unauthorized ? ' project-list-unauthorized' : '') +
            '" role="alert" aria-live="assertive" aria-atomic="true">' +
            '<p>' + projectListEsc(projectListText(messageKey, fallback)) + '</p>' +
            '<button type="button" class="btn-secondary ' + actionClass + '">' +
                projectListEsc(label) + '</button>' +
        '</div>';
    if (unauthorized) {
        bindProjectListAction(request, '.project-list-sign-in', projectListSignIn);
    } else {
        bindProjectListAction(request, '.project-list-retry', function () {
            loadProjectList(request.query);
        });
    }
}

function renderProjectListRows(container, projects) {
    announceProjectListState(container, 'status');
    var html = '';
    for (const p of projects) {
        const id = projectListEsc(p.id);
        html += `
            <div class="project-list-item" onclick="selectProject('${id}')">
                <div class="project-item-name">${projectListEsc(p.name || 'Unnamed')}</div>
                <div class="project-item-meta">${projectListEsc(p.status || 'Active')}${p.organization_name ? ' · ' + projectListEsc(p.organization_name) : ''}</div>
            </div>
        `;
    }
    container.innerHTML = html;
}

function projectListSignIn() {
    var url = '/login';
    if (window.GBAuthGuard && typeof window.GBAuthGuard.loginUrl === 'function') {
        url = window.GBAuthGuard.loginUrl();
    } else if (window.GB_LOGIN_URL) {
        var here = window.location
            ? (window.location.pathname || '') + (window.location.search || '') + (window.location.hash || '')
            : '';
        url = window.GB_LOGIN_URL + (here ? '?return_to=' + encodeURIComponent(here) : '');
    }
    window.location.href = url;
}

async function loadProjectList(query) {
    const container = document.getElementById('project-list');
    if (!container) return;

    const request = beginProjectListRequest(container, query);
    renderProjectListLoading(container);

    try {
        const url = query ? `/api/projects?q=${encodeURIComponent(query)}` : '/api/projects';
        const resp = await fetch(url);
        if (!isCurrentProjectListRequest(request)) return;

        if (resp.status === 401 || resp.status === 403) {
            renderProjectListError(request, 'project-list-session-expired',
                'Your session expired. Sign in to view projects.', true);
            clearProjectListBusy(request);
            return;
        }
        if (!resp.ok) {
            renderProjectListError(request, 'project-list-load-failed', 'Failed to load projects', false);
            clearProjectListBusy(request);
            return;
        }

        const projects = await resp.json();
        if (!isCurrentProjectListRequest(request)) return;

        if (!projects || projects.length === 0) {
            renderProjectListEmpty(container);
        } else {
            renderProjectListRows(container, projects);
        }
        clearProjectListBusy(request);
    } catch (e) {
        if (!isCurrentProjectListRequest(request)) return;
        renderProjectListError(request, 'project-list-error', 'Error loading projects', false);
        clearProjectListBusy(request);
    } finally {
        // This is the last word on the request's own busy state: success,
        // HTTP failure and thrown errors all pass through here.
        if (isCurrentProjectListRequest(request)) {
            request.container.setAttribute('aria-busy', 'false');
        }
    }
}

(function(){ var __cb = function() {
    renderGantt(currentTasks, currentZoom);
    loadProjectList();
    if (window.ProjectNavigation && typeof window.ProjectNavigation.boot === "function") {
        window.ProjectNavigation.boot();
    }
}; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
