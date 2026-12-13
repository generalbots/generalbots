(function (app) {
    'use strict';
    const {fetchApi, get, t, esc, empty, list, badge, live, edit} = app;

    async function loadRecruitment(version) {
        const data = await fetchApi('recruitment');
        if (!live(version)) return;
        const jobs = list(data.items);
        app.loadCandidates(version, jobs);
        const pipeline = new Map();
        get('jobList').innerHTML = jobs.map(job => {
            pipeline.set(job.status, (pipeline.get(job.status) || 0) + 1);
            return '<article class="hr-item"><div><strong>' + esc(job.position) + '</strong><small>' +
                esc(job.department) + ' · ' + esc(job.opened_at.slice(0,10)) + '</small></div>' +
                '<span>' + esc(t('hr-candidates', 'Candidates')) + ' · ' + esc(job.candidates) + '</span>' +
                badge(job.status) + '</article>';
        }).join('') || empty();
        get('pipelineGrid').innerHTML = [...pipeline].map(([status, count]) =>
            '<div class="hr-item">' + badge(status) + '<strong>' + count + '</strong></div>').join('') || empty();
    }

    function postJob() {
        edit(t('hr-post-job','Post job'), [
            ['position', t('hr-position', 'Position')],
            ['department', t('contacts-field-department', 'Department')]
        ], data => fetchApi('recruitment', data));
    }

    function runPayroll() {
        edit(t('hr-payroll-draft','Prepare payroll draft'), [], () => fetchApi('payroll/run', {}), {
            description:t('hr-payroll-note','Save the current month’s active headcount. No pay is calculated or transferred.'),
            confirm:t('action-confirm', 'Confirm')
        });
    }

    function startReview() {
        edit(t('hr-start-new-cycle', 'Start new cycle'), [
            ['name', t('hr-cycle-name', 'Cycle name')],
            ['start_date', t('hr-start-date','Start date'), '', 'date'],
            ['end_date', t('hr-end-date','End date'), '', 'date']
        ], data => fetchApi('review-cycles', data));
    }

    function addCourse() {
        edit(t('hr-add-course', 'Add course'), [
            ['course', t('hr-col-course','Course')],
            ['provider', t('sources-model-provider', 'Provider')],
            ['duration', t('hr-col-duration', 'Duration')]
        ], data => fetchApi('training', data));
    }

    Object.assign(app, {loadRecruitment, postJob, runPayroll, startReview, addCourse});
})(window.__gbHr);
