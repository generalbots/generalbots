if (window.GBAppLifecycle) GBAppLifecycle.begin("project");
var currentView = 'gantt';
var currentZoom = 'week';
function projectT(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
}
// #4273 — every project mutation carries the last acknowledged revision so the
// server can reject a stale edit with a comparison instead of overwriting a
// newer committed plan. A rejected edit keeps the current plan intact.
function projectRevision() {
    var project = currentProjectData ||
        (typeof window !== 'undefined' ? window.currentProjectData : null);
    if (!project || project.revision == null) return null;
    var value = Number(project.revision);
    return isFinite(value) ? value : null;
}
function projectMutationBody(payload) {
    var body = Object.assign({}, payload || {});
    if (body.base_revision == null) {
        var revision = projectRevision();
        if (revision != null) body.base_revision = revision;
    }
    return body;
}
function projectIsConflict(status, data) {
    return status === 409 || !!(data && data.code === 'revision_conflict');
}
function projectConflictMessage(data) {
    var message = projectT('project-edit-conflict',
        'The project changed elsewhere. Your draft is kept; reload before saving.');
    if (data && data.expected_revision != null && data.current_revision != null) {
        message += ' ' + projectT('project-edit-conflict-revisions',
            'Expected revision ' + data.expected_revision + ', current revision ' + data.current_revision + '.',
            { expected: data.expected_revision, current: data.current_revision });
    }
    return message;
}
function projectReadError(resp) {
    return resp.text().then(function (text) {
        var data = null;
        try { data = text ? JSON.parse(text) : null; } catch (error) { data = null; }
        return { ok: resp.ok, status: resp.status, data: data };
    });
}

function projectAlert(message, title) {
    if (window.GBModal && typeof window.GBModal.alert === 'function') {
        window.GBModal.alert(message, title || projectT('project-alert-title', 'Project'));
    } else if (window.GBToasts && typeof window.GBToasts.show === 'function') {
        window.GBToasts.show(title || projectT('project-alert-title', 'Project'), String(message), 'error');
    } else {
        console.error(title || 'Project', message);
    }
}

var currentProjectId = null;
var currentProjectData = null;
var currentContractualMilestoneId = null;
var projectLoadGeneration = 0;
var taskNameCache = {};
var currentTasks = [];
var currentTasksLoaded = false;
var projectLoadFailure = null;
var currentProjectAnalysis = null;
var resourceById = {};
var resourceReadGeneration = 0;

// #4272 — resolve the milestone the contract commits to. Prefer an explicit
// project setting, then a task marked as contractual, then a dated milestone
// deadline; the resource-load preview consumes this id instead of guessing.
function resolveContractualMilestoneId(project, tasks) {
    if (!project) return null;
    const settings = project.settings || {};
    const explicit = project.contractual_milestone_id || project.contractualMilestoneId ||
        settings.contractual_milestone_id || settings.contractualMilestoneId || null;
    if (explicit) return String(explicit);
    const list = Array.isArray(tasks) ? tasks : [];
    const marked = list.find((task) => task && (task.contractual_milestone || task.contractualMilestone ||
        task.is_contractual_milestone || task.isContractualMilestone ||
        (task.meta && (task.meta.contractual_milestone || task.meta.contractualMilestone))));
    if (marked) return String(marked.id);
    const dated = list.find((task) => task && (task.is_milestone || task.isMilestone ||
        String(task.task_type || task.taskType || '').toLowerCase() === 'milestone') &&
        (task.deadline || (task.meta && task.meta.deadline)));
    return dated ? String(dated.id) : null;
}

// Edit and export may only act on a project whose load actually finished.
// #3786 — the task list is required: a header alone is not a loaded schedule.
function projectIsLoaded() {
    return !!(currentProjectId && currentProjectData && currentTasksLoaded &&
        String(currentProjectData.id || '') === String(currentProjectId));
}

function setProjectActionsEnabled(enabled) {
    const addBtn = document.getElementById('add-task-btn');
    if (addBtn) addBtn.disabled = !enabled;
    const exportBtn = document.getElementById('project-export-btn');
    if (exportBtn) exportBtn.disabled = !enabled;
    const commentsBtn = document.getElementById('projectCommentsBtn');
    if (commentsBtn) commentsBtn.disabled = !enabled;
    // #3749 — the phone More menu offers the same Export action.
    const menuExportBtn = document.getElementById('project-export-menu-btn');
    if (menuExportBtn) menuExportBtn.disabled = !enabled;
    const originalExportBtn = document.getElementById('project-export-original-menu-btn');
    if (originalExportBtn) {
        originalExportBtn.disabled = !enabled;
        if (!enabled) {
            originalExportBtn.hidden = true;
            window.__projectExportOriginalInfo = null;
        }
    }
    const preservedExportBtn = document.getElementById('project-export-preserved-menu-btn');
    if (preservedExportBtn) {
        preservedExportBtn.disabled = !enabled;
        if (!enabled) preservedExportBtn.hidden = true;
    }
    const mppExportBtn = document.getElementById('project-export-mpp-menu-btn');
    if (mppExportBtn && !enabled) {
        mppExportBtn.disabled = true;
        mppExportBtn.hidden = true;
    }
    const fitBtn = document.getElementById('fit-gantt-btn');
    if (fitBtn) fitBtn.disabled = !enabled;
}

