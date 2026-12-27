
(function (app) {
'use strict';
const { esc, escAttr } = app;
const rp = app.reviewProgress;
const state = rp.state;
const t = rp.t;
const itemKey = rp.itemKey;
const draftKey = rp.draftKey;
const canonicalStage = rp.canonicalStage;
const nextActor = rp.nextActor;
const stageLabel = rp.stageLabel;
const deriveCounters = rp.deriveCounters;
const groupRoster = rp.groupRoster;
const rosterLabel = rp.rosterLabel;
const visibleText = rp.visibleText;
const sectionVisibility = rp.sectionVisibility;
const formatDate = rp.formatDate;
const notice = rp.notice;
const badge = rp.badge;
const emptyBlock = rp.emptyBlock;

function renderRoster() {
  const root = document.getElementById('hrReviewRoster');
  if (!root) return;
  const countEl = document.getElementById('hrReviewCount');
  const counters = deriveCounters(state.items);
  const statusEl = document.getElementById('hrReviewStatus');
  if (statusEl) {
    statusEl.textContent = state.rosterStatus === 'loading'
      ? t('hr-review-loading', 'Loading reviews…')
      : (state.rosterStatus === 'error' ? t('hr-review-load-error', 'Reviews could not be loaded.') : '');
  }
  if (countEl) {
    countEl.textContent = state.items.length
      ? t('hr-review-count', '{done} of {total} reviews complete', { done: counters.completed, total: counters.total })
      : '';
  }
  if (state.rosterStatus === 'loading' || state.rosterStatus === 'idle') {
    root.innerHTML = emptyBlock('hr-review-loading', 'Loading reviews…');
    return;
  }
  if (state.rosterStatus === 'error') {
    root.innerHTML = '<div class="hr-review-error" role="alert">' +
      '<p>' + esc(t('hr-review-load-error', 'Reviews could not be loaded.')) + '</p>' +
      '<button type="button" class="btn-secondary" data-review-action="retry-roster">' +
      esc(t('hr-review-retry', 'Try again')) + '</button></div>';
    return;
  }
  if (!state.cycle) {
    root.innerHTML = emptyBlock('hr-review-empty-cycle', 'No active review cycle. Start a cycle to open the review roster.');
    return;
  }
  if (!state.items.length) {
    root.innerHTML = emptyBlock('hr-review-empty-roster', 'No employees are enrolled in this cycle yet.');
    return;
  }
  root.innerHTML = groupRoster(state.items).map((group) =>
    '<section class="hr-review-group" aria-labelledby="hr-review-stage-' + group.stage + '">' +
      '<h3 class="hr-review-stage" id="hr-review-stage-' + group.stage + '">' +
        esc(stageLabel(group.stage)) + ' <span class="hr-review-tally">' + group.items.length + '</span></h3>' +
      '<ul class="hr-review-people" role="list">' +
        group.items.map((item) => {
          const key = itemKey(item);
          const selected = state.selectedKey === key;
          const pending = nextActor(item) === 'employee' && state.viewerEmail &&
            String(item.employee_email || '').toLowerCase() === String(state.viewerEmail).toLowerCase();
          return '<li><button type="button" class="hr-review-person' + (selected ? ' is-selected' : '') + '"' +
            ' data-review-key="' + escAttr(key) + '" data-employee-id="' + escAttr(item.employee_id) + '"' +
            ' aria-pressed="' + (selected ? 'true' : 'false') + '">' +
            '<span class="hr-review-name">' + esc(rosterLabel(item, state.items)) + '</span>' +
            '<span class="hr-review-meta">' + badge(stageLabel(canonicalStage(item)), rp.STAGE_BADGES[canonicalStage(item)]) +
              (pending ? ' <span class="hr-review-pending">' + esc(t('hr-review-pending-you', 'Pending your input')) + '</span>' : '') +
              (item.open_followups ? ' <span class="hr-review-followups-count">' + esc(t('hr-review-followup-open', 'Open')) + ': ' + Number(item.open_followups) + '</span>' : '') +
            '</span></button></li>';
        }).join('') +
      '</ul></section>').join('');
}

function detailHeader(detail) {
  const name = detail.employee_name || detail.employee_email || '';
  const stage = canonicalStage(detail);
  return '<header class="hr-review-detail-header">' +
    '<div><h3 class="hr-review-detail-name">' + esc(name) + '</h3>' +
    '<p class="hr-review-detail-id">' + esc(t('hr-review-employee-id', 'Employee ID')) + ': ' +
      esc(String(detail.employee_id || '').slice(0, 8)) + '</p></div>' +
    badge(stageLabel(stage), rp.STAGE_BADGES[stage]) + '</header>';
}

function renderReviewer(detail) {
  const viewer = detail.viewer || {};
  const reviewer = detail.reviewer_name || detail.reviewer_email || '';
  const options = state.items.map((item) =>
    '<option value="' + escAttr(item.employee_id) + '"' +
      (item.employee_id === detail.reviewer_id ? ' selected' : '') + '>' +
      esc(rosterLabel(item, state.items)) + '</option>').join('');
  return '<div class="hr-review-reviewer">' +
    '<span class="hr-review-label">' + esc(t('hr-review-reviewer', 'Reviewer')) + ':</span> ' +
    '<strong>' + esc(reviewer || '—') + '</strong>' +
    (viewer.can_assign_reviewer
      ? '<label class="hr-review-inline"><span>' + esc(t('hr-review-reviewer-change', 'Change reviewer')) + '</span>' +
        '<select id="hrReviewReviewer" class="filter-select">' + options + '</select></label>' +
        '<button type="button" class="btn-secondary" data-review-action="assign-reviewer">' +
        esc(t('hr-review-reviewer-change', 'Change reviewer')) + '</button>'
      : '') + '</div>';
}

function renderEvidence(detail) {
  const rows = Array.isArray(detail.evidence) ? detail.evidence : [];
  return '<section class="hr-review-block"><h4>' + esc(t('hr-review-dated-evidence', 'Dated evidence')) + '</h4>' +
    (rows.length
      ? '<ol class="hr-review-evidence">' + rows.map((row) =>
          '<li><time datetime="' + escAttr(row.occurred_at || '') + '">' + esc(formatDate(row.occurred_at)) + '</time>' +
          ' <span>' + esc(row.body || '') + '</span></li>').join('') + '</ol>'
      : emptyBlock('hr-review-evidence-empty', 'No evidence recorded yet.')) + '</section>';
}

function renderInputBlock(detail, section) {
  const viewer = detail.viewer || {};
  const role = viewer.role || 'hr';
  const fieldDraftKey = draftKey(detail, section);
  const canEdit = section === 'self'
    ? viewer.can_edit_self
    : (viewer.can_edit_feedback || viewer.can_manage_review);
  const visibility = sectionVisibility(role, section);
  const shared = detail.shared || {};
  const sharedText = section === 'self' ? shared.self : shared.feedback;
  const sharedAt = section === 'self' ? detail.self_shared_at : detail.feedback_shared_at;
  const rating = section === 'self' ? detail.self_rating : detail.manager_rating;
  const heading = section === 'self'
    ? t('hr-review-employee-input', 'Employee input')
    : t('hr-review-manager-feedback', 'Manager feedback');
  const hint = section === 'self'
    ? t('hr-review-employee-input-hint', 'This draft stays private until you share it.')
    : t('hr-review-manager-feedback-hint', 'Share feedback to let the employee read it.');
  const textareaId = 'hrReview' + section + 'Text';
  const value = Object.prototype.hasOwnProperty.call(state.drafts, fieldDraftKey)
    ? state.drafts[fieldDraftKey] : visibleText(detail, role, section);
  let body = '<section class="hr-review-block" data-review-block="' + section + '"><h4>' + esc(heading) + '</h4>';
  body += '<p class="hr-review-visibility">' + esc(visibility === 'private'
    ? t('hr-review-private-draft', 'Private draft') : t('hr-review-shared', 'Shared')) + '</p>';
  if (canEdit) {
    body += '<p class="hr-review-hint">' + esc(hint) + '</p>' +
      '<label class="hr-review-field" for="' + textareaId + '">' + esc(heading) + '</label>' +
      '<textarea id="' + textareaId + '" class="hr-review-textarea" rows="5" data-review-section="' + section + '">' +
      esc(value) + '</textarea>' +
      '<label class="hr-review-field"><span>' + esc(t('hr-review-rating', 'Rating')) + '</span>' +
      '<select class="filter-select" data-review-rating="' + section + '">' +
      '<option value="">' + esc(t('hr-review-rating-none', 'No rating')) + '</option>' +
      [1, 2, 3, 4, 5].map((score) => '<option value="' + score + '"' +
        (Number(rating) === score ? ' selected' : '') + '>' + score + ' / 5</option>').join('') +
      '</select></label>' +
      '<label class="hr-review-check"><input type="checkbox" data-review-share="' + section + '"' +
        (sharedText ? ' checked' : '') + '> ' +
        esc(section === 'self'
          ? t('hr-review-share', 'Share with the reviewer')
          : t('hr-review-share-feedback', 'Share feedback with the employee')) + '</label>' +
      '<button type="button" class="btn-primary" data-review-action="save-' + section + '">' +
        esc(section === 'self'
          ? t('hr-review-save-draft', 'Save draft')
          : t('hr-review-save-feedback', 'Save feedback')) + '</button>';
  } else {
    body += sharedText
      ? '<div class="hr-review-shared-text">' + esc(sharedText) + '</div>' +
        (sharedAt ? '<p class="hr-review-date">' + esc(formatDate(sharedAt)) + '</p>' : '') +
        (rating ? '<p class="hr-review-rating">' +
          esc(t('hr-review-rating-value', 'Rating: {rating} / 5', { rating: rating })) + '</p>' : '')
      : emptyBlock('hr-review-not-shared', 'Not shared yet');
  }
  return body + '</section>';
}

function renderAcknowledgment(detail) {
  const viewer = detail.viewer || {};
  const agreement = String(detail.agreement || 'none').toLowerCase();
  const heading = esc(t('hr-review-acknowledge', 'Acknowledge receipt'));
  if (!viewer.can_acknowledge) {
    if (!detail.acknowledged_at && agreement === 'none') return '';
    return '<section class="hr-review-block"><h4>' + heading + '</h4>' +
      (detail.acknowledged_at
        ? '<p>' + esc(t('hr-review-acknowledged', 'Receipt acknowledged on {date}', { date: formatDate(detail.acknowledged_at) })) + '</p>'
        : '') +
      (agreement !== 'none' ? '<p>' + badge(agreement, agreement === 'agree' ? 'badge-success' : 'badge-warning') + '</p>' : '') +
      '</section>';
  }
  return '<section class="hr-review-block" data-review-block="ack"><h4>' + heading + '</h4>' +
    '<p class="hr-review-hint">' + esc(t('hr-review-agreement-separate', 'Acknowledging receipt does not mean you agree.')) + '</p>' +
    (detail.acknowledged_at
      ? '<p class="hr-review-date">' + esc(t('hr-review-acknowledged', 'Receipt acknowledged on {date}', { date: formatDate(detail.acknowledged_at) })) + '</p>'
      : '<button type="button" class="btn-secondary" data-review-action="acknowledge">' + heading + '</button>') +
    '<div class="hr-review-agreement" role="group" aria-label="' +
      escAttr(t('hr-review-agreement-separate', 'Acknowledging receipt does not mean you agree.')) + '">' +
      '<button type="button" class="btn-secondary" data-review-action="agree" aria-pressed="' +
        (agreement === 'agree' ? 'true' : 'false') + '">' + esc(t('hr-review-agree', 'Agree')) + '</button>' +
      '<button type="button" class="btn-secondary" data-review-action="disagree" aria-pressed="' +
        (agreement === 'disagree' ? 'true' : 'false') + '">' + esc(t('hr-review-disagree', 'Disagree')) + '</button>' +
    '</div></section>';
}

function renderFollowUps(detail) {
  const rows = Array.isArray(detail.followups) ? detail.followups : [];
  const canAdd = !!(detail.viewer && detail.viewer.can_add_followup);
  const list = rows.length ? '<ul class="hr-review-followup-list">' + rows.map((row) =>
    '<li class="hr-review-followup" data-followup-id="' + escAttr(row.id) + '">' +
      '<span class="hr-review-followup-title">' + esc(row.title) + '</span>' +
      '<span class="hr-review-followup-meta">' +
        esc(t('hr-review-followup-owned-by', 'Owner: {owner}', { owner: row.owner_email || '' })) + ' · ' +
        esc(t('hr-review-followup-due-on', 'Due: {date}', { date: formatDate(row.due_date) })) + ' · ' +
        badge(row.status === 'done' ? t('hr-review-followup-done', 'Done') : t('hr-review-followup-open', 'Open'),
          row.status === 'done' ? 'badge-success' : 'badge-info') + '</span>' +
      (row.status === 'done'
        ? '<button type="button" class="btn-secondary" data-review-action="reopen-followup" data-followup-id="' +
          escAttr(row.id) + '">' + esc(t('hr-review-followup-reopen', 'Reopen')) + '</button>'
        : '<button type="button" class="btn-secondary" data-review-action="complete-followup" data-followup-id="' +
          escAttr(row.id) + '">' + esc(t('hr-review-followup-done', 'Done')) + '</button>') +
    '</li>').join('') + '</ul>' : emptyBlock('hr-review-followup-empty', 'No agreed follow-ups yet.');
  const form = canAdd ? '<div class="hr-review-followup-form">' +
    '<label class="hr-review-field">' + esc(t('hr-review-followup-title', 'Follow-up goal')) +
      '<input type="text" id="hrReviewFollowUpTitle" maxlength="200"></label>' +
    '<label class="hr-review-field">' + esc(t('hr-review-followup-owner', 'Owner')) +
      '<input type="email" id="hrReviewFollowUpOwner"></label>' +
    '<label class="hr-review-field">' + esc(t('hr-review-followup-due', 'Due date')) +
      '<input type="date" id="hrReviewFollowUpDue"></label>' +
    '<button type="button" class="btn-secondary" data-review-action="add-followup">' +
      esc(t('hr-review-followup-add', 'Add follow-up')) + '</button></div>' : '';
  return '<section class="hr-review-block" data-review-block="followups"><h4>' +
    esc(t('hr-review-followups', 'Agreed follow-up goals')) + '</h4>' + list + form + '</section>';
}

function renderActions(detail) {
  const viewer = detail.viewer || {};
  const stage = canonicalStage(detail);
  if (viewer.can_finalize && stage === 'manager_review') {
    return '<div class="hr-review-actions">' +
      '<button type="button" class="btn-secondary" data-review-action="request-revision">' +
      esc(t('hr-review-request-revision', 'Request revision')) + '</button>' +
      '<button type="button" class="btn-primary" data-review-action="finalize">' +
      esc(t('hr-review-finalize', 'Finalize review')) + '</button></div>';
  }
  return '';
}

function renderNotice(detail) {
  const current = notice(itemKey(detail));
  if (!current) return '';
  const text = {
    saved: ['hr-review-saved', 'Review saved.'],
    stale: ['hr-review-stale', 'This review changed elsewhere. Your text is kept.'],
    interrupted: ['hr-review-interrupted', 'Save interrupted — your text is still here.'],
    error: ['hr-review-actions-error', 'The review action could not be saved.'],
  }[current.kind];
  if (!text) return '';
  const resume = current.kind === 'interrupted'
    ? '<button type="button" class="btn-secondary" data-review-action="resume-save">' +
      esc(t('hr-review-resume', 'Resume save')) + '</button>'
    : '';
  return '<div class="hr-review-notice" data-state="' + escAttr(current.kind) + '" role="status" aria-live="polite">' +
    '<span>' + esc(t(text[0], text[1])) + '</span>' + resume + '</div>';
}

function syncDraftFields(root, detail) {
  const role = (detail.viewer || {}).role || 'hr';
  ['self', 'feedback'].forEach((section) => {
    const field = root.querySelector('[data-review-section="' + section + '"]');
    if (!field) return;
    const fieldDraftKey = draftKey(detail, section);
    field.value = Object.prototype.hasOwnProperty.call(state.drafts, fieldDraftKey)
      ? state.drafts[fieldDraftKey] : visibleText(detail, role, section);
  });
}

function renderDetail() {
  const root = document.getElementById('hrReviewDetail');
  if (!root) return;
  if (!state.selectedEmployee) {
    root.hidden = true;
    root.innerHTML = '';
    return;
  }
  root.hidden = false;
  if (state.detailStatus === 'loading') {
    root.innerHTML = '<p class="hr-review-empty hr-review-loading" role="status" aria-live="polite">' +
      esc(t('hr-review-loading', 'Loading reviews…')) + '</p>';
    return;
  }
  const detail = state.detail;
  if (!detail) {
    root.innerHTML = '<div class="hr-review-error" role="alert">' +
      '<p>' + esc(t('hr-review-load-error', 'Reviews could not be loaded.')) + '</p>' +
      '<button type="button" class="btn-secondary" data-review-action="retry-detail">' +
      esc(t('hr-review-retry', 'Try again')) + '</button></div>';
    return;
  }
  root.innerHTML = detailHeader(detail) + renderReviewer(detail) +
    '<p class="hr-review-restricted">' +
      esc(t('hr-review-private-restricted', 'Private notes are visible only to the employee and the assigned reviewer.')) + '</p>' +
    renderEvidence(detail) +
    renderInputBlock(detail, 'self') +
    renderInputBlock(detail, 'feedback') +
    renderAcknowledgment(detail) +
    renderFollowUps(detail) +
    renderActions(detail) +
    renderNotice(detail);
  syncDraftFields(root, detail);
}

function captureDrafts() {
  const detail = state.detail;
  if (!detail) return;
  document.querySelectorAll('[data-review-section]').forEach((field) => {
    const section = field.getAttribute('data-review-section');
    state.drafts[draftKey(detail, section)] = field.value;
  });
}

Object.assign(rp, {
  renderRoster: renderRoster,
  renderDetail: renderDetail,
  captureDrafts: captureDrafts,
});
})(window.__gbHr);
