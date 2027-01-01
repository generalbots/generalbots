(function (app) {
'use strict';
const { fetchApi, esc, escAttr, createModal, showFeedback, loadStats, loadTraining, loadPayroll,
  reviewCycleDraft, reviewCyclePromptLabel, reviewCycleStartedMessage,
  reviewCycleStartFailedMessage } = app;

const loadPerformance = (...args) => app.loadPerformance(...args);

function promptUser(message, defaultValue, failure, onOk) {
  if (!window.GBModal || typeof window.GBModal.prompt !== 'function') { showFeedback(failure, 'error'); return; }
  return window.GBModal.prompt(message, defaultValue, onOk);
}
const DEPARTMENTS = [
  { value: 'engineering', key: 'hr-dept-engineering', fallback: 'Engineering' },
  { value: 'sales', key: 'dashboards-filter-sales', fallback: 'Sales' },
  { value: 'marketing', key: 'dashboards-filter-marketing', fallback: 'Marketing' },
  { value: 'hr', key: 'hr-dept-hr', fallback: 'HR' },
  { value: 'finance', key: 'dashboards-filter-finance', fallback: 'Finance' },
  { value: 'operations', key: 'dashboards-filter-operations', fallback: 'Operations' }
];

const PIPELINE_STAGES = [
  { key: 'applied', labelKey: 'hr-pipeline-applied', fallback: 'Applied' },
  { key: 'screening', labelKey: 'hr-pipeline-screening', fallback: 'Screening' },
  { key: 'interview', labelKey: 'hr-pipeline-interview', fallback: 'Interview' },
  { key: 'hired', labelKey: 'hr-pipeline-hired', fallback: 'Hired' }
];

let jobsData = [];
let recruitmentRequest = 0;

function t(key, fallback, params) {
  let text = fallback;
  try {
    if (typeof window.gbT === 'function') text = window.gbT(key, fallback, params) || fallback;
  } catch (error) {
    text = fallback;
  }
  if (!params) return text;
  return Object.keys(params).reduce(function (out, name) {
    return out.replace(new RegExp('\\{\\s*\\$?' + name + '\\s*\\}', 'g'), String(params[name]));
  }, text);
}

function departmentLabel(value) {
  const raw = String(value == null ? '' : value).trim();
  if (!raw) return t('status-unavailable', 'Unavailable');
  const match = DEPARTMENTS.find(function (dept) {
    return dept.value === raw.toLowerCase();
  });
  return match ? t(match.key, match.fallback) : raw;
}

function statusLabel(status) {
  const raw = String(status == null ? '' : status).trim();
  const value = raw.toLowerCase();
  if (!value) return t('status-unavailable', 'Unavailable');
  if (value === 'open') return t('hr-vacancy-status-open', 'Open');
  if (value === 'closed') return t('hr-vacancy-status-closed', 'Closed');
  return raw;
}

async function loadRecruitment() {
  const request = ++recruitmentRequest;
  jobsData = [];
  const list = document.getElementById('jobList');
  if (list) list.textContent = t('xrm-loading', 'Loading…');
  try {
    const data = await fetchApi('/recruitment');
    if (request !== recruitmentRequest) return;
    const items = Array.isArray(data) ? data : (data && Array.isArray(data.items) ? data.items : null);
    if (!items) throw new Error('Invalid recruitment response');
    jobsData = items.filter(function (job) {
      return !!job && !!job.id;
    }).map(function (job) {
      const applications = measuredCount(job.applications);
      const candidates = Number.isSafeInteger(job.candidates) && job.candidates >= 0 ? job.candidates : null;
      const isPublic = job.visibility === 'public';
      return {
        id: job.id,
        title: job.position || '',
        department: job.department || '',
        opened_date: (job.opened_at || '').slice(0, 10),
        candidate_count: applications ?? candidates,
        status: job.status || '',
        visibility: isPublic ? 'public' : 'internal',
        public_state: job.public_state || (isPublic ? 'published' : 'internal'),
        public_url: isPublic && typeof job.public_url === 'string' ? job.public_url : '',
        employer: job.employer || '',
        description: job.description || '',
        location: job.location || '',
        work_mode: job.work_mode || 'onsite',
        employment_type: job.employment_type || 'full-time',
        duties: job.duties || '',
        public_language: job.public_language || 'en',
        application_deadline: job.application_deadline || '',
        applications
      };
    });
    renderJobs(jobsData);
    renderPipeline(data && data.pipeline && typeof data.pipeline === 'object' ? data.pipeline : {});
  } catch (error) {
    if (request !== recruitmentRequest) return;
    console.error('Failed to load recruitment', error);
    const host = document.getElementById('jobList');
    if (host) {
      host.innerHTML = '<div class="empty-state"><p role="status" aria-live="polite">' +
        esc(t('hr-vacancies-unavailable', 'Internal vacancies could not be loaded.')) + '</p></div>';
    }
    renderPipeline(null);
  }
}

function renderJobs(jobs) {
  const list = document.getElementById('jobList');
  if (!list) return;
  if (!jobs || !jobs.length) {
    list.innerHTML = '<div class="empty-state"><p>' +
      esc(t('hr-internal-vacancies-empty', 'No internal vacancies saved yet.')) + '</p></div>';
    return;
  }
  list.innerHTML = jobs.map(function (job) {
    const opened = job.opened_date || t('status-unavailable', 'Unavailable');
    const candidates = job.candidate_count === null
      ? t('status-unavailable', 'Unavailable')
      : t('hr-vacancy-candidates', '{count} candidates', { count: job.candidate_count });
    const viewLabel = t('hr-vacancy-view-details', 'View vacancy: {title}', {
      title: job.title || t('status-unavailable', 'Unavailable')
    });
    const publishLabel = job.visibility === 'public'
      ? t('hr-vacancy-update-public', 'Update public page')
      : t('hr-vacancy-publish', 'Publish public page');
    return `
<div class="job-card" data-job-id="${escAttr(job.id)}">
<div class="job-info">
<div class="job-title">${esc(job.title)}</div>
<div class="job-meta">
<span>${esc(departmentLabel(job.department))}</span>
<span>${esc(job.visibility === 'public' ? t('hr-vacancy-public-page', 'Public page') : t('hr-vacancy-internal', 'Internal'))}</span>
<span>${esc(t('hr-vacancy-opened', 'Opened: {date}', { date: opened }))}</span>
</div>
</div>
<div class="job-candidates">${esc(candidates)}</div>
<div class="job-actions">
<span class="badge badge-neutral">${esc(statusLabel(job.status))}</span>
<button type="button" class="btn-outline btn-publish" data-hr-publish-id="${escAttr(job.id)}">${esc(publishLabel)}</button>
<button type="button" class="btn-outline btn-view" data-id="${escAttr(job.id)}" aria-label="${escAttr(viewLabel)}">${esc(t('action-view', 'View'))}</button>
</div>
</div>
`;
  }).join('');
}

function measuredCount(value) {
  return Number.isSafeInteger(value) && value >= 0 ? value : null;
}

function renderPipeline(p) {
  const grid = document.getElementById('pipelineGrid');
  if (!grid) return;
  const source = p && typeof p === 'object' ? p : null;
  let measured = 0;
  const cards = PIPELINE_STAGES.map(function (stage) {
    const count = source ? measuredCount(source[stage.key]) : null;
    if (count !== null) measured += 1;
    const state = count !== null ? 'measured' : 'unavailable';
    const value = count !== null ? String(count) : t('status-unavailable', 'Unavailable');
    return `
<div class="pipeline-stage" data-stage="${stage.key}" data-state="${state}">
<div class="pipeline-label">${esc(t(stage.labelKey, stage.fallback))}</div>
<div class="pipeline-count">${esc(value)}</div>
</div>`;
  }).join('');
  let note = '';
  if (!source) {
    note = t('hr-pipeline-load-failed-note', 'Pipeline counts are unavailable because recruitment data could not be loaded.');
  } else if (measured === 0) {
    note = t('hr-pipeline-unavailable-note', 'Application stages are not stored for internal vacancies. Imported contacts and review decisions are not counted as applications.');
  } else if (measured < PIPELINE_STAGES.length) {
    note = t('hr-pipeline-partial-note', 'Stages without stored data are shown as unavailable.');
  }
  grid.innerHTML = cards;
  const noteEl = document.getElementById('pipelineNote');
  if (noteEl) noteEl.textContent = note;
}

function postJob() {
  const departmentOptions = DEPARTMENTS.map(function (dept) {
    return '<option value="' + escAttr(dept.value) + '">' +
      esc(t(dept.key, dept.fallback)) + '</option>';
  }).join('');
  const html = `
<div class="modal" role="document">
<div class="modal-header">
<h3 id="hrVacancyModalTitle">${esc(t('hr-add-internal-vacancy', 'Add internal vacancy'))}</h3>
<button type="button" class="modal-close" data-hr-modal-close aria-label="${escAttr(t('action-close', 'Close'))}">&times;</button>
</div>
<form id="hrVacancyForm" novalidate>
<p class="hr-queue-description">${esc(t('hr-vacancy-internal-note-public', 'Saved as an internal vacancy. No public page is created until you explicitly publish it.'))}</p>
<div class="form-group">
<label for="hrVacancyTitle">${esc(t('hr-vacancy-title-label', 'Vacancy title'))}</label>
<input type="text" id="hrVacancyTitle" maxlength="200" autocomplete="off" required>
</div>
<div class="form-group">
<label for="hrVacancyDepartment">${esc(t('contacts-field-department', 'Department'))}</label>
<select id="hrVacancyDepartment" required>
<option value="">${esc(t('hr-vacancy-select-department', 'Select a department'))}</option>
${departmentOptions}
</select>
</div>
<p class="hr-candidate-detail-status" id="hrVacancyFormStatus" role="status" aria-live="polite"></p>
<div class="form-actions">
<button type="button" class="btn-secondary" data-hr-modal-close>${esc(t('action-cancel', 'Cancel'))}</button>
<button type="submit" class="btn-primary" id="hrVacancySubmit">${esc(t('hr-save-internal-vacancy', 'Save internal vacancy'))}</button>
</div>
</form>
</div>`;
  const modal = createModal('hrVacancyModal', html, {
    returnFocus: document.getElementById('postJobBtn')
  });
  modal.overlay.setAttribute('aria-labelledby', 'hrVacancyModalTitle');
  const form = modal.overlay.querySelector('#hrVacancyForm');
  const titleInput = modal.overlay.querySelector('#hrVacancyTitle');
  const deptSelect = modal.overlay.querySelector('#hrVacancyDepartment');
  const status = modal.overlay.querySelector('#hrVacancyFormStatus');
  const submit = modal.overlay.querySelector('#hrVacancySubmit');
  if (titleInput && typeof titleInput.focus === 'function') titleInput.focus();
  if (!form) return;
  const setInvalid = function (field, invalid) {
    if (!field) return;
    if (invalid) field.setAttribute('aria-invalid', 'true');
    else field.removeAttribute('aria-invalid');
  };
  [titleInput, deptSelect].forEach(function (field) {
    if (!field) return;
    const clear = function () { setInvalid(field, false); };
    field.addEventListener('input', clear);
    field.addEventListener('change', clear);
  });
  const showError = function (message) {
    if (status) status.textContent = message;
    showFeedback(message, 'error');
  };
  form.addEventListener('submit', async function (event) {
    event.preventDefault();
    if (!submit || submit.disabled) return;
    const position = titleInput ? String(titleInput.value || '').trim() : '';
    const department = deptSelect ? String(deptSelect.value || '') : '';
    if (!position) {
      setInvalid(titleInput, true);
      setInvalid(deptSelect, false);
      showError(t('hr-vacancy-title-required', 'Enter a vacancy title.'));
      if (titleInput) titleInput.focus();
      return;
    }
    if (!DEPARTMENTS.some(function (dept) { return dept.value === department; })) {
      setInvalid(titleInput, false);
      setInvalid(deptSelect, true);
      showError(t('hr-vacancy-department-required', 'Choose a department.'));
      if (deptSelect) deptSelect.focus();
      return;
    }
    setInvalid(titleInput, false);
    setInvalid(deptSelect, false);
    if (status) status.textContent = '';
    submit.disabled = true;
    try {
      const data = await fetchApi('/recruitment', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ position: position, department: department })
      });
      if (!data || !data.item || !data.item.id) throw new Error('Invalid recruitment response');
      modal.close();
      await loadRecruitment();
      loadStats();
      showFeedback(t('hr-vacancy-saved', 'Internal vacancy saved.'), 'success');
    } catch (error) {
      console.error('Save internal vacancy failed', error);
      submit.disabled = false;
      showError(t('hr-vacancy-save-failed', 'Could not save the internal vacancy.'));
    }
  });
}