function taskLoadErrorMarkup(projectId, messageKey, fallback) {
    const id = String(projectId == null ? '' : projectId).replace(/\\/g, '\\\\').replace(/'/g, "\\'");
    return '<div class="task-load-error" role="alert">' +
        '<span role="status">' + projectT(messageKey, fallback) + '</span>' +
        '<button type="button" class="btn-secondary" onclick="retryProjectTasks(\'' + id + '\')">' +
        projectT('action-retry', 'Retry') + '</button>' +
        '</div>';
}

function renderTaskLoadingState() {
    const loading = '<div class="empty-state-inline" role="status">' +
        projectT('project-loading-tasks', 'Loading tasks…') + '</div>';
    ['gantt-table-body', 'gantt-chart-body', 'list-container', 'timeline-container',
        'board-tasks-not-started', 'board-tasks-in-progress', 'board-tasks-completed'
    ].forEach((id) => {
        const container = document.getElementById(id);
        if (container) container.innerHTML = loading;
    });
    const header = document.getElementById('gantt-timeline-header');
    if (header) {
        header.innerHTML = '';
        header.style.width = '';
    }
    const chart = document.getElementById('gantt-chart-body');
    if (chart) chart.style.width = '';
    const resources = document.getElementById('resource-container');
    if (resources) {
        resources.innerHTML = '<div class="empty-state-inline" role="status">' +
            projectT('project-loading-resources', 'Loading resources…') + '</div>';
    }
}

// #3786 — an explicit, retryable state shared by Gantt, list, board and
// timeline. It never claims the project has zero tasks and never leaves the
// previous project's rows interactive.
function showTaskLoadError(project, projectId, generation, messageKey, fallback) {
    if (generation !== projectLoadGeneration) return;
    if (String(projectId) !== String(currentProjectId)) return;

    currentProjectData = null;
    currentTasksLoaded = false;
    currentTasks = [];
    currentProjectAnalysis = null;
    resourceById = {};
    setProjectActionsEnabled(false);
    renderProjectHeader(project || null, []);

    const error = taskLoadErrorMarkup(projectId, messageKey || 'project-tasks-load-failed',
        fallback || 'Could not load this project\'s tasks.');
    ['gantt-table-body', 'gantt-chart-body', 'list-container', 'timeline-container',
        'board-tasks-not-started', 'board-tasks-in-progress', 'board-tasks-completed'
    ].forEach((id) => {
        const container = document.getElementById(id);
        if (container) container.innerHTML = error;
    });
    const header = document.getElementById('gantt-timeline-header');
    if (header) {
        header.innerHTML = '';
        header.style.width = '';
    }
    const chart = document.getElementById('gantt-chart-body');
    if (chart) chart.style.width = '';

    // Resources are an optional read; let that view report its own state.
    renderResourceView();
}

function retryProjectTasks(projectId) {
    if (!currentProjectId) return;
    if (projectId != null && String(projectId) !== String(currentProjectId)) return;
    return loadProjectData(currentProjectId);
}

function switchView(view) {
    currentView = view;

    document.querySelectorAll('.view-btn').forEach(btn => {
        btn.classList.toggle('active', btn.dataset.view === view);
    });

    document.querySelectorAll('.view-container').forEach(container => {
        container.classList.toggle('active', container.id === `${view}-view`);
    });

    var viewSelect = document.getElementById('project-view-select');
    if (viewSelect && viewSelect.value !== view) viewSelect.value = view;

    // #3749 — the phone view picker mirrors every switch, including the
    // default list view applied at boot.
    if (window.ProjectMobile && typeof window.ProjectMobile.syncView === 'function') {
        window.ProjectMobile.syncView(view);
    }
    if (view === 'variance' && window.ProjectTrackingUI && typeof window.ProjectTrackingUI.renderVariance === 'function') {
        window.ProjectTrackingUI.renderVariance();
    }
    if (view === 'earned-value' && window.ProjectTrackingUI && typeof window.ProjectTrackingUI.renderEarnedValue === 'function') {
        window.ProjectTrackingUI.renderEarnedValue();
    }
    if (view === 'resource' && typeof renderResourceView === 'function' && currentProjectId) {
        renderResourceView();
    }
}

function zoomGantt(level) {
    currentZoom = level;

    document.querySelectorAll('.zoom-btn[data-zoom]').forEach(btn => {
        btn.classList.toggle('active', btn.dataset.zoom === level);
    });

    renderGantt(currentTasks, currentZoom);
}

function toggleCriticalPath() {
    const show = document.getElementById('show-critical').checked;
    // #3745 — criticality is styling, never a visibility filter: every task
    // stays in the chart and only the outline/marker is switched off.
    const body = document.getElementById('gantt-chart-body');
    if (body) body.setAttribute('data-show-critical', show ? 'true' : 'false');
}

function toggleMilestones() {
    applyGanttFilters();
}

function fitGanttToScreen() {
    const container = document.querySelector('.gantt-chart');
    if (!container) return;
    if (!currentTasks || !currentTasks.length) {
        projectAlert(projectT('project-fit-empty', 'Load a project with tasks before fitting the schedule.'));
        return;
    }
    const range = typeof ganttDateRange === 'function' ? ganttDateRange(currentTasks) : null;
    const scales = ['day', 'week', 'month', 'quarter'];
    const widths = window.GANTT_PX_PER_DAY || { day: 42, week: 18, month: 6, quarter: 2 };
    const measured = typeof container.getBoundingClientRect === 'function'
        ? container.getBoundingClientRect().width : 0;
    const available = Math.max(1, container.clientWidth || measured || 1);
    let chosen = 'quarter';
    if (range) {
        for (let i = 0; i < scales.length; i += 1) {
            if (range.days * (widths[scales[i]] || 1) <= available) {
                chosen = scales[i];
                break;
            }
        }
    }
    zoomGantt(chosen);
    container.scrollLeft = 0;
}

function applyGanttFilters() {
    const critical = document.getElementById('show-critical');
    const milestones = document.getElementById('show-milestones');
    const body = document.getElementById('gantt-chart-body');
    if (body && critical) body.setAttribute('data-show-critical', critical.checked ? 'true' : 'false');
    document.querySelectorAll('.gantt-milestone').forEach(ms => {
        ms.style.display = !milestones || milestones.checked ? '' : 'none';
    });
}

function toggleDetailsPanel() {
    const panel = document.getElementById('details-panel');
    if (!panel) return;
    panel.classList.toggle('collapsed');
    // #3749 — keep the phone sheet's aria-expanded and scrim in sync.
    if (window.ProjectMobile && typeof window.ProjectMobile.syncDetails === 'function') {
        window.ProjectMobile.syncDetails();
    }
}

function loadProjectStatusReason(status) {
    if (status === 401 || status === 403) return 'inaccessible';
    if (status === 404) return 'removed';
    if (status === 410) return 'archived';
    return 'failed';
}

async function loadProjectData(projectId, options) {
    // #3362 — a slow response for project A must not render over project B
    // (or authorize Edit/Export while A was denied). Only the latest selection
    // may commit.
    // #3786 — stage the header and task rows locally and commit only once the
    // required task list has loaded as an array. A failed task read is an
    // error state, not an empty plan.
    const generation = ++projectLoadGeneration;
    projectLoadFailure = null;
    resourceReadGeneration += 1;
    currentProjectId = projectId;
    currentProjectData = null;
    currentContractualMilestoneId = null;
    currentTasksLoaded = false;
    currentTasks = [];
    currentProjectAnalysis = null;
    resourceById = {};
    taskNameCache = {};
    if (window.ProjectGanttGeometryRender) window.ProjectGanttGeometryRender.clear();
    const appRoot = document.querySelector('.project-app');
    if (appRoot) appRoot.classList.add('has-project');
    setProjectActionsEnabled(false);
    renderTaskLoadingState();

    let phase = 'project';
    let stagedProject = null;

    try {
        const resp = await fetch(`/api/projects/${projectId}`);
        if (generation !== projectLoadGeneration) return;
        if (!resp.ok) {
            projectLoadFailure = { projectId: String(projectId), status: resp.status, reason: loadProjectStatusReason(resp.status) };
            projectAlert(projectT('project-load-failed', 'Could not load the selected project.'));
            showTaskLoadError(null, projectId, generation,
                'project-load-failed', 'Could not load the selected project.');
            return;
        }
        stagedProject = await resp.json();
        if (generation !== projectLoadGeneration) return;
        if (!stagedProject || String(stagedProject.id || '') !== String(projectId)) {
            throw new Error('project id mismatch');
        }
        if (stagedProject.archived_at || stagedProject.archived === true || stagedProject.archived === 'true') {
            projectLoadFailure = { projectId: String(projectId), status: 200, reason: 'archived' };
            showTaskLoadError(null, projectId, generation,
                'project-load-failed', 'Could not load the selected project.');
            return;
        }

        phase = 'tasks';
        const tasksResp = await fetch(`/api/projects/${projectId}/tasks`);
        if (generation !== projectLoadGeneration) return;
        if (!tasksResp.ok) {
            projectLoadFailure = { projectId: String(projectId), status: tasksResp.status, reason: loadProjectStatusReason(tasksResp.status) };
            showTaskLoadError(stagedProject, projectId, generation,
                'project-tasks-load-failed', 'Could not load this project\'s tasks.');
            return;
        }

        let tasks;
        try {
            tasks = await tasksResp.json();
        } catch (invalidJson) {
            if (generation !== projectLoadGeneration) return;
            projectLoadFailure = { projectId: String(projectId), status: tasksResp.status, reason: 'failed' };
            showTaskLoadError(stagedProject, projectId, generation,
                'project-tasks-load-failed', 'Could not load this project\'s tasks.');
            return;
        }
        // Recheck the generation after parsing JSON, not just after the fetch.
        if (generation !== projectLoadGeneration) return;
        if (!Array.isArray(tasks)) {
            projectLoadFailure = { projectId: String(projectId), status: tasksResp.status, reason: 'failed' };
            showTaskLoadError(stagedProject, projectId, generation,
                'project-tasks-load-failed', 'Could not load this project\'s tasks.');
            return;
        }

        // Resources are optional and must not turn into a task-load failure.
        phase = 'resources';
        let resources = [];
        try {
            const resResp = await fetch(`/api/projects/${projectId}/resources`);
            if (generation !== projectLoadGeneration) return;
            if (resResp.ok) {
                const parsedResources = await resResp.json();
                if (generation !== projectLoadGeneration) return;
                if (Array.isArray(parsedResources)) resources = parsedResources;
            }
        } catch (resourceError) {
            if (generation !== projectLoadGeneration) return;
            console.warn('Failed to load project resources:', resourceError);
        }

        // #3745 — the computed schedule (late dates, float, elapsed span) is an
        // optional read: a failure keeps the task views and the local schedule.
        let analysis = null;
        try {
            const analysisResp = await fetch(`/api/projects/${projectId}/critical-path`);
            if (generation !== projectLoadGeneration) return;
            if (analysisResp.ok) {
                const parsedAnalysis = await analysisResp.json();
                if (generation !== projectLoadGeneration) return;
                if (parsedAnalysis && Array.isArray(parsedAnalysis.float_analysis)) {
                    analysis = parsedAnalysis;
                }
            }
        } catch (analysisError) {
            if (generation !== projectLoadGeneration) return;
            console.warn('Failed to load project analysis:', analysisError);
        }

        // #4717 — additive validated Gantt geometry is an optional read. A failed
        // or malformed response keeps the legacy Gantt renderer as the fallback.
        let timelineView = null;
        try {
            if (window.ProjectGanttGeometryRender && typeof window.ProjectGanttGeometryRender.fetchTimeline === 'function') {
                timelineView = await window.ProjectGanttGeometryRender.fetchTimeline(projectId);
                if (generation !== projectLoadGeneration) return;
            }
        } catch (timelineError) {
            if (generation !== projectLoadGeneration) return;
            console.warn('Failed to load project timeline geometry:', timelineError);
        }

        // Commit the staged project and rows only after every required read
        // completed, then paint every view.
        currentProjectData = stagedProject;
        currentContractualMilestoneId = resolveContractualMilestoneId(stagedProject, tasks);
        currentTasksLoaded = true;
        currentProjectAnalysis = analysis;
        resources.forEach((r) => {
            // Resource reads are optional. Ignore malformed entries instead of
            // letting one null/missing-id row abort an otherwise valid project load.
            if (!r || typeof r !== 'object' || r.id == null || r.id === '') return;
            resourceById[r.id] = r.name || r.email || r.id;
        });

        tasks.forEach((t) => { taskNameCache[t.id] = t.name || t.title || t.id; });
        currentTasks = tasks;
        if (window.ProjectGanttGeometryRender) {
            window.ProjectGanttGeometryRender.applyTimeline(projectId, timelineView, tasks);
        }
        setProjectActionsEnabled(true);
        // Refresh the capability gated native-save entry after the selected
        // project has loaded. This also serves desktop; mobile refreshes it
        // when opening the More menu, but desktop has no such menu lifecycle.
        if (typeof window.refreshProjectExportMppAction === 'function') {
            window.refreshProjectExportMppAction();
        }

        renderProjectHeader(currentProjectData, tasks);
        renderGanttTable(tasks);
        renderGantt(tasks, currentZoom);
        renderListView(tasks);
        renderBoardView(tasks);
        renderTimelineView(tasks);
        renderResourceView();
        if (typeof window.syncProjectScheduleDirection === "function") window.syncProjectScheduleDirection();
        if (window.ProjectTrackingUI) window.ProjectTrackingUI.refresh();
        if (window.ProjectStatusPanel) window.ProjectStatusPanel.render();
        bindProjectCommentsBadge();
        if (window.ProjectNavigation && typeof window.ProjectNavigation.afterLoad === 'function') {
            window.ProjectNavigation.afterLoad(projectId, options || {});
        }
    } catch (e) {
        if (generation !== projectLoadGeneration) return;
        console.error('Failed to load project data:', e);
        if (phase === 'tasks') {
            projectLoadFailure = { projectId: String(projectId), status: 0, reason: 'failed' };
            showTaskLoadError(stagedProject, projectId, generation,
                'project-tasks-load-failed', 'Could not load this project\'s tasks.');
            return;
        }
        projectLoadFailure = { projectId: String(projectId), status: 0, reason: 'failed' };
        projectAlert(projectT('project-load-failed', 'Could not load the selected project.'));
        showTaskLoadError(null, projectId, generation,
            'project-load-failed', 'Could not load the selected project.');
    }
}

function assigneeNames(task) {
    const ids = task.assigned_to || task.assignedTo || [];
    if (!ids || !ids.length) return '-';
    const names = ids.map((id) => resourceById[id] || id).filter(Boolean);
    return names.length ? names.join(', ') : '-';
}

/* #3745 — duration helpers live in project-analysis.js; keep the standalone
 * views working when that module is not loaded (offline harnesses). */
function projectDurationText(task) {
    if (typeof projectDurationLabel === 'function') return projectDurationLabel(task);
    const value = Number(task && (task.duration_days != null ? task.duration_days : task.durationDays));
    return isFinite(value) && value > 0 ? Math.round(value) + 'd' : '-';
}

function projectAnalysisSection(taskId) {
    return typeof projectAnalysisMarkup === 'function' ? projectAnalysisMarkup(taskId) : '';
}

async function updateProjectStatus(status) {
    if (!currentProjectId || !status) return;
    if (!projectIsLoaded()) return;
    // #3509 — the status panel previews open child tasks before a completion
    // and only writes after acknowledgement; rejected writes keep the project.
    if (window.ProjectStatusPanel && window.ProjectStatusPanel.requestStatus(status)) return;
    try {
        const resp = await fetch(`/api/projects/${currentProjectId}/status`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(projectMutationBody({ status }))
        });
        if (resp.ok) {
            loadProjectData(currentProjectId);
        } else {
            const result = await projectReadError(resp);
            projectAlert(projectIsConflict(result.status, result.data)
                ? projectConflictMessage(result.data)
                : projectT('project-status-rejected',
                    'The status change was rejected: {error}. The project and its tasks are unchanged.',
                    { error: (result.data && result.data.error) || ('HTTP ' + result.status) }));
        }
    } catch (e) {
        console.error('Failed to update project status:', e);
        projectAlert(projectT('project-error', 'Error: ' + (e.message || String(e)), { error: e.message }));
    }
}

