
(function (app) {
'use strict';
const { fetchApi, esc, showFeedback, loadStats, loadTraining, loadPayroll } = app;

const loadPerformance = (...args) => app.loadPerformance(...args);

let jobsData = [];

async function loadRecruitment() {
const data = await fetchApi('/recruitment');
jobsData = (data.items || []).map(j => ({
id: j.id,
title: j.position,
department: j.department,
location: '—',
posted_date: (j.opened_at || '').slice(0, 10),
candidate_count: j.candidates || 0,
status: j.status || ''
}));
renderJobs(jobsData);
renderPipeline({});
}

function renderJobs(jobs) {
const list = document.getElementById('jobList');
list.innerHTML = jobs.map(j => `
<div class="job-card">
<div class="job-info">
<div class="job-title">${esc(j.title)}</div>
<div class="job-meta">
<span>${esc(j.department)}</span>
<span>${esc(j.location)}</span>
<span>Posted: ${esc(j.posted_date)}</span>
</div>
</div>
<div class="job-candidates">${j.candidate_count || 0} candidates</div>
<button class="btn-outline btn-view" data-id="${esc(j.id)}">View</button>
</div>
`).join('');
}

function renderPipeline(p) {
const grid = document.getElementById('pipelineGrid');
grid.innerHTML = `
<div class="pipeline-stage">
<div class="pipeline-label">Applied</div>
<div class="pipeline-count">${p.applied || 0}</div>
</div>
<div class="pipeline-stage">
<div class="pipeline-label">Screening</div>
<div class="pipeline-count">${p.screening || 0}</div>
</div>
<div class="pipeline-stage">
<div class="pipeline-label">Interview</div>
<div class="pipeline-count">${p.interview || 0}</div>
</div>
<div class="pipeline-stage">
<div class="pipeline-label">Hired</div>
<div class="pipeline-count">${p.hired || 0}</div>
</div>
`;
}

function postJob() {
GBModal.prompt('Job title / position:', async function (position) {
if (!position) return;
const department = document.getElementById('empDeptFilter') ? document.getElementById('empDeptFilter').value : '';
try {
  const data = await fetchApi('/recruitment', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ position, department })
  });
  await loadRecruitment();
  loadStats();
  showFeedback('Job posted', 'success');
} catch (e) {
  console.error('Post job failed', e);
  showFeedback('Failed to post job', 'error');
}
});
}

function viewJob(id) {
const job = jobsData.find(j => j.id === id);
if (!job) return;
showFeedback('Job: ' + (job.title || '') + ' — ' + (job.candidate_count || 0) + ' candidates', 'success');
}

async function exportEmployees() {
  try {
    const data = await fetchApi('/employees');
    const items = (data.items || []).map(e => [e.name || '', e.email || '', e.role || '', e.department || '', e.status || '']);
    const header = ['name', 'email', 'role', 'department', 'status'];
    const csv = [header, ...items].map(r => r.map(v => '"' + String(v).replace(/"/g, '""') + '"').join(',')).join('\n');
    const blob = new Blob([csv], { type: 'text/csv;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url; a.download = 'employees.csv'; a.click();
    URL.revokeObjectURL(url);
  } catch (e) { console.error('Export failed', e); }
}

async function runPayroll() {
  try {
    await fetchApi('/payroll/run', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' });
    await loadPayroll();
    showFeedback('Payroll run completed', 'success');
  } catch (e) { console.error('Run payroll failed', e); showFeedback('Payroll run failed', 'error'); }
}

function suggestedReviewName(now) {
  let year = now.getFullYear();
  let month = now.getMonth();
  try {
    const timeZone = window.localStorage.getItem('gb-timezone');
    if (timeZone) {
      const parts = new Intl.DateTimeFormat('en', {
        timeZone, calendar: 'gregory', numberingSystem: 'latn', year: 'numeric', month: 'numeric',
      }).formatToParts(now);
      year = Number(parts.find(part => part.type === 'year').value);
      month = Number(parts.find(part => part.type === 'month').value) - 1;
    }
  } catch {
    // A blocked preference store or an obsolete timezone uses the browser date.
  }
  return gbT('hr-review-cycle-suggested-name', 'Q{quarter} {year} review', {
    quarter: Math.floor(month / 3) + 1,
    year
  });
}

function startReview() {
  GBModal.prompt(gbT('hr-review-cycle-name-prompt', 'Review cycle name:'), suggestedReviewName(new Date()), async function (name) {
    const trimmed = typeof name === 'string' ? name.trim() : '';
    if (!trimmed) return;
    try {
      await fetchApi('/review-cycles', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ name: trimmed }) });
      await loadPerformance();
      loadStats();
      showFeedback(gbT('hr-review-cycle-started', 'Review cycle started'), 'success');
    } catch (e) {
      console.error('Start review failed', e);
      showFeedback(gbT('hr-review-cycle-start-failed', 'Failed to start review'), 'error');
    }
  });
}

function addCourse() {
  GBModal.prompt('Course name:', function (course) {
    if (!course) return;
    GBModal.prompt('Provider:', '', function (provider) {
      GBModal.prompt('Duration (e.g. 4h):', '', async function (duration) {
        try {
          await fetchApi('/training', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ course, provider: provider || '', duration: duration || '', assigned: 0, completed: 0, status: 'open' }) });
          await loadTraining();
          showFeedback('Course added', 'success');
        } catch (e) { console.error('Add course failed', e); showFeedback('Failed to add course', 'error'); }
      });
    });
  });
}

Object.assign(app, {
  loadRecruitment,
  renderJobs,
  renderPipeline,
  postJob,
  viewJob,
  exportEmployees,
  runPayroll,
  startReview,
  addCourse,
});
})(window.__gbHr);
