/* #4442 — explicit public vacancy publication, withdrawal and applicant list. */
(function (app) {
'use strict';
if (!app) return;
const { fetchApi, esc, escAttr, createModal, showFeedback } = app;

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

function option(value, label, selected) {
  return '<option value="' + escAttr(value) + '"' +
    (String(selected || '') === String(value) ? ' selected' : '') + '>' +
    esc(label) + '</option>';
}

function workModeLabel(value) {
  if (value === 'remote') return t('hr-vacancy-work-mode-remote', 'Remote');
  if (value === 'hybrid') return t('hr-vacancy-work-mode-hybrid', 'Hybrid');
  return t('hr-vacancy-work-mode-onsite', 'On-site');
}

function employmentLabel(value) {
  if (value === 'part-time') return t('hr-employment-part-time', 'Part time');
  if (value === 'contractor') return t('hr-employment-contractor', 'Contractor');
  if (value === 'intern') return t('hr-employment-intern', 'Intern');
  if (value === 'temporary') return t('hr-vacancy-employment-temporary', 'Temporary');
  return t('hr-employment-full-time', 'Full time');
}

function findJob(id) {
  if (typeof app.getRecruitmentJob === 'function') {
    return app.getRecruitmentJob(id);
  }
  return null;
}

function openPublicationModal(id) {
  const job = findJob(id);
  if (!job) {
    showFeedback(t('hr-vacancy-not-found', 'Vacancy details are unavailable. Reload the list.'), 'error');
    return;
  }
  if (job.public_state === 'closed') {
    showFeedback(t('hr-vacancy-public-closed', 'Withdrawn from the public site'), 'error');
    return;
  }
  const editing = job.visibility === 'public';
  // This editor replaces the details dialog, so its active element will be
  // disconnected before close. Return to the View control for this vacancy.
  const returnFocus = Array.prototype.find.call(
    document.querySelectorAll('#jobList .btn-view'),
    function (button) { return button.getAttribute('data-id') === String(id); }
  ) || (document.activeElement && document.activeElement !== document.body
    ? document.activeElement : null);
  const workModes = ['onsite', 'hybrid', 'remote'].map(function (value) {
    return option(value, workModeLabel(value), job.work_mode);
  }).join('');
  const employmentTypes = ['full-time', 'part-time', 'contractor', 'intern', 'temporary'].map(function (value) {
    return option(value, employmentLabel(value), job.employment_type);
  }).join('');
  const languages = ['en', 'pt-BR', 'es', 'fr', 'de', 'it', 'ru', 'ja', 'ko', 'zh-CN'].map(function (value) {
    return option(value, value, job.public_language);
  }).join('');
  const html = `
<div class="modal" role="document">
<div class="modal-header">
<h3 id="hrPublicationTitle">${esc(t(editing ? 'hr-vacancy-edit-public-title' : 'hr-vacancy-publish-title', editing ? 'Edit public vacancy' : 'Publish public vacancy'))}</h3>
<button type="button" class="modal-close" data-hr-modal-close aria-label="${escAttr(t('action-close', 'Close'))}">&times;</button>
</div>
<p class="hr-queue-description">${esc(t('hr-vacancy-publish-note', 'Publishing creates a public page. Internal HR notes stay private.'))}</p>
<form id="hrPublicationForm" novalidate>
<div class="form-group">
<label for="hrPubEmployer">${esc(t('hr-vacancy-employer-label', 'Employer'))}</label>
<input type="text" id="hrPubEmployer" maxlength="200" autocomplete="off" required value="${escAttr(job.employer)}">
</div>
<div class="form-row">
<div class="form-group">
<label for="hrPubWorkMode">${esc(t('hr-vacancy-work-mode-label', 'Work arrangement'))}</label>
<select id="hrPubWorkMode" required>${workModes}</select>
</div>
<div class="form-group">
<label for="hrPubEmploymentType">${esc(t('hr-vacancy-employment-type-label', 'Employment type'))}</label>
<select id="hrPubEmploymentType" required>${employmentTypes}</select>
</div>
</div>
<div class="form-row">
<div class="form-group">
<label for="hrPubLocation">${esc(t('hr-vacancy-location-label', 'Location'))}</label>
<input type="text" id="hrPubLocation" maxlength="200" autocomplete="off" value="${escAttr(job.location)}">
</div>
<div class="form-group">
<label for="hrPubDeadline">${esc(t('hr-vacancy-deadline-label', 'Application deadline'))}</label>
<input type="date" id="hrPubDeadline" value="${escAttr(job.application_deadline)}">
<p class="hr-queue-hint">${esc(t('hr-vacancy-deadline-hint', 'Optional. Applications stop after this date.'))}</p>
</div>
</div>
<div class="form-group">
<label for="hrPubLanguage">${esc(t('hr-vacancy-language-label', 'Public page language'))}</label>
<select id="hrPubLanguage" required>${languages}</select>
</div>
<div class="form-group">
<label for="hrPubDescription">${esc(t('hr-vacancy-description-label', 'Description'))}</label>
<textarea id="hrPubDescription" rows="4" maxlength="5000" required>${esc(job.description)}</textarea>
</div>
<div class="form-group">
<label for="hrPubDuties">${esc(t('hr-vacancy-duties-label', 'Duties'))}</label>
<textarea id="hrPubDuties" rows="4" maxlength="5000" required>${esc(job.duties)}</textarea>
</div>
<p class="hr-candidate-detail-status" id="hrPublicationStatus" role="status" aria-live="polite"></p>
<div class="form-actions">
<button type="button" class="btn-secondary" data-hr-modal-close>${esc(t('action-cancel', 'Cancel'))}</button>
<button type="submit" class="btn-primary" id="hrPublicationSubmit">${esc(t(editing ? 'hr-vacancy-update-public' : 'hr-vacancy-publish', editing ? 'Update public page' : 'Publish public page'))}</button>
</div>
</form>
</div>`;
  const modal = createModal('hrPublicationModal', html, { returnFocus: returnFocus });
  const form = modal.overlay.querySelector('#hrPublicationForm');
  if (!form) return;
  const fields = {
    employer: modal.overlay.querySelector('#hrPubEmployer'),
    work_mode: modal.overlay.querySelector('#hrPubWorkMode'),
    employment_type: modal.overlay.querySelector('#hrPubEmploymentType'),
    location: modal.overlay.querySelector('#hrPubLocation'),
    deadline: modal.overlay.querySelector('#hrPubDeadline'),
    language: modal.overlay.querySelector('#hrPubLanguage'),
    description: modal.overlay.querySelector('#hrPubDescription'),
    duties: modal.overlay.querySelector('#hrPubDuties'),
    status: modal.overlay.querySelector('#hrPublicationStatus'),
    submit: modal.overlay.querySelector('#hrPublicationSubmit')
  };
  if (fields.employer && typeof fields.employer.focus === 'function') fields.employer.focus();
  const showError = function (message, field) {
    if (fields.status) fields.status.textContent = message;
    if (field) {
      field.setAttribute('aria-invalid', 'true');
      if (typeof field.focus === 'function') field.focus();
    }
    showFeedback(message, 'error');
  };
  Object.keys(fields).forEach(function (name) {
    const field = fields[name];
    if (!field || !field.addEventListener) return;
    const clear = function () { field.removeAttribute('aria-invalid'); };
    field.addEventListener('input', clear);
    field.addEventListener('change', clear);
  });
  form.addEventListener('submit', async function (event) {
    event.preventDefault();
    if (!fields.submit || fields.submit.disabled) return;
    const employer = fields.employer ? fields.employer.value.trim() : '';
    const workMode = fields.work_mode ? fields.work_mode.value : 'onsite';
    const location = fields.location ? fields.location.value.trim() : '';
    const description = fields.description ? fields.description.value.trim() : '';
    const duties = fields.duties ? fields.duties.value.trim() : '';
    if (!employer) {
      showError(t('hr-vacancy-employer-required', 'Enter the employer name.'), fields.employer);
      return;
    }
    if (workMode !== 'remote' && !location) {
      showError(t('hr-vacancy-location-required', 'Enter a location or choose remote.'), fields.location);
      return;
    }
    if (!description) {
      showError(t('hr-vacancy-description-required', 'Enter a description.'), fields.description);
      return;
    }
    if (!duties) {
      showError(t('hr-vacancy-duties-required', 'Enter the duties.'), fields.duties);
      return;
    }
    if (fields.status) fields.status.textContent = t('label-loading', 'Loading...');
    fields.submit.disabled = true;
    try {
      const data = await fetchApi('/recruitment/' + encodeURIComponent(job.id) + '/publish', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          employer: employer,
          work_mode: workMode,
          employment_type: fields.employment_type ? fields.employment_type.value : 'full-time',
          location: location,
          public_language: fields.language ? fields.language.value : 'en',
          application_deadline: fields.deadline ? fields.deadline.value : '',
          description: description,
          duties: duties
        })
      });
      if (!data || !data.item || !data.item.id) throw new Error('Invalid publication response');
      modal.close();
      await app.loadRecruitment();
      if (typeof app.loadStats === 'function') app.loadStats();
      showFeedback(t('hr-vacancy-public-saved', 'Public page saved.'), 'success');
    } catch (error) {
      console.error('Save public vacancy failed', error);
      fields.submit.disabled = false;
      showError(t('hr-vacancy-public-save-failed', 'Could not save the public page.'));
    }
  });
}