function viewJob(id) {
  const job = app.getRecruitmentJob(id);
  if (!job) {
    showFeedback(t('hr-vacancy-not-found', 'Vacancy details are unavailable. Reload the list.'), 'error');
    return;
  }
  const title = job.title || t('status-unavailable', 'Unavailable');
  const opened = job.opened_date || t('status-unavailable', 'Unavailable');
  const visibilityText = job.visibility === 'public'
    ? t('hr-vacancy-public-published', 'Published public page')
    : (job.public_state === 'closed'
      ? t('hr-vacancy-public-closed', 'Withdrawn from the public site')
      : t('hr-vacancy-public-internal', 'Internal only — no public page'));
  const publicHint = job.visibility === 'public'
    ? ''
    : `<p class="hr-queue-hint">${esc(t('hr-vacancy-public-create-hint', 'Publish this vacancy only when you are ready to show it on the public careers page.'))}</p>`;
  const publicUrl = job.public_url
    ? `<div class="form-group">
<div class="stat-label">${esc(t('hr-vacancy-public-url', 'Public URL'))}</div>
<div><a class="hr-public-link" href="${escAttr(job.public_url)}" target="_blank" rel="noopener noreferrer">${esc(job.public_url)}</a></div>
</div>`
    : '';
  const publishLabel = job.visibility === 'public'
    ? t('hr-vacancy-update-public', 'Update public page')
    : t('hr-vacancy-publish', 'Publish public page');
  const withdrawButton = job.public_state === 'published'
    ? `<button type="button" class="btn-outline" data-hr-withdraw-id="${escAttr(job.id)}">${esc(t('hr-vacancy-withdraw-public', 'Withdraw public page'))}</button>`
    : '';
  const applicationCount = job.applications === null
    ? t('status-unavailable', 'Unavailable')
    : t('hr-vacancy-applications-count', '{count} applications', { count: job.applications });
  const html = `
<div class="modal" role="document">
<div class="modal-header">
<h3 id="hrJobDetailTitle">${esc(title)}</h3>
<button type="button" class="modal-close" data-hr-modal-close aria-label="${escAttr(t('action-close', 'Close'))}">&times;</button>
</div>
<p class="hr-queue-description">${esc(t('hr-vacancy-details', 'Internal vacancy details'))}</p>
<div class="form-group">
<div class="stat-label">${esc(t('contacts-field-department', 'Department'))}</div>
<div>${esc(departmentLabel(job.department))}</div>
</div>
<div class="form-group">
<div class="stat-label">${esc(t('label-status', 'Status'))}</div>
<div><span class="badge badge-neutral">${esc(statusLabel(job.status))}</span></div>
</div>
<div class="form-group">
<div class="stat-label">${esc(t('hr-vacancy-visibility', 'Visibility'))}</div>
<div role="status">${esc(visibilityText)}</div>
${publicHint}
</div>
${publicUrl}
<div class="form-group">
<div class="stat-label">${esc(t('hr-vacancy-opened-label', 'Opened date'))}</div>
<div>${esc(opened)}</div>
</div>
<div class="form-group">
<div class="stat-label">${esc(t('hr-vacancy-public-posting', 'Public posting'))}</div>
<div class="form-actions">
<button type="button" class="btn-outline" data-hr-publish-id="${escAttr(job.id)}">${esc(publishLabel)}</button>
${withdrawButton}
</div>
</div>
<div class="form-group">
<div class="stat-label">${esc(t('hr-vacancy-applications-title', 'Applications'))}</div>
<p>${esc(applicationCount)}</p>
<p class="hr-queue-hint">${esc(t('hr-vacancy-applications-stages-note', 'Stages come from stored applications; advance or reject each candidate here.'))}</p>
<div id="hrJobApplications" class="hr-applications-list" role="status" aria-live="polite">${esc(t('label-loading', 'Loading...'))}</div>
</div>
<div class="form-actions">
<button type="button" class="btn-secondary" data-hr-modal-close>${esc(t('action-close', 'Close'))}</button>
</div>
</div>`;
  const origin = Array.prototype.find.call(document.querySelectorAll('#jobList .btn-view'), function (button) {
    return button.getAttribute('data-id') === String(id);
  }) || null;
  const modal = createModal('hrJobDetailModal', html, { returnFocus: origin });
  modal.overlay.setAttribute('aria-labelledby', 'hrJobDetailTitle');
  const closeBtn = modal.overlay.querySelector('[data-hr-modal-close]');
  if (closeBtn && typeof closeBtn.focus === 'function') closeBtn.focus();
  if (typeof app.loadVacancyApplications === 'function') {
    app.loadVacancyApplications(job.id, modal.overlay);
  }
}

