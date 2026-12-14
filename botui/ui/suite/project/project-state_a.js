if (window.GBAppLifecycle) GBAppLifecycle.begin("project");
var currentView = 'gantt';
var currentZoom = 'week';
function projectT(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params) : fallback;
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
var projectLoadGeneration = 0;
var taskNameCache = {};
var currentTasks = [];
var resourceById = {};

// Edit and export may only act on a project whose load actually finished.
function projectIsLoaded() {
    return !!(currentProjectId && currentProjectData &&
        String(currentProjectData.id || '') === String(currentProjectId));
}

function switchView(view) {
    currentView = view;

    document.querySelectorAll('.view-btn').forEach(btn => {
        btn.classList.toggle('active', btn.dataset.view === view);
    });

    document.querySelectorAll('.view-container').forEach(container => {
        container.classList.toggle('active', container.id === `${view}-view`);
    });
}

function zoomGantt(level) {
    currentZoom = level;

    document.querySelectorAll('.zoom-btn').forEach(btn => {
        btn.classList.toggle('active', btn.textContent.toLowerCase() === level);
    });

    renderGantt(currentTasks, currentZoom);
}

function toggleCriticalPath() {
    const show = document.getElementById('show-critical').checked;
    document.querySelectorAll('.gantt-bar.critical').forEach(bar => {
        bar.style.display = show ? '' : 'none';
    });
}

function toggleMilestones() {
    const show = document.getElementById('show-milestones').checked;
    document.querySelectorAll('.gantt-milestone').forEach(ms => {
        ms.style.display = show ? '' : 'none';
    });
}

function fitGanttToScreen() {
    const container = document.querySelector('.gantt-chart');
    if (container) {
        container.scrollLeft = 0;
    }
}

function toggleDetailsPanel() {
    const panel = document.getElementById('details-panel');
    if (!panel) return;
    panel.classList.toggle('collapsed');
}

async function loadProjectData(projectId) {
    // #3362 — a slow response for project A must not render over project B
    // (or authorize Edit/Export while A was denied). Only the latest selection
    // may commit.
    const generation = ++projectLoadGeneration;
    currentProjectId = projectId;
    currentProjectData = null;
    const appRoot = document.querySelector('.project-app');
    if (appRoot) appRoot.classList.add('has-project');
    const addBtn = document.getElementById('add-task-btn');
    if (addBtn) addBtn.disabled = true;
    const exportBtn = document.getElementById('project-export-btn');
    if (exportBtn) exportBtn.disabled = true;

    try {
        const resp = await fetch(`/api/projects/${projectId}`);
        if (generation !== projectLoadGeneration) return;
        if (!resp.ok) {
            projectAlert(projectT('project-load-failed', 'Could not load the selected project.'));
            renderProjectHeader(null, []);
            return;
        }
        currentProjectData = await resp.json();
        if (generation !== projectLoadGeneration) return;
        if (!currentProjectData || String(currentProjectData.id || '') !== String(projectId)) {
            throw new Error('project id mismatch');
        }

        const tasksResp = await fetch(`/api/projects/${projectId}/tasks`);
        if (generation !== projectLoadGeneration) return;
        let tasks = [];
        if (tasksResp.ok) tasks = await tasksResp.json();

        const resResp = await fetch(`/api/projects/${projectId}/resources`);
        if (generation !== projectLoadGeneration) return;
        let resources = [];
        if (resResp.ok) resources = await resResp.json();
        resourceById = {};
        resources.forEach((r) => { resourceById[r.id] = r.name || r.email || r.id; });

        tasks.forEach((t) => { taskNameCache[t.id] = t.name || t.title || t.id; });
        currentTasks = tasks;

        renderProjectHeader(currentProjectData, tasks);
        renderGanttTable(tasks);
        renderGantt(tasks, currentZoom);
        renderListView(tasks);
        renderBoardView(tasks);
        renderTimelineView(tasks);
        renderResourceView();
        if (window.ProjectStatusPanel) window.ProjectStatusPanel.render();
        bindProjectCommentsBadge();
        if (addBtn) addBtn.disabled = false;
        if (exportBtn) exportBtn.disabled = false;
    } catch (e) {
        if (generation !== projectLoadGeneration) return;
        console.error('Failed to load project data:', e);
        projectAlert(projectT('project-load-failed', 'Could not load the selected project.'));
        renderProjectHeader(null, []);
    }
}