function openProjectComments() {
    if (!currentProjectId) return;
    const name = (currentProjectData && (currentProjectData.name || currentProjectData.title)) || 'Project';
    if (typeof GBCollabComments === 'undefined') return;
    GBCollabComments.open({
        resourceType: 'project',
        resourceId: String(currentProjectId),
        includeChildren: true,
        title: 'Comments on ' + name
    });
}

function openProjectTaskComments(taskId) {
    if (typeof GBCollabComments === 'undefined') return;
    const name = taskNameCache[taskId] || 'Task';
    GBCollabComments.open({
        resourceType: 'project:task',
        resourceId: String(taskId),
        title: 'Comments on ' + name
    });
}

function bindProjectCommentsBadge() {
    const btn = document.getElementById('projectCommentsBtn');
    if (!btn || !currentProjectId) return;
    btn.disabled = false;
    if (typeof GBCollabComments === 'undefined') return;
    GBCollabComments.bindBadge(btn, {
        resourceType: 'project',
        resourceId: String(currentProjectId),
        includeChildren: true
    });
}

function selectProject(projectId, options) {
    if (window.ProjectNavigation && typeof window.ProjectNavigation.beforeSelect === 'function') {
        window.ProjectNavigation.beforeSelect(projectId, options || {});
    }
    return loadProjectData(projectId, options || {});
}