async function exportEmployees(signal) {
  if (signal?.aborted) return;
  try {
    const data = await fetchApi('/employees', { signal });
    if (signal?.aborted) return;
    const items = (data.items || []).map(e => [e.name || '', e.email || '', e.role || '', e.department || '', e.status || '']);
    const header = ['name', 'email', 'role', 'department', 'status'];
    const csv = [header, ...items].map(r => r.map(v => '"' + String(v).replace(/"/g, '""') + '"').join(',')).join('\n');
    const blob = new Blob([csv], { type: 'text/csv;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url; a.download = 'employees.csv'; a.click();
    URL.revokeObjectURL(url);
  } catch (e) {
    if (!signal?.aborted) showFeedback(app.t('hr-load-failed', 'Some HR data could not be loaded. Refresh to retry.'), 'error');
  }
}

async function runPayroll() {
  try {
    await fetchApi('/payroll/run', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: '{}' });
    await loadPayroll();
    showFeedback('Payroll run completed', 'success');
  } catch (e) { console.error('Run payroll failed', e); showFeedback('Payroll run failed', 'error'); }
}

function startReview() {
  // #4096 — the suggestion comes from the local calendar quarter (or the
  // organization's declared period), and the user can still rename it.
  const draft = reviewCycleDraft();
  promptUser(reviewCyclePromptLabel(), draft.name, reviewCycleStartFailedMessage(), async function (name) {
    const cycleName = String(name == null ? '' : name).trim();
    if (!cycleName) return;
    const body = { name: cycleName };
    if (draft.startDate && draft.endDate) {
      body.start_date = draft.startDate;
      body.end_date = draft.endDate;
    }
    try {
      await fetchApi('/review-cycles', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });
      await loadPerformance();
      if (typeof app.loadReviewRoster === 'function') await app.loadReviewRoster(true);
      loadStats();
      showFeedback(reviewCycleStartedMessage(), 'success');
    } catch (e) { console.error('Start review failed', e); showFeedback(reviewCycleStartFailedMessage(), 'error'); }
  });
}

function addCourse() {
  promptUser('Course name:', '', 'Failed to add course', function (course) {
    if (!course) return;
    promptUser('Provider:', '', 'Failed to add course', function (provider) {
      promptUser('Duration (e.g. 4h):', '', 'Failed to add course', async function (duration) {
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
  getRecruitmentJob: function (id) {
    return jobsData.find(function (row) {
      return String(row.id) === String(id);
    }) || null;
  },
  exportEmployees,
  runPayroll,
  startReview,
  addCourse,
});
})(window.__gbHr);
