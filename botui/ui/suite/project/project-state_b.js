async function addDependency(taskId) {
    const predecessorId = document.getElementById('dep-predecessor').value;
    const dependencyType = document.getElementById('dep-type').value;
    const lagInput = document.getElementById('dep-lag');
    if (lagInput && typeof lagInput.reportValidity === 'function' && !lagInput.reportValidity()) return;
    const rawLag = lagInput ? String(lagInput.value || '').trim() : '';
    const lagDays = rawLag === '' ? 0 : (lagInput && Number.isFinite(lagInput.valueAsNumber)
        ? lagInput.valueAsNumber : Number(rawLag));
    if (!predecessorId) return;
    if (!Number.isSafeInteger(lagDays)) {
        if (lagInput) {
            lagInput.setCustomValidity(projectT('project-dependency-lag-integer', 'Enter a whole number of days.'));
            lagInput.reportValidity();
            lagInput.focus();
        }
        return;
    }
    if (lagInput) lagInput.setCustomValidity('');

    try {
        const resp = await fetch(`/api/tasks/${taskId}/dependencies`, {
            method: 'POST',
            headers: projectCsrfHeaders({ 'Content-Type': 'application/json' }),
            body: JSON.stringify(projectMutationBody({
                predecessor_id: predecessorId,
                dependency_type: dependencyType,
                lag_days: lagDays
            }))
        });
        if (resp.ok) {
            await loadProjectData(currentProjectId);
            showTaskDetail(taskId);
        } else {
            const result = await projectReadError(resp);
            projectAlert(projectIsConflict(result.status, result.data)
                ? projectConflictMessage(result.data)
                : projectT('project-dependency-add-failed', 'Failed to add dependency'));
        }
    } catch (e) {
        projectAlert(projectT('project-error', 'Error: ' + e.message, { error: e.message }));
    }
}