async function withdrawVacancy(id) {
  if (!id) return;
  const prompt = t('hr-vacancy-public-withdraw-confirm', 'Withdraw this public page? New applications will stop immediately.');
  if (typeof window.confirm === 'function' && !window.confirm(prompt)) return;
  try {
    await fetchApi('/recruitment/' + encodeURIComponent(id) + '/withdraw', { method: 'POST' });
    const overlay = document.getElementById('hrJobDetailModal');
    if (overlay && overlay.parentNode) overlay.parentNode.removeChild(overlay);
    await app.loadRecruitment();
    if (typeof app.loadStats === 'function') app.loadStats();
    showFeedback(t('hr-vacancy-public-withdrawn', 'Public page withdrawn. New applications are closed.'), 'success');
  } catch (error) {
    console.error('Withdraw public vacancy failed', error);
    showFeedback(t('hr-vacancy-public-withdraw-failed', 'Could not withdraw the public page.'), 'error');
  }
}

function applicationStage(raw) {
  const value = String(raw || '').trim().toLowerCase();
  if (value === 'applied' || value === 'received' || !value) return 'received';
  if (value === 'screening' || value === 'interview' || value === 'hired' || value === 'rejected') return value;
  return value;
}

function applicationStageLabel(stage) {
  const fallback = {
    received: 'Applied',
    screening: 'Screening',
    interview: 'Interview',
    hired: 'Hired',
    rejected: 'Rejected'
  };
  const key = 'hr-application-stage-' + stage;
  return t(key, fallback[stage] || stage);
}

