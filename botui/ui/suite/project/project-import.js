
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
        const resp = await fetch(`/api/tasks/${taskId}/dependencies/remove`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ predecessor_id: predecessorId })
        });
        if (resp.ok) {
            await loadProjectData(currentProjectId);
            showTaskDetail(taskId);
        } else {
            projectAlert(projectT('project-dependency-remove-failed', 'Failed to remove dependency'));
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
        const resp = await fetch(`/api/tasks/${taskId}/progress`, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ percent_complete: requested })
        });
        // A newer edit for this task owns the UI now; a late failure from an
        // older write must not undo the newer acknowledgement.
        if (taskProgressEditSeq[String(taskId)] !== seq) return;
        if (!resp.ok) throw new Error('HTTP ' + resp.status);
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
    button.className = action === 'xml' ? 'btn-secondary' : 'btn-cancel';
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
    const name = String((file && file.name) || '').toLowerCase();
    const type = String((file && file.type) || '').toLowerCase();
    return /\.mpp$/.test(name) || type === 'application/vnd.ms-project';
}

function projectImportLooksUnsupportedMpp(detail) {
    return /\.mpp|\bmpp\d|mpp_unsupported|microsoft project/i.test(String(detail || ''));
}

async function handleImportFile(input) {
    const file = input.files && input.files[0];
    if (!file) return;

    if (projectImportIsNativeMpp(file) && input.getAttribute('data-allow-mpp') !== '1') {
        input.value = '';
        showUnsupportedMppImportNotice();
        return;
    }

    const form = new FormData();
    form.append('file', file);

    try {
        const resp = await fetch('/api/projects/import', { method: 'POST', body: form });
        if (resp.ok) {
            const result = await resp.json();
            input.value = '';
            hideProjectImportNotice();
            if (result.warnings && result.warnings.length) {
                projectAlert(projectImportWarningText(result), projectT('project-import-warnings-title', 'Import warnings'));
            }
            loadProjectList();
            if (result.project && result.project.id) {
                selectProject(result.project.id);
            }
        } else {
            const err = await resp.json().catch(() => ({}));
            input.value = '';
            if (projectImportLooksUnsupportedMpp(err.error)) {
                showUnsupportedMppImportNotice(err.error);
            } else {
                showProjectImportNotice(
                    projectT('project-import-failed', 'Import failed: {error}', { error: err.error || resp.status }),
                    [{
                        label: projectT('action-cancel', 'Cancel'),
                        action: 'cancel',
                        onClick: hideProjectImportNotice
                    }]
                );
            }
        }
    } catch (e) {
        input.value = '';
        showProjectImportNotice(
            projectT('project-error', 'Error: {error}', { error: e.message }),
            [{
                label: projectT('action-cancel', 'Cancel'),
                action: 'cancel',
                onClick: hideProjectImportNotice
            }]
        );
    }
}

async function exportProject(format) {
    if (!currentProjectId) { projectAlert(projectT('project-select-project-first', 'Select a project first')); return; }
    if (typeof projectIsLoaded === 'function' && !projectIsLoaded()) {
        projectAlert(projectT('project-not-loaded', 'Wait for the project to finish loading, then try again.'));
        return;
    }
    const fmt = format || 'xml';
    try {
        const resp = await fetch(`/api/projects/${currentProjectId}/export?format=${fmt}`);
        if (!resp.ok) {
            projectAlert(projectT('project-export-failed', 'Export failed: ' + resp.status, { error: resp.status }));
            return;
        }
        const blob = await resp.blob();
        const name = (currentProjectData && (currentProjectData.name || 'project')) || 'project';
        const url = URL.createObjectURL(blob);
        const a = document.createElement('a');
        a.href = url;
        a.download = name + '.' + (fmt === 'mpp' ? 'xml' : fmt);
        document.body.appendChild(a);
        a.click();
        a.remove();
        URL.revokeObjectURL(url);
    } catch (e) {
        projectAlert(projectT('project-error', 'Error: ' + e.message, { error: e.message }));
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
                <h3>New Task</h3>
                <div class="form-group">
                    <label>Task Name</label>
                    <input type="text" id="new-task-name" class="form-input" placeholder="Enter task name" />
                </div>
                <div class="form-group">
                    <label>Start Date</label>
                    <input type="date" id="new-task-start" class="form-input" />
                </div>
                <div class="form-group">
                    <label>End Date</label>
                    <input type="date" id="new-task-end" class="form-input" />
                </div>
                <div class="form-actions" style="display:flex;gap:0.5rem;margin-top:1rem">
                    <button class="btn-cancel" onclick="closeNewTaskForm()">Cancel</button>
                    <button class="btn-primary" onclick="createTask()">Create Task</button>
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
            headers: { 'Content-Type': 'application/json' },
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
    const end = endEl ? endEl.value : '';
    // #3745 — task dates are inclusive: Jan 5 through Jan 7 is a 3-day task.
    const duration_days = window.GBProjectSchedule &&
        typeof window.GBProjectSchedule.inclusiveDurationDays === 'function'
        ? window.GBProjectSchedule.inclusiveDurationDays(start, end || start)
        : 1;

    try {
        const resp = await fetch(`/api/projects/${currentProjectId}/tasks`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
                name: name,
                start_date: start,
                duration_days: duration_days
            })
        });
        if (resp.ok) {
            closeNewTaskForm();
            loadProjectData(currentProjectId);
        } else {
            projectAlert(projectT('project-create-task-failed', 'Failed to create task'));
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
    const params = window.__gbAppParams__ || {};
    if (params.project_id) {
        const target = params.project_id;
        let tries = 0;
        const tryOpen = () => {
            if (typeof selectProject === "function") { selectProject(target); }
            if (tries++ < 15) { setTimeout(tryOpen, 500); }
        };
        setTimeout(tryOpen, 400);
    }
}; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