function renderProjectHeader(project, tasks) {
    const nameEl = document.getElementById('project-name');
    if (nameEl) nameEl.textContent = project ? (project.name || 'Unnamed Project') : '';

    const statusEl = document.getElementById('project-status');
    const statusText = statusEl && statusEl.querySelector('span:last-child');
    if (statusText) statusText.textContent = project ? (project.status || 'Active') : 'No project selected';

    const statusSelect = document.getElementById('project-status-select');
    if (statusSelect) {
        if (project) {
            statusSelect.value = (project.status || 'active').toLowerCase();
            statusSelect.style.display = '';
        } else {
            statusSelect.style.display = 'none';
        }
    }

    const progressEl = document.getElementById('project-progress');
    if (progressEl && tasks && tasks.length > 0) {
        const completed = tasks.filter(t => t.status === 'Completed' || t.percent_complete === 100).length;
        const pct = Math.round((completed / tasks.length) * 100);
        const workPct = Math.round(tasks.reduce((sum, t) => sum + Number(t.percent_complete != null ? t.percent_complete : (t.percentComplete || 0)), 0) / tasks.length);
        const physical = tasks.some(t => t.physical_percent_complete != null)
            ? Math.round(tasks.reduce((sum, t) => sum + Number(t.physical_percent_complete || 0), 0) / tasks.length)
            : null;
        progressEl.querySelector('.progress-value').textContent = physical != null
            ? `${physical}% ${projectT('project-physical-short', 'phys')} · ${workPct}% ${projectT('project-work-short', 'work')}`
            : `${pct}% (${completed}/${tasks.length})`;
    } else if (progressEl) {
        progressEl.querySelector('.progress-value').textContent = '--';
    }
}

