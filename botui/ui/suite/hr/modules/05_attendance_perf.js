(function (app) {
    'use strict';
    const {fetchApi, get, t, esc, escAttr, empty, list, badge, live, createModal, showFeedback} = app;
    const hour = value => value ? new Date(value).toLocaleTimeString([], {hour:'2-digit',minute:'2-digit'}) : '—';

    function todayIso() {
        const now = new Date();
        const month = String(now.getMonth() + 1).padStart(2, '0');
        const day = String(now.getDate()).padStart(2, '0');
        return now.getFullYear() + '-' + month + '-' + day;
    }

    function denied(error) {
        const status = String(error && error.status);
        return status === '401' || status === '403';
    }

    async function loadAttendance(version) {
        const input = get('hrAttendanceDate');
        if (input && !input.value) input.value = todayIso();
        const date = input ? input.value : '';
        const stats = get('attendanceStats');
        if (stats) stats.textContent = t('hr-attendance-loading', 'Loading attendance…');
        try {
            const data = date ? await fetchApi('attendance?date=' + encodeURIComponent(date)) : {items: []};
            if (!live(version)) return;
            const people = new Set();
            const departments = new Map();
            const records = list(data.items).filter(row => !date || row.date === date);
            get('attendanceTable').querySelector('tbody').innerHTML = records.map(row => {
                people.add(row.employee_id);
                const department = row.department || '—';
                if (!departments.has(department)) departments.set(department, new Set());
                departments.get(department).add(row.employee_id);
                return '<tr><td>' + esc(row.employee || '—') + '</td><td>' + esc(department) + '</td><td>' +
                    esc(hour(row.clock_in)) + '</td><td>' + esc(hour(row.clock_out)) + '</td><td>' +
                    (row.clock_out ? Number(row.hours_worked).toFixed(1) : '—') + '</td><td>' +
                    badge(t('hr-attendance-present', 'Present'), 'badge-success') + '</td></tr>';
            }).join('') || '<tr><td colspan="6">' + empty() + '</td></tr>';
            stats.textContent = t('hr-present', 'Present') + ' · ' + people.size;
            get('deptSummaryGrid').innerHTML = [...departments].map(([label, ids]) =>
                '<div class="hr-item"><span>' + esc(label) + '</span><strong>' + ids.size + '</strong></div>').join('') || empty();
        } catch (error) {
            if (!live(version)) return;
            get('attendanceTable').querySelector('tbody').innerHTML =
                '<tr><td colspan="6">' + esc(denied(error)
                    ? t('hr-queue-restricted', 'HR administrator access required')
                    : t('hr-attendance-load-failed', 'Attendance could not be loaded.')) + '</td></tr>';
            stats.textContent = t('status-unavailable', 'Unavailable');
            get('deptSummaryGrid').innerHTML = '';
        }
    }

    async function loadTimeOff(version) {
        const host = get('hrTimeOffList');
        if (!host) return;
        const status = get('hrTimeOffStatus');
        if (status) status.textContent = t('hr-time-off-loading', 'Loading time-off requests…');
        try {
            const data = await fetchApi('/time-off');
            if (!live(version)) return;
            const rows = list(data.items);
            if (status) status.textContent = '';
            if (!rows.length) {
                host.innerHTML = '<div class="empty-state"><p>' +
                    esc(t('hr-time-off-empty', 'No time-off requests yet.')) + '</p></div>';
                return;
            }
            host.innerHTML = rows.map(row => {
                const actions = row.status === 'pending'
                    ? '<button type="button" class="btn-secondary" data-time-off-action="approved" data-time-off-id="' +
                        escAttr(row.id) + '">' + esc(t('hr-time-off-approve', 'Approve')) + '</button>' +
                      '<button type="button" class="btn-secondary" data-time-off-action="rejected" data-time-off-id="' +
                        escAttr(row.id) + '">' + esc(t('hr-time-off-reject', 'Reject')) + '</button>'
                    : '';
                return '<article class="hr-item"><div><strong>' + esc(row.employee || '—') + '</strong><small>' +
                    esc(row.type || 'vacation') + ' · ' + esc(row.start_date) + ' – ' + esc(row.end_date) + '</small>' +
                    (row.reason ? '<small>' + esc(row.reason) + '</small>' : '') + '</div>' +
                    badge(t('hr-time-off-status-' + String(row.status || 'pending'),
                        String(row.status || 'pending')), row.status === 'approved'
                        ? 'badge-success' : (row.status === 'rejected' ? 'badge-danger' : 'badge-warning')) +
                    '<div class="header-actions">' + actions + '</div></article>';
            }).join('');
            bindTimeOff();
        } catch (error) {
            if (!live(version)) return;
            if (status) status.textContent = '';
            host.innerHTML = '<div class="empty-state"><p>' + esc(denied(error)
                ? t('hr-queue-restricted', 'HR administrator access required')
                : t('hr-time-off-load-failed', 'Time-off requests could not be loaded.')) + '</p></div>';
        }
    }

    let timeOffBound = false;
    function bindTimeOff() {
        if (timeOffBound) return;
        const host = get('hrTimeOffList');
        if (!host) return;
        timeOffBound = true;
        host.addEventListener('click', async function (event) {
            const button = event.target.closest && event.target.closest('[data-time-off-action]');
            if (!button || button.disabled) return;
            const id = button.getAttribute('data-time-off-id');
            const decision = button.getAttribute('data-time-off-action');
            button.disabled = true;
            try {
                await fetchApi('/time-off/' + encodeURIComponent(id), {
                    method: 'PUT',
                    headers: {'Content-Type': 'application/json'},
                    body: JSON.stringify({status: decision})
                });
                showFeedback(t('hr-time-off-updated', 'Time-off request updated.'), 'success');
                await loadTimeOff();
            } catch (error) {
                button.disabled = false;
                showFeedback(denied(error)
                    ? t('hr-queue-restricted', 'HR administrator access required')
                    : t('hr-time-off-update-failed', 'Could not update the time-off request.'), 'error');
            }
        });
    }

    async function loadOnboarding(version) {
        const host = get('hrOnboardingList');
        if (!host) return;
        const status = get('hrOnboardingStatus');
        if (status) status.textContent = t('hr-onboarding-loading', 'Loading onboarding tasks…');
        try {
            const data = await fetchApi('/onboarding');
            if (!live(version)) return;
            const rows = list(data.items);
            if (status) status.textContent = '';
            if (!rows.length) {
                host.innerHTML = '<div class="empty-state"><p>' +
                    esc(t('hr-onboarding-empty', 'No onboarding tasks yet.')) + '</p></div>';
                return;
            }
            host.innerHTML = rows.map(row => {
                const done = row.status === 'done';
                return '<article class="hr-item"><div><strong>' + esc(row.title) + '</strong><small>' +
                    esc(row.employee || '—') + ' · ' + esc(row.due_date) + '</small></div>' +
                    badge(done ? t('hr-onboarding-done', 'Done') : t('hr-onboarding-pending', 'Pending'),
                        done ? 'badge-success' : 'badge-warning') +
                    '<button type="button" class="btn-secondary" data-onboarding-action="' +
                    (done ? 'pending' : 'done') + '" data-onboarding-id="' + escAttr(row.id) + '">' +
                    esc(done ? t('hr-onboarding-reopen', 'Reopen') : t('hr-onboarding-complete', 'Mark done')) +
                    '</button></article>';
            }).join('');
            bindOnboarding();
        } catch (error) {
            if (!live(version)) return;
            if (status) status.textContent = '';
            host.innerHTML = '<div class="empty-state"><p>' + esc(denied(error)
                ? t('hr-queue-restricted', 'HR administrator access required')
                : t('hr-onboarding-load-failed', 'Onboarding tasks could not be loaded.')) + '</p></div>';
        }
    }

    let onboardingBound = false;
    function bindOnboarding() {
        if (onboardingBound) return;
        const host = get('hrOnboardingList');
        if (!host) return;
        onboardingBound = true;
        host.addEventListener('click', async function (event) {
            const button = event.target.closest && event.target.closest('[data-onboarding-action]');
            if (!button || button.disabled) return;
            const id = button.getAttribute('data-onboarding-id');
            const status = button.getAttribute('data-onboarding-action');
            button.disabled = true;
            try {
                await fetchApi('/onboarding/' + encodeURIComponent(id), {
                    method: 'PUT',
                    headers: {'Content-Type': 'application/json'},
                    body: JSON.stringify({status: status})
                });
                showFeedback(t('hr-onboarding-updated', 'Onboarding task updated.'), 'success');
                await loadOnboarding();
            } catch (error) {
                button.disabled = false;
                showFeedback(denied(error)
                    ? t('hr-queue-restricted', 'HR administrator access required')
                    : t('hr-onboarding-update-failed', 'Could not update the onboarding task.'), 'error');
            }
        });
    }

    async function loadPerformance(version) {
        let data;
        try {
            data = await fetchApi('performance');
        } catch (error) {
            if (!live(version)) return;
            const status = String(error && error.status);
            const message = status === '401' || status === '403'
                ? t('hr-queue-restricted', 'HR administrator access required')
                : t('hr-performance-load-failed', 'Performance data could not be loaded.');
            get('reviewCycles').innerHTML = '<div class="empty-state"><p>' + esc(message) + '</p></div>';
            get('goalsGrid').innerHTML = '<div class="empty-state"><p>' + esc(message) + '</p></div>';
            return;
        }
        if (!live(version)) return;
        get('reviewCycles').innerHTML = list(data.review_cycles).map(cycle =>
            '<article class="hr-item"><div><strong>' + esc(cycle.name) + '</strong><small>' + esc(cycle.start_date) +
            ' – ' + esc(cycle.end_date) + '</small></div><span>' + esc(cycle.completed) + ' / ' + esc(cycle.total) +
            ' ' + esc(t('learn-completed','Completed')) + '</span>' + badge(cycle.status) + '</article>').join('') || empty();
        const goals = list(data.goals);
        get('goalsGrid').innerHTML = goals.map(goal => {
            const pct = Math.min(100, Math.max(0, Number(goal.completion) || 0));
            return '<article class="hr-item hr-goal-item" data-goal-card="' + escAttr(goal.id) + '"><div><strong>' +
                esc(goal.title) + '</strong><small>' + esc(goal.employee) + ' · ' + esc(goal.due_date) + '</small></div>' +
                '<label class="hr-review-inline"><span>' + esc(t('hr-goal-progress', 'Progress')) + '</span>' +
                '<input type="range" min="0" max="100" step="5" data-goal-progress="' + escAttr(goal.id) +
                '" value="' + pct + '"></label>' +
                '<strong data-goal-value="' + escAttr(goal.id) + '">' + pct + '%</strong>' +
                '<button type="button" class="btn-secondary" data-goal-save="' + escAttr(goal.id) + '">' +
                esc(t('action-save', 'Save')) + '</button></article>';
        }).join('') || '<div class="empty-state"><p>' +
            esc(t('hr-goal-empty', 'No goals yet. Add a goal to track progress.')) + '</p></div>';
        bindGoals();
    }

    let goalsBound = false;
    function bindGoals() {
        if (goalsBound) return;
        const host = get('goalsGrid');
        if (!host) return;
        goalsBound = true;
        host.addEventListener('input', function (event) {
            const slider = event.target.closest && event.target.closest('[data-goal-progress]');
            if (!slider) return;
            const id = slider.getAttribute('data-goal-progress');
            const label = host.querySelector('[data-goal-value="' + id + '"]');
            if (label) label.textContent = slider.value + '%';
        });
        host.addEventListener('click', async function (event) {
            const button = event.target.closest && event.target.closest('[data-goal-save]');
            if (!button || button.disabled) return;
            const id = button.getAttribute('data-goal-save');
            const slider = host.querySelector('[data-goal-progress="' + id + '"]');
            if (!slider) return;
            button.disabled = true;
            try {
                await fetchApi('/goals/' + encodeURIComponent(id), {
                    method: 'PUT',
                    headers: {'Content-Type': 'application/json'},
                    body: JSON.stringify({completion: Number(slider.value)})
                });
                showFeedback(t('hr-goal-saved', 'Goal progress saved.'), 'success');
                await loadPerformance();
            } catch (error) {
                button.disabled = false;
                showFeedback(denied(error)
                    ? t('hr-queue-restricted', 'HR administrator access required')
                    : t('hr-goal-save-failed', 'Could not save the goal progress.'), 'error');
            }
        });
    }

    async function addGoal() {
        let employees = [];
        try {
            const data = await fetchApi('/employees');
            employees = list(data.items);
        } catch (error) {
            showFeedback(denied(error)
                ? t('hr-queue-restricted', 'HR administrator access required')
                : t('hr-load-failed', 'Some HR data could not be loaded. Refresh to retry.'), 'error');
            return;
        }
        const options = employees.map(employee => '<option value="' + escAttr(employee.id) + '">' +
            esc(employee.name) + '</option>').join('');
        const dueDefault = new Date(Date.now() + 90 * 86400000).toISOString().slice(0, 10);
        const html = '<div class="modal" role="document">' +
            '<div class="modal-header"><h3 id="hrGoalModalTitle">' + esc(t('hr-goal-add', 'Add goal')) + '</h3>' +
            '<button type="button" class="modal-close" data-hr-modal-close aria-label="' +
            escAttr(t('action-close', 'Close')) + '">&times;</button></div>' +
            '<form id="hrGoalForm" novalidate>' +
            '<div class="form-group"><label for="hrGoalTitle">' + esc(t('hr-goal-title', 'Goal title')) + '</label>' +
            '<input type="text" id="hrGoalTitle" maxlength="200" required></div>' +
            '<div class="form-group"><label for="hrGoalEmployee">' + esc(t('hr-goal-employee', 'Employee')) + '</label>' +
            '<select id="hrGoalEmployee" required>' + options + '</select></div>' +
            '<div class="form-group"><label for="hrGoalDue">' + esc(t('hr-goal-due', 'Due date')) + '</label>' +
            '<input type="date" id="hrGoalDue" value="' + escAttr(dueDefault) + '" required></div>' +
            '<p class="hr-candidate-detail-status" id="hrGoalStatus" role="status" aria-live="polite"></p>' +
            '<div class="form-actions"><button type="button" class="btn-secondary" data-hr-modal-close>' +
            esc(t('action-cancel', 'Cancel')) + '</button>' +
            '<button type="submit" class="btn-primary" id="hrGoalSubmit">' + esc(t('action-save', 'Save')) +
            '</button></div></form></div>';
        const modal = createModal('hrGoalModal', html, {returnFocus: get('addGoalBtn')});
        modal.overlay.setAttribute('aria-labelledby', 'hrGoalModalTitle');
        const form = modal.overlay.querySelector('#hrGoalForm');
        if (!form) return;
        const title = modal.overlay.querySelector('#hrGoalTitle');
        const employee = modal.overlay.querySelector('#hrGoalEmployee');
        const due = modal.overlay.querySelector('#hrGoalDue');
        const status = modal.overlay.querySelector('#hrGoalStatus');
        const submit = modal.overlay.querySelector('#hrGoalSubmit');
        if (title && typeof title.focus === 'function') title.focus();
        form.addEventListener('submit', async function (event) {
            event.preventDefault();
            if (!submit || submit.disabled) return;
            const payload = {
                title: title ? title.value.trim() : '',
                employee_id: employee ? employee.value : '',
                due_date: due ? due.value : '',
                completion: 0
            };
            if (!payload.title || !payload.employee_id || !payload.due_date) {
                if (status) status.textContent = t('hr-goal-required', 'Enter a title, employee and due date.');
                return;
            }
            submit.disabled = true;
            if (status) status.textContent = t('label-loading', 'Loading...');
            try {
                await fetchApi('/goals', {
                    method: 'POST',
                    headers: {'Content-Type': 'application/json'},
                    body: JSON.stringify(payload)
                });
                modal.close();
                await loadPerformance();
                showFeedback(t('hr-goal-created', 'Goal added.'), 'success');
            } catch (error) {
                submit.disabled = false;
                const message = denied(error)
                    ? t('hr-queue-restricted', 'HR administrator access required')
                    : t('hr-goal-create-failed', 'Could not add the goal.');
                if (status) status.textContent = message;
                showFeedback(message, 'error');
            }
        });
    }

    Object.assign(app, {loadAttendance, loadPerformance, loadTimeOff, loadOnboarding, addGoal});
})(window.__gbHr);
