(function (app) {
    'use strict';
    const {fetchApi, get, t, esc, empty, list, badge, live} = app;
    const currency = new Intl.NumberFormat(document.documentElement.lang || undefined, {style:'currency', currency:'BRL'});
    const money = amount => amount == null ? '—' : esc(currency.format(Number(amount)));

    function rows(id, items, render) {
        get(id).innerHTML = items.map(row => '<tr>' + render(row).map(text => '<td>' + text + '</td>').join('') + '</tr>').join('') ||
            '<tr><td colspan="6">' + empty() + '</td></tr>';
    }

    async function loadPayroll(version) {
        const data = await fetchApi('payroll');
        if (!live(version)) return;
        rows('payrollBody', list(data.items), row => [
            esc(row.period_label), esc(row.employee_count),
            ...[row.gross, row.net, row.taxes].map(value => row.status === 'draft' ? '—' : money(value)),
            badge(row.status)
        ]);
    }

    async function loadBenefits(version) {
        const data = await fetchApi('benefits');
        if (!live(version)) return;
        rows('benefitsBody', list(data.items), row => [
            esc(row.plan), esc(row.provider), esc(row.type), esc(row.enrolled), money(row.monthly_cost), badge(row.status)
        ]);
    }

    async function loadTraining(version) {
        const data = await fetchApi('training');
        if (!live(version)) return;
        rows('trainingBody', list(data.items), row => [
            esc(row.course), esc(row.provider), esc(row.duration), esc(row.assigned), esc(row.completed), badge(row.status)
        ]);
    }

    function reports(data, version) {
        if (!live(version)) return;
        get('hrReportDept').innerHTML = list(data.departments).map(row =>
            '<p>' + esc(row.department || '—') + ' · ' + esc(row.count) + '</p>' +
            '<progress max="' + esc(data.total) + '" value="' + esc(row.count) + '"></progress>').join('') || empty();
        get('hrReportAttrition').textContent = data.terminated;
        get('hrReportTimeToHire').textContent = data.vacancies ? data.avg_open_days.toFixed(1) : '—';
        get('hrReportComp').textContent = t('label-active','Active') + ' · ' + data.active + ' / ' +
            t('hr-status-on-leave','On leave') + ' · ' + data.on_leave;
    }
    async function loadReports() {
        const data = await fetchApi('/reports');
        reports(data);
    }
    Object.assign(app, {loadPayroll, loadBenefits, loadTraining, reports, loadReports});
})(window.__gbHr);