function renderGanttTable(tasks) {
    const body = document.getElementById('gantt-table-body');
    if (!body) return;

    if (!tasks || tasks.length === 0) {
        body.innerHTML = '<div class="empty-state-inline">' + projectT('project-empty-tasks', 'No tasks in this project') + '</div>';
        return;
    }

    if (window.ProjectTaskSheet && typeof window.ProjectTaskSheet.render === 'function') {
        window.ProjectTaskSheet.init();
        if (window.currentTasks !== tasks) window.ProjectTaskSheet.render(tasks);
        return;
    }

    let html = '';
    for (const task of tasks) {
        const statusClass = (task.status || '').toLowerCase().replace(' ', '-');
        html += `
            <div class="gantt-table-row" onclick="showTaskDetail('${task.id}')">
                <div class="col-name">${task.name || ''}</div>
                <div class="col-start">${task.start_date || task.startDate || ''}</div>
                <div class="col-end">${task.end_date || task.endDate || ''}</div>
                <div class="col-duration">${projectDurationText(task)}</div>
                <div class="col-progress"><div class="progress-bar"><div class="progress-fill" style="width:${task.percent_complete || task.percentComplete || 0}%"></div></div></div>
                <div class="col-assignee">${assigneeNames(task)} <button class="row-comment-btn" onclick="event.stopPropagation(); openProjectTaskComments('${task.id}')" title="Comments" data-i18n-title="comments-title" aria-label="Comments" data-i18n-aria-label="comments-title">' + (window.GBIcons ? window.GBIcons.html("message", 14) : "") + '</button></div>
            </div>
        `;
    }
    body.innerHTML = html;
}



