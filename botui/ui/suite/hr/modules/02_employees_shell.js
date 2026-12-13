(function (app) {
    'use strict';
    const { root, get, t, esc, empty, list, badge, edit, fetchApi, feedback } = app;
    const pageSize = 24;
    let page = 0;
    let employees = [];
    let matches = [];
    let current = 'employees';
    let generation = 0;

    function chat(context) {
        if (window.GBEntityChat?.open) return window.GBEntityChat.open(context);
        else feedback(t('app-service-unavailable', 'Service unavailable'), true);
    }

    function showPage() {
        const grid = get('employeeGrid');
        const start = page * pageSize;
        const rows = matches.slice(start, start + pageSize);
        grid.innerHTML = rows.map((emp, index) => {
            const initials = emp.name.trim().split(/\s+/).slice(0, 2).map(part => part.slice(0,1)).join('');
            return '<article class="hr-person" data-index="' + index + '">' +
                '<div class="hr-avatar" aria-hidden="true">' + esc(initials) + '</div>' +
                '<div><strong>' + esc(emp.name) + '</strong><small>' + esc(emp.email) + '</small></div>' +
                '<div><strong>' + esc(emp.role) + '</strong><small>' + esc(emp.department) + '</small></div>' +
                badge(emp.status) + '<div class="hr-actions">' +
                '<button class="btn-secondary" data-open-chat>' + esc(t('entity-chat-open', 'Open in Chat')) + '</button>' +
                '<button class="btn-secondary" data-edit>' + esc(t('action-edit', 'Edit')) + '</button>' +
                '</div></article>';
        }).join('') || empty();
        grid.onclick = event => {
            const row = event.target.closest('[data-index]');
            if (!row) return;
            const emp = rows[Number(row.dataset.index)];
            if (event.target.closest('[data-open-chat]')) chat({type:'employee', id:emp.id, name:emp.name});
            if (event.target.closest('[data-edit]')) editEmployee(emp);
        };
        get('hrRange').textContent = matches.length ? (start + 1) + '–' + (start + rows.length) + ' / ' + matches.length : '0';
        get('hrPrev').disabled = !page;
        get('hrNext').disabled = start + rows.length >= matches.length;
        get('exportEmployeesBtn').disabled = !matches.length;
        root.querySelector('.hr-content').scrollTop = 0;
    }

    function filter() {
        const fold = value => String(value || '').normalize('NFD').replace(/\p{M}/gu, '').toLocaleLowerCase();
        const needle = fold(get('empSearch').value.trim());
        const dept = get('empDeptFilter').value;
        const status = get('empStatusFilter').value;
        matches = employees.filter(emp => (!dept || emp.department === dept) && (!status || emp.status === status) &&
            (!needle || [emp.name, emp.role, emp.department, emp.email].some(value => fold(value).includes(needle))));
        page = 0;
        showPage();
    }

    function editEmployee(emp) {
        const fields = [
            ['name', t('hr-col-employee', 'Employee'), emp?.name],
            ['email', t('attendant-channel-email', 'Email'), emp?.email, 'email'],
            ['role', t('label-role', 'Role'), emp?.role],
            ['department', t('contacts-field-department', 'Department'), emp?.department],
            ['hired_at', t('hr-field-hire-date', 'Hire date'), emp?.hired_at?.slice(0, 10), 'date']
        ];
        if (emp) fields.push(['status', t('label-status', 'Status'), emp.status, [
            ['active', t('label-active', 'Active')], ['on_leave', t('hr-status-on-leave', 'On leave')],
            ['terminated', t('hr-status-terminated', 'Terminated')]
        ]]);
        edit(emp ? t('action-edit', 'Edit') + ' · ' + emp.name : t('hr-add-employee', 'Add Employee'), fields, async data => {
            if (emp) {
                if (data.hired_at === emp.hired_at?.slice(0, 10)) delete data.hired_at;
                if (data.status === emp.status) delete data.status;
                await fetchApi('employees/' + encodeURIComponent(emp.id), data, 'PUT');
            } else {
                await fetchApi('employees', data);
                get('empSearch').value = get('empDeptFilter').value = get('empStatusFilter').value = '';
            }
        });
    }

    async function loadDirectory(version) {
        const result = [];
        const seen = new Set();
        for (;;) {
            const data = await fetchApi('employees?offset=' + result.length);
            if (generation !== version) return;
            const rows = list(data.items);
            for (const row of rows) {
                if (seen.has(row.id)) throw new Error('Directory changed during pagination');
                seen.add(row.id);
                result.push(row);
            }
            if (rows.length < 500) break;
        }
        employees = result;
        const select = get('empDeptFilter');
        const previous = select.value;
        select.length = 1;
        const departments = [...new Set(employees.map(e => e.department).filter(Boolean))].sort((a,b) => a.localeCompare(b));
        departments.forEach(value => select.add(new Option(value, value)));
        if (departments.includes(previous)) select.value = previous;
        filter();
    }

    function exportDirectory() {
        const fields = ['name', 'email', 'role', 'department', 'status', 'hired_at'];
        const csvCell = value => {
            const text = String(value ?? '');
            return '"' + (/^\s*[=+@-]/.test(text) ? "'" : '') + text.replace(/"/g, '""') + '"';
        };
        const csv = [fields, ...matches.map(emp => fields.map(key => emp[key]))]
            .map(row => row.map(csvCell).join(',')).join('\r\n');
        const link = document.createElement('a');
        link.href = URL.createObjectURL(new Blob(['\ufeff',csv],{type:'text/csv;charset=utf-8'}));
        link.download = 'employees.csv';
        link.click();
        setTimeout(() => URL.revokeObjectURL(link.href), 1000);
    }

    async function reload(message = '') {
        const version = ++generation;
        const tab = current;
        const panel = get('hr-panel-' + tab);
        root.querySelectorAll('.hr-panel').forEach(node => node.classList.remove('active'));
        root.querySelectorAll('.hr-tab').forEach(node => {
            const selected = node.dataset.tab === tab;
            node.classList.toggle('active', selected);
            node.setAttribute('aria-pressed', String(selected));
        });
        const ids = ['headcount','leave','reqs','reviews'];
        const stats = values => ids.forEach((key,i) => { get('hr-stat-' + key).textContent = values[i] ?? '—'; });
        stats([]);
        feedback(t('xrm-loading', 'Loading…'));
        const summary = fetchApi('reports').then(data => {
            if (generation === version) stats([data.active + data.on_leave, data.on_leave, data.vacancies, data.pending_reviews]);
            return data;
        });
        const loaders = {
            employees:loadDirectory, recruitment:app.loadRecruitment, attendance:app.loadAttendance,
            performance:app.loadPerformance, payroll:app.loadPayroll, benefits:app.loadBenefits,
            training:app.loadTraining, reports:() => summary.then(data => app.reports(data, version))
        };
        const [detail, totals] = await Promise.allSettled([loaders[tab](version), summary]);
        if (generation !== version || !root.isConnected) return;
        if (detail.status === 'fulfilled') panel.classList.add('active');
        if (detail.status === 'rejected' || totals.status === 'rejected') {
            feedback([message,t('hr-load-failed', 'Some HR data could not be loaded. Refresh to retry.')].join(' '), true);
        } else feedback(message);
    }

    function bootHr() {
        root.querySelectorAll('.hr-tab').forEach(tab => {
            tab.onclick = () => { current = tab.dataset.tab; reload(); };
        });
        get('hrRefresh').onclick = () => reload();
        get('hrChat').onclick = () => chat({type:'app',id:'hr',name:t('app-hr-name','HR')});
        get('empSearch').oninput = filter;
        get('empDeptFilter').onchange = get('empStatusFilter').onchange = filter;
        get('hrPrev').onclick = () => { page--; showPage(); };
        get('hrNext').onclick = () => { page++; showPage(); };
        get('addEmployeeBtn').onclick = () => editEmployee();
        get('exportEmployeesBtn').onclick = exportDirectory;
        get('postJobBtn').onclick = app.postJob;
        get('runPayrollBtn').onclick = app.runPayroll;
        get('startReviewBtn').onclick = app.startReview;
        get('addCourseBtn').onclick = app.addCourse;
        const now = new Date();
        get('hrAttendanceDate').value = new Date(now.getTime() - now.getTimezoneOffset() * 60000).toISOString().slice(0,10);
        get('hrAttendanceDate').onchange = () => reload();
        reload();
    }

    Object.assign(app, { bootHr, reload, live: version => generation === version && root.isConnected });
})(window.__gbHr);
