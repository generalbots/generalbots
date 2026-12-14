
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

async function updateTaskProgress(taskId, pct) {
    if (typeof projectIsLoaded === 'function' && !projectIsLoaded()) return;
    try {
        const resp = await fetch(`/api/tasks/${taskId}/progress`, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ percent_complete: parseInt(pct, 10) })
        });
        if (resp.ok) {
            loadProjectData(currentProjectId);
        }
    } catch (e) {
        console.error('Failed to update progress:', e);
    }
}


function triggerImportPicker() {
    const input = document.getElementById('project-import-input');
    if (input) input.click();
}

async function handleImportFile(input) {
    const file = input.files && input.files[0];
    if (!file) return;

    const form = new FormData();
    form.append('file', file);

    try {
        const resp = await fetch('/api/projects/import', { method: 'POST', body: form });
        if (resp.ok) {
            const result = await resp.json();
            input.value = '';
            if (result.warnings && result.warnings.length) {
                projectAlert(result.warnings.map((w) => w.message).join('\n'), projectT('project-import-warnings-title', 'Import warnings'));
            }
            loadProjectList();
            if (result.project && result.project.id) {
                selectProject(result.project.id);
            }
        } else {
            const err = await resp.json().catch(() => ({}));
            projectAlert(projectT('project-import-failed', 'Import failed: ' + (err.error || resp.status), { error: err.error || resp.status }));
        }
    } catch (e) {
        projectAlert(projectT('project-error', 'Error: ' + e.message, { error: e.message }));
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
    let duration_days = 1;
    if (end) {
        const ms = new Date(end) - new Date(start);
        if (ms > 0) duration_days = Math.max(1, Math.round(ms / 86400000));
    }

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

async function loadProjectList(query) {
    const container = document.getElementById('project-list');
    if (!container) return;

    try {
        const url = query ? `/api/projects?q=${encodeURIComponent(query)}` : '/api/projects';
        const resp = await fetch(url);
        if (!resp.ok) {
            container.innerHTML = '<div class="empty-state-inline">Failed to load projects</div>';
            return;
        }
        const projects = await resp.json();
        if (!projects || projects.length === 0) {
            container.innerHTML = '<div class="empty-state-inline">No projects found</div>';
            return;
        }
        let html = '';
        for (const p of projects) {
            html += `
                <div class="project-list-item" onclick="selectProject('${p.id}')">
                    <div class="project-item-name">${p.name || 'Unnamed'}</div>
                    <div class="project-item-meta">${p.status || 'Active'}${p.organization_name ? ' · ' + p.organization_name : ''}</div>
                </div>
            `;
        }
        container.innerHTML = html;
    } catch (e) {
        container.innerHTML = '<div class="empty-state-inline">Error loading projects</div>';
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