function renderListView(tasks) {
    const container = document.getElementById('list-container');
    if (!container) return;

    if (!tasks || tasks.length === 0) {
        container.innerHTML = '<div class="empty-state-inline">' + projectT('project-empty-tasks-found', 'No tasks found') + '</div>';
        return;
    }

    let html = '<table class="task-list-table"><thead><tr><th>' +
        projectT('project-resource-name', 'Name') + '</th><th>' +
        projectT('project-task-status', 'Status') + '</th><th>' +
        projectT('project-col-assignee', 'Assignee') + '</th><th>' +
        projectT('project-col-progress', 'Progress') + '</th><th></th></tr></thead><tbody>';
    for (const task of tasks) {
        const statusKey = (task.status || 'not_started').toLowerCase().replace(' ', '-').replace('_', '-');
        const statusLabel = statusKey === 'completed' ? projectT('learn-completed', 'Completed')
            : statusKey === 'in-progress' ? projectT('status-in-progress', 'In Progress')
                : projectT('project-status-not-started', 'Not Started');
        html += `
            <tr onclick="showTaskDetail('${task.id}')">
                <td>${task.name || ''}</td>
                <td><span class="status-badge status-${statusKey}">${statusLabel}</span></td>
                <td>${assigneeNames(task)}</td>
                <td>${task.percent_complete || task.percentComplete || 0}%</td>
                <td><button class="row-comment-btn" onclick="event.stopPropagation(); openProjectTaskComments('${task.id}')" title="Comments" data-i18n-title="comments-title" aria-label="Comments" data-i18n-aria-label="comments-title">${(window.GBIcons ? window.GBIcons.html("message", 14) : "")}</button></td>
            </tr>
        `;
    }
    html += '</tbody></table>';
    container.innerHTML = html;
}

function renderBoardView(tasks) {
    if (!tasks) tasks = [];

    const notStarted = tasks.filter(t => !t.status || t.status === 'Not Started' || t.status === 'not_started');
    const inProgress = tasks.filter(t => t.status === 'In Progress' || t.status === 'in_progress');
    const completed = tasks.filter(t => t.status === 'Completed' || t.percent_complete === 100 || t.percentComplete === 100);

    renderBoardColumn('board-tasks-not-started', notStarted);
    renderBoardColumn('board-tasks-in-progress', inProgress);
    renderBoardColumn('board-tasks-completed', completed);
}

function renderBoardColumn(containerId, tasks) {
    const container = document.getElementById(containerId);
    if (!container) return;

    if (!tasks || tasks.length === 0) {
        container.innerHTML = '<div class="empty-card"><p>' + projectT('project-empty-tasks-short', 'No tasks') + '</p></div>';
        return;
    }

    let html = '';
    for (const task of tasks) {
        html += `
            <div class="board-card" onclick="showTaskDetail('${task.id}')" draggable="true">
                <div class="card-title">${task.name || ''} <button class="row-comment-btn" onclick="event.stopPropagation(); openProjectTaskComments('${task.id}')" title="Comments" data-i18n-title="comments-title" aria-label="Comments" data-i18n-aria-label="comments-title">${(window.GBIcons ? window.GBIcons.html("message", 14) : "")}</button></div>
                <div class="card-meta">${assigneeNames(task) !== '-' ? '(window.GBIcons ? window.GBIcons.html("user", 14) : "") ' + assigneeNames(task) : ''}</div>
                <div class="card-progress">${task.percent_complete || task.percentComplete || 0}%</div>
            </div>
        `;
    }
    container.innerHTML = html;
}