function nextApplicationStage(stage) {
  if (stage === 'received') return 'screening';
  if (stage === 'screening') return 'interview';
  if (stage === 'interview') return 'hired';
  return '';
}

async function updateApplicationStage(button) {
  if (!button || button.disabled) return;
  const applicationId = button.getAttribute('data-hr-app-id');
  const vacancyId = button.getAttribute('data-hr-app-vacancy');
  const stage = button.getAttribute('data-hr-app-stage');
  if (!applicationId || !vacancyId || !stage) return;
  button.disabled = true;
  try {
    await fetchApi('/recruitment/' + encodeURIComponent(vacancyId) + '/applications/' +
      encodeURIComponent(applicationId) + '/stage', {
      method: 'POST',
      headers: {'Content-Type': 'application/json'},
      body: JSON.stringify({stage: stage})
    });
    showFeedback(t('hr-application-stage-updated', 'Application stage updated.'), 'success');
    if (typeof app.loadRecruitment === 'function') await app.loadRecruitment();
    const modal = document.getElementById('hrJobDetailModal');
    await loadVacancyApplications(vacancyId, modal || document);
  } catch (error) {
    button.disabled = false;
    const status = String(error && error.status);
    const denied = status === '401' || status === '403';
    showFeedback(denied
      ? t('hr-queue-restricted', 'HR administrator access required')
      : t('hr-application-stage-failed', 'Could not update the application stage.'), 'error');
  }
}

