(function (app) {
    'use strict';
    const {fetchApi, get, t, esc, empty, list, badge, live} = app;
    const hour = value => value ? new Date(value).toLocaleTimeString([], {hour:'2-digit',minute:'2-digit'}) : '—';

    async function loadAttendance(version) {
        const date = get('hrAttendanceDate').value;
        const data = date ? await fetchApi('attendance?date=' + encodeURIComponent(date)) : {items:[]};
        if (!live(version)) return;
        const people = new Set();
        const departments = new Map();
        const records = list(data.items).filter(row => row.date === date);
        get('attendanceTable').querySelector('tbody').innerHTML = records.map(row => {
            people.add(row.employee_id);
            const department = row.department || '—';
            if (!departments.has(department)) departments.set(department, new Set());
            departments.get(department).add(row.employee_id);
            return '<tr><td>' + esc(row.employee || '—') + '</td><td>' + esc(department) + '</td><td>' +
                esc(hour(row.clock_in)) + '</td><td>' + esc(hour(row.clock_out)) + '</td><td>' +
                (row.clock_out ? Number(row.hours_worked).toFixed(1) : '—') + '</td><td>' + badge('present') + '</td></tr>';
        }).join('') || '<tr><td colspan="6">' + empty() + '</td></tr>';
        get('attendanceStats').textContent = t('hr-present','Present') + ' · ' + people.size;
        get('deptSummaryGrid').innerHTML = [...departments].map(([label, ids]) =>
            '<div class="hr-item"><span>' + esc(label) + '</span><strong>' + ids.size + '</strong></div>').join('') || empty();
    }

    async function loadPerformance(version) {
        const data = await fetchApi('performance');
        if (!live(version)) return;
        get('reviewCycles').innerHTML = list(data.review_cycles).map(cycle =>
            '<article class="hr-item"><div><strong>' + esc(cycle.name) + '</strong><small>' + esc(cycle.start_date) +
            ' – ' + esc(cycle.end_date) + '</small></div><span>' + esc(cycle.completed) + ' / ' + esc(cycle.total) +
            ' ' + esc(t('learn-completed','Completed')) + '</span>' + badge(cycle.status) + '</article>').join('') || empty();
        get('goalsGrid').innerHTML = list(data.goals).map(goal => {
            const pct = Math.min(100, Math.max(0, Number(goal.completion) || 0));
            return '<article class="hr-item"><div><strong>' + esc(goal.title) + '</strong><small>' +
                esc(goal.employee) + ' · ' + esc(goal.due_date) + '</small></div>' +
                '<progress max="100" value="' + pct + '"></progress><strong>' + pct + '%</strong></article>';
        }).join('') || empty();
    }

    Object.assign(app, {loadAttendance, loadPerformance});
})(window.__gbHr);