function renderTimelineView(tasks) {
    const container = document.getElementById('timeline-container');
    if (!container) return;
    if (!tasks || tasks.length === 0) {
        container.innerHTML = '<div class="empty-state-inline">' + projectT('project-empty-tasks', 'No tasks in this project') + '</div>';
        return;
    }

    const sorted = tasks.slice().sort((a, b) =>
        (a.start_date || a.startDate || '').localeCompare(b.start_date || b.startDate || '')
    );
    let html = '<div class="timeline-list">';
    for (const task of sorted) {
        const pct = task.percent_complete || task.percentComplete || 0;
        const statusLabel = pct === 100 ? projectT('learn-completed', 'Completed')
            : pct > 0 ? projectT('status-in-progress', 'In Progress')
                : projectT('project-status-not-started', 'Not Started');
        html += `
            <div class="timeline-row" onclick="showTaskDetail('${task.id}')">
                <span class="timeline-date">${task.start_date || task.startDate || ''}</span>
                <span class="timeline-name">${task.name || ''}</span>
                <span class="timeline-end">&rarr; ${task.end_date || task.endDate || ''}</span>
                <span class="status-badge status-${statusLabel.toLowerCase().replace(' ', '-')}">${statusLabel}</span>
            </div>
        `;
    }
    html += '</div>';
    container.innerHTML = html;
}

async function renderResourceView() {
    const container = document.getElementById('resource-container');
    if (!container) return;
    const projectIdAtRead = currentProjectId;
    const readGeneration = ++resourceReadGeneration;
    const isCurrentRead = () => readGeneration === resourceReadGeneration &&
        String(projectIdAtRead || '') === String(currentProjectId || '');
    if (!projectIdAtRead) {
        container.innerHTML = '<div class="empty-state-inline">' + projectT('project-select-project-resources', 'Select a project to view resources') + '</div>';
        return;
    }
    try {
        const resp = await fetch(`/api/projects/${projectIdAtRead}/resources`);
        if (!isCurrentRead()) return;
        if (!resp.ok) {
            container.innerHTML = '<div class="empty-state-inline">' + projectT('project-resources-failed', 'Failed to load resources') + '</div>';
            return;
        }
        const resources = await resp.json();
        if (!isCurrentRead()) return;
        if (!resources || resources.length === 0) {
            container.innerHTML = '<div class="empty-state-inline">' + projectT('project-resources-empty', 'No resources assigned to this project') + '</div>';
            return;
        }
        let html = '<table class="task-list-table resource-table"><thead><tr><th>Name</th><th>Type</th><th>Email</th><th>Max Units</th><th>Rate</th></tr></thead><tbody>';
        const projectUnitsVersion = currentProjectData && currentProjectData.settings
            ? (currentProjectData.settings.resource_units_version != null
                ? currentProjectData.settings.resource_units_version
                : currentProjectData.settings.resourceUnitsVersion)
            : null;
        const resourceUnitsText = (r, type) => {
            const isWork = !type || String(type).toLowerCase() === 'work';
            if (r.max_units == null) return isWork ? '100%' : '-';
            let value = Number(r.max_units);
            if (!isFinite(value)) return '-';
            const version = r.units_version != null ? r.units_version : projectUnitsVersion;
            if (version === 'ratio' || version === 1 || version === '1') value *= 100;
            return isWork ? `${value}%` : String(value);
        };
        for (const r of resources) {
            const type = (r.resource_type && typeof r.resource_type === 'string') ? r.resource_type : 'work';
            const rate = r.standard_rate != null ? r.standard_rate : '-';
            const units = resourceUnitsText(r, type);
            html += `
                <tr>
                    <td>${r.name || ''}</td>
                    <td>${type}</td>
                    <td>${r.email || '-'}</td>
                    <td>${units}</td>
                    <td>${rate}</td>
                </tr>
            `;
        }
        html += '</tbody></table>';
        container.innerHTML = html;
    } catch (e) {
        if (!isCurrentRead()) return;
        container.innerHTML = '<div class="empty-state-inline">' + projectT('project-resources-error', 'Error loading resources') + '</div>';
    }
}