async function loadVacancyApplications(id, root) {
  const host = (root && root.querySelector ? root.querySelector('#hrJobApplications') : null) ||
    document.getElementById('hrJobApplications');
  if (!host) return;
  host.textContent = t('label-loading', 'Loading...');
  try {
    const data = await fetchApi('/recruitment/' + encodeURIComponent(id) + '/applications');
    const items = Array.isArray(data && data.items) ? data.items : [];
    if (!items.length) {
      host.innerHTML = '<p class="hr-queue-hint">' +
        esc(t('hr-vacancy-applications-empty', 'No applications received yet.')) + '</p>';
      return;
    }
    const rows = items.map(function (item) {
      const when = String(item.created_at || '').slice(0, 10);
      const contact = [item.email, item.phone].filter(Boolean).map(esc).join(' · ');
      const stage = applicationStage(item.status);
      const next = nextApplicationStage(stage);
      const actions = [];
      if (next) {
        actions.push('<button type="button" class="btn-primary" data-hr-app-stage="' + escAttr(next) +
          '" data-hr-app-id="' + escAttr(item.id) + '" data-hr-app-vacancy="' + escAttr(item.vacancy_id || id) + '">' +
          esc(t('hr-application-advance-to', 'Advance to {stage}', {stage: applicationStageLabel(next)})) + '</button>');
      }
      if (stage !== 'rejected' && stage !== 'hired') {
        actions.push('<button type="button" class="btn-secondary" data-hr-app-stage="rejected" data-hr-app-id="' +
          escAttr(item.id) + '" data-hr-app-vacancy="' + escAttr(item.vacancy_id || id) + '">' +
          esc(t('hr-application-reject', 'Reject')) + '</button>');
      } else if (stage === 'rejected') {
        actions.push('<button type="button" class="btn-secondary" data-hr-app-stage="screening" data-hr-app-id="' +
          escAttr(item.id) + '" data-hr-app-vacancy="' + escAttr(item.vacancy_id || id) + '">' +
          esc(t('hr-application-reopen', 'Reopen')) + '</button>');
      }
      const badgeClass = stage === 'hired' ? 'badge-success' : (stage === 'rejected' ? 'badge-danger' : 'badge-info');
      return '<li class="hr-application-row" data-application-id="' + escAttr(item.id) + '">' +
        '<div><strong>' + esc(item.full_name || '') + '</strong><span>' + contact + '</span>' +
        (when ? '<span>' + esc(when) + '</span>' : '') + '</div>' +
        '<span class="badge ' + badgeClass + '">' + esc(applicationStageLabel(stage)) + '</span>' +
        '<div class="header-actions">' + actions.join('') + '</div></li>';
    }).join('');
    host.innerHTML = '<ul class="hr-applications-ul">' + rows + '</ul>';
  } catch (error) {
    const status = error && error.status;
    const restricted = String(status) === '401' || String(status) === '403';
    host.innerHTML = '<p class="hr-queue-hint">' + esc(t(
      restricted ? 'hr-vacancy-applications-restricted' : 'hr-vacancy-applications-load-failed',
      restricted ? 'Applications require HR administrator access.' : 'Applications could not be loaded.'
    )) + '</p>';
  }
}

document.addEventListener('click', function (event) {
  const target = event.target && event.target.closest ? event.target : null;
  if (!target) return;
  const stage = target.closest('[data-hr-app-stage]');
  if (stage) {
    updateApplicationStage(stage);
    return;
  }
  const publish = target.closest('[data-hr-publish-id]');
  if (publish) {
    openPublicationModal(publish.getAttribute('data-hr-publish-id'));
    return;
  }
  const withdraw = target.closest('[data-hr-withdraw-id]');
  if (withdraw) {
    withdrawVacancy(withdraw.getAttribute('data-hr-withdraw-id'));
  }
});

Object.assign(app, {
  openPublicationModal,
  withdrawVacancy,
  loadVacancyApplications,
  updateApplicationStage
});
})(window.__gbHr);