function assigneeNames(task) {
    const ids = task.assigned_to || task.assignedTo || [];
    if (!ids || !ids.length) return '-';
    const names = ids.map((id) => resourceById[id] || id).filter(Boolean);
    return names.length ? names.join(', ') : '-';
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
            body: JSON.stringify({ status })
        });
        if (resp.ok) {
            loadProjectData(currentProjectId);
        }
    } catch (e) {
        console.error('Failed to update project status:', e);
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

function selectProject(projectId) {
    loadProjectData(projectId);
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
        progressEl.querySelector('.progress-value').textContent = `${pct}%`;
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

    let html = '';
    for (const task of tasks) {
        const statusClass = (task.status || '').toLowerCase().replace(' ', '-');
        html += `
            <div class="gantt-table-row" onclick="showTaskDetail('${task.id}')">
                <div class="col-name">${task.name || ''}</div>
                <div class="col-start">${task.start_date || task.startDate || ''}</div>
                <div class="col-end">${task.end_date || task.endDate || ''}</div>
                <div class="col-duration">${task.duration || '-'}</div>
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

    let html = '<table class="task-list-table"><thead><tr><th>Name</th><th>Status</th><th>Assignee</th><th>Progress</th></tr></thead><tbody>';
    for (const task of tasks) {
        html += `
            <tr onclick="showTaskDetail('${task.id}')">
                <td>${task.name || ''}</td>
                <td><span class="status-badge status-${(task.status || 'not-started').toLowerCase().replace(' ', '-')}">${task.status || 'Not Started'}</span></td>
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
        const statusLabel = pct === 100 ? 'Completed' : pct > 0 ? 'In Progress' : 'Not Started';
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
    if (!currentProjectId) {
        container.innerHTML = '<div class="empty-state-inline">' + projectT('project-select-project-resources', 'Select a project to view resources') + '</div>';
        return;
    }
    try {
        const resp = await fetch(`/api/projects/${currentProjectId}/resources`);
        if (!resp.ok) {
            container.innerHTML = '<div class="empty-state-inline">' + projectT('project-resources-failed', 'Failed to load resources') + '</div>';
            return;
        }
        const resources = await resp.json();
        if (!resources || resources.length === 0) {
            container.innerHTML = '<div class="empty-state-inline">' + projectT('project-resources-empty', 'No resources assigned to this project') + '</div>';
            return;
        }
        let html = '<table class="task-list-table resource-table"><thead><tr><th>Name</th><th>Type</th><th>Email</th><th>Max Units</th><th>Rate</th></tr></thead><tbody>';
        for (const r of resources) {
            const type = (r.resource_type && typeof r.resource_type === 'string') ? r.resource_type : 'work';
            const rate = r.standard_rate != null ? r.standard_rate : '-';
            const units = r.max_units != null ? `${r.max_units}%` : '100%';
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
        container.innerHTML = '<div class="empty-state-inline">' + projectT('project-resources-error', 'Error loading resources') + '</div>';
    }
}

function showTaskDetail(taskId) {
    const panel = document.getElementById('task-details');
    if (!panel) return;
    const task = currentTasks.find((t) => t.id === taskId);
    if (!task) {
        panel.innerHTML = '<p class="empty-message">' + projectT('project-task-not-found', 'Task not found') + '</p>';
        return;
    }
    const pct = task.percent_complete || task.percentComplete || 0;
    const deps = task.dependencies || [];
    const otherTasks = currentTasks.filter((t) => t.id !== taskId);
    let depHtml = '';
    if (!deps.length) {
        depHtml = '<p class="empty-message">No dependencies. Link a predecessor below.</p>';
    } else {
        depHtml = '<ul class="dep-list">';
        deps.forEach((d) => {
            const predName = taskNameCache[d.predecessor_id] || d.predecessor_id;
            depHtml += `<li class="dep-item"><span>${predName}</span>` +
                `<span class="dep-type">${d.dependency_type || 'finish_to_start'}</span>` +
                (d.lag_days ? `<span class="dep-lag">lag ${d.lag_days}d</span>` : '') +
                `<button class="row-comment-btn" onclick="removeDependency('${taskId}','${d.predecessor_id}')" title="Remove" data-i18n-title="action-remove" aria-label="Remove" data-i18n-aria-label="action-remove">${window.GBIcons ? window.GBIcons.html("close", 14) : ""}</button></li>`;
        });
        depHtml += '</ul>';
    }
    const predOptions = otherTasks
        .map((t) => `<option value="${t.id}">${t.name || t.id}</option>`)
        .join('');
    panel.innerHTML = `
        <h4 class="td-title">${task.name || 'Task'}</h4>
        <div class="td-grid">
            <div><label>Start</label><span>${task.start_date || task.startDate || '-'}</span></div>
            <div><label>End</label><span>${task.end_date || task.endDate || '-'}</span></div>
            <div><label>Duration</label><span>${task.duration_days != null ? task.duration_days + 'd' : '-'}</span></div>
            <div><label>Status</label><span>${task.status || '-'}</span></div>
            <div><label>Assignee</label><span>${assigneeNames(task)}</span></div>
        </div>
        <div class="form-group">
            <label>Progress: ${pct}%</label>
            <input type="range" min="0" max="100" value="${pct}"
                oninput="document.getElementById('td-progress-val').textContent = this.value + '%'"
                onchange="updateTaskProgress('${taskId}', this.value)" />
            <span id="td-progress-val" class="td-progress-val">${pct}%</span>
        </div>
        <div class="td-section">
            <h5>Dependencies</h5>
            ${depHtml}
            <div class="dep-add">
                <select id="dep-predecessor" class="form-input">${predOptions}</select>
                <select id="dep-type" class="form-input">
                    <option value="finish_to_start">Finish → Start</option>
                    <option value="start_to_start">Start → Start</option>
                    <option value="finish_to_finish">Finish → Finish</option>
                    <option value="start_to_finish">Start → Finish</option>
                </select>
                <input type="number" id="dep-lag" class="form-input" value="0" step="1" title="Lag days" data-i18n-title="project-dependency-lag-days" aria-label="Lag days" data-i18n-aria-label="project-dependency-lag-days" />
                <button class="btn-primary" onclick="addDependency('${taskId}')" ${predOptions ? '' : 'disabled'}>Link</button>
            </div>
        </div>
    `;
    const detailsPanel = document.getElementById('details-panel');
    if (detailsPanel) detailsPanel.classList.remove('collapsed');
}