function showTaskDetail(taskId) {
    const panel = document.getElementById('task-details');
    if (!panel) return;
    const task = currentTasks.find((t) => t.id === taskId);
    if (!task) {
        panel.removeAttribute('data-task-id');
        panel.innerHTML = '<p class="empty-message">' + projectT('project-task-not-found', 'Task not found') + '</p>';
        return;
    }
    panel.setAttribute('data-task-id', taskId);
    const pct = task.percent_complete || task.percentComplete || 0;
    const deps = task.dependencies || [];
    const otherTasks = currentTasks.filter((t) => t.id !== taskId);
    let depHtml = '';
    if (!deps.length) {
        depHtml = '<p class="empty-message">' + projectT('project-dependencies-empty', 'No dependencies. Link a predecessor below.') + '</p>';
    } else {
        depHtml = '<ul class="dep-list">';
        deps.forEach((d) => {
            const predName = taskNameCache[d.predecessor_id] || d.predecessor_id;
            const lagText = d.lag_days ? projectT('project-dependency-lag', 'Lag {$days}', { days: d.lag_days + 'd' }) : '';
            depHtml += `<li class="dep-item"><span>${predName}</span>` +
                `<span class="dep-type">${d.dependency_type || 'finish_to_start'}</span>` +
                (lagText ? `<span class="dep-lag">${lagText}</span>` : '') +
                `<button class="row-comment-btn" onclick="removeDependency('${taskId}','${d.predecessor_id}')" title="Remove" data-i18n-title="action-remove" aria-label="Remove" data-i18n-aria-label="action-remove">${window.GBIcons ? window.GBIcons.html("close", 14) : ""}</button></li>`;
        });
        depHtml += '</ul>';
    }
    const predOptions = otherTasks
        .map((t) => `<option value="${t.id}">${t.name || t.id}</option>`)
        .join('');
    const xmlRenameName = String(task.name || '')
        .replace(/&/g, '&amp;').replace(/"/g, '&quot;')
        .replace(/</g, '&lt;').replace(/>/g, '&gt;');
    panel.innerHTML = `
        <h4 class="td-title">${task.name || projectT('project-task-fallback-name', 'Task')}
            <button type="button" class="btn-secondary td-inspect-btn" id="task-inspect-btn"
                onclick="showTaskInspector('${taskId}')">${projectT('project-task-inspector', 'Task Inspector')}</button>
        </h4>
        <div class="td-grid">
            <div><label>${projectT('project-col-start', 'Start')}</label><span>${task.start_date || task.startDate || '-'}</span></div>
            <div><label>${projectT('project-col-finish', 'End')}</label><span>${task.end_date || task.endDate || '-'}</span></div>
            <div><label>${projectT('project-col-duration', 'Duration')}</label><span>${projectDurationText(task)}</span></div>
            <div><label>${projectT('project-task-status', 'Status')}</label><span>${task.status || '-'}</span></div>
            <div><label>${projectT('project-col-assignee', 'Assignee')}</label><span>${assigneeNames(task)}</span></div>
            <div><label>${projectT('project-task-deadline', 'Deadline')}</label><span>${(task.deadline || (task.meta && task.meta.deadline)) || '-'}</span></div>
        </div>
        ${typeof window.taskScheduleMarkup === 'function' ? window.taskScheduleMarkup(task) : ''}
        <div class="td-section td-xml-rename" id="td-xml-rename-section">
            <h5>${projectT('project-task-xml-rename-title', 'Rename in retained Project XML')}</h5>
            <label for="td-xml-rename-input">${projectT('project-task-xml-rename-label', 'New task name')}</label>
            <input type="text" id="td-xml-rename-input" class="form-input" value="${xmlRenameName}" />
            <button type="button" class="btn-primary" id="td-xml-rename-btn"
                onclick="renameTaskPreservingXml('${taskId}')">${projectT('project-task-xml-rename-action', 'Rename & preserve XML')}</button>
            <p id="td-xml-rename-feedback" class="td-progress-feedback" role="status" aria-live="polite"></p>
        </div>
        ${projectAnalysisSection(taskId)}
        <div class="form-group td-progress">
            <label for="td-progress-input">${projectT('project-col-progress', 'Progress')}: <span id="td-progress-label">${pct}%</span></label>
            <input type="range" id="td-progress-input" min="0" max="100" value="${pct}"
                data-task-id="${taskId}" aria-describedby="td-progress-feedback"
                oninput="document.getElementById('td-progress-label').textContent = this.value + '%'; document.getElementById('td-progress-val').textContent = this.value + '%'"
                onchange="updateTaskProgress('${taskId}', this.value)" />
            <span id="td-progress-val" class="td-progress-val" aria-hidden="true">${pct}%</span>
            <p id="td-progress-feedback" class="td-progress-feedback" role="status" aria-live="polite"></p>
        </div>
        <div class="td-section">
            <button type="button" class="btn-secondary" id="td-record-actuals-btn" onclick="window.ProjectTrackingActuals && window.ProjectTrackingActuals.open('${taskId}')" data-i18n="project-record-actuals">${projectT('project-record-actuals', 'Record actuals')}</button>
        </div>
        <div class="td-section">
            <h5>${projectT('project-dependencies', 'Dependencies')}</h5>
            ${depHtml}
            <div class="dep-add">
                <select id="dep-predecessor" class="form-input">${predOptions}</select>
                <select id="dep-type" class="form-input">
                    <option value="finish_to_start">${projectT('project-dependency-fs', 'Finish → Start')}</option>
                    <option value="start_to_start">${projectT('project-dependency-ss', 'Start → Start')}</option>
                    <option value="finish_to_finish">${projectT('project-dependency-ff', 'Finish → Finish')}</option>
                    <option value="start_to_finish">${projectT('project-dependency-sf', 'Start → Finish')}</option>
                </select>
                <input type="number" id="dep-lag" class="form-input" value="0" step="1" title="Lag days" data-i18n-title="project-dependency-lag-days" aria-label="Lag days" data-i18n-aria-label="project-dependency-lag-days" />
                <button class="btn-primary" onclick="addDependency('${taskId}')" ${predOptions ? '' : 'disabled'}>${projectT('project-dependency-link', 'Link')}</button>
            </div>
        </div>
    `;
    const detailsPanel = document.getElementById('details-panel');
    if (detailsPanel) detailsPanel.classList.remove('collapsed');
    if (typeof window.previewTaskScheduleRules === 'function') window.previewTaskScheduleRules(taskId);
    // #3749 — selecting a task opens the phone sheet and its scrim.
    if (window.ProjectMobile && typeof window.ProjectMobile.syncDetails === 'function') {
        window.ProjectMobile.syncDetails();
    }
}
