
(function (app) {
'use strict';
const { fetchApi } = app;
const rp = app.reviewProgress;
const state = rp.state;
const itemKey = rp.itemKey;
const cycleId = rp.cycleId;
const visibleText = rp.visibleText;
const validateFollowUp = rp.validateFollowUp;
const setNotice = rp.setNotice;

function renderRoster() { rp.renderRoster(); }
function renderDetail() { rp.renderDetail(); }

function mergeItemFromResponse(payload) {
  const item = payload && payload.item ? payload.item : payload;
  if (!item || !item.employee_id) return;
  const index = state.items.findIndex((row) => row.employee_id === item.employee_id);
  if (index !== -1) state.items[index] = Object.assign({}, state.items[index], item);
  if (state.detail && state.detail.employee_id === item.employee_id) {
    state.detail = Object.assign({}, state.detail, item);
  }
}

function applyDetailPayload(payload) {
  const detail = payload && payload.item && payload.item.employee_id ? payload.item : payload;
  if (!detail || !detail.employee_id) return;
  state.detail = detail;
  const key = itemKey(detail);
  if (state.selectedEmployee === detail.employee_id) state.selectedKey = key;
  const role = (detail.viewer || {}).role || 'hr';
  if (!Object.prototype.hasOwnProperty.call(state.drafts, key + '/self')) {
    state.drafts[key + '/self'] = visibleText(detail, role, 'self');
  }
  if (!Object.prototype.hasOwnProperty.call(state.drafts, key + '/feedback')) {
    state.drafts[key + '/feedback'] = visibleText(detail, role, 'feedback');
  }
  if (Array.isArray(detail.followups)) {
    detail.open_followups = detail.followups.filter((row) => row.status !== 'done').length;
  }
  mergeItemFromResponse({ item: detail });
}

async function loadReviewRoster(force) {
  if (state.rosterStatus === 'loading' && !force) return;
  state.ticket += 1;
  const ticket = state.ticket;
  state.rosterStatus = 'loading';
  renderRoster();
  try {
    const data = await fetchApi('/reviews');
    if (ticket !== state.ticket) return;
    state.cycle = data.cycle || null;
    state.items = Array.isArray(data.items) ? data.items : [];
    state.viewerEmail = (data.viewer && data.viewer.email) || '';
    state.rosterStatus = 'ready';
    renderRoster();
  } catch (error) {
    if (ticket !== state.ticket) return;
    state.rosterStatus = 'error';
    renderRoster();
  }
}

async function openReview(key) {
  const item = state.items.find((row) => itemKey(row) === key);
  if (!item) return;
  state.selectedKey = key;
  state.selectedEmployee = item.employee_id;
  state.detail = null;
  state.detailStatus = 'loading';
  state.detailTicket += 1;
  const ticket = state.detailTicket;
  renderRoster();
  renderDetail();
  try {
    const data = await fetchApi('/reviews/' + encodeURIComponent(item.employee_id));
    if (ticket !== state.detailTicket || state.selectedEmployee !== item.employee_id) return;
    applyDetailPayload(data);
    state.detailStatus = 'ready';
    renderDetail();
  } catch (error) {
    if (ticket !== state.detailTicket) return;
    state.detailStatus = 'error';
    renderDetail();
  }
}

function detailBody(extra) {
  const detail = state.detail || {};
  return Object.assign({
    cycle_id: cycleId(detail),
    review_id: detail.id || null,
    version: detail.version || 0,
  }, extra || {});
}

function postJson(url, body) {
  return fetchApi(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
}

function handleSaveFailure(key, error, section) {
  // A stale version keeps the local text; the next save re-reads the version.
  const status = error && error.status;
  if (status === 409) setNotice(key, 'stale', section);
  else if (status && status >= 400 && status < 500) setNotice(key, 'error', section);
  else setNotice(key, 'interrupted', section);
}

async function saveSection(section) {
  const detail = state.detail;
  if (!detail) return;
  const key = itemKey(detail);
  const field = document.querySelector('[data-review-section="' + section + '"]');
  const text = field ? field.value : (state.drafts[key + '/' + section] || '');
  state.drafts[key + '/' + section] = text;
  const shareBox = document.querySelector('[data-review-share="' + section + '"]');
  state.lastSave[key] = { section: section, share: !!(shareBox && shareBox.checked) };
  const share = state.lastSave[key].share;
  state.detailStatus = 'saving';
  renderDetail();
  try {
    const data = await postJson('/reviews/' + encodeURIComponent(detail.employee_id),
      detailBody({ section: section, text: text, share: share }));
    applyDetailPayload(data);
    delete state.drafts[key + '/' + section];
    setNotice(key, 'saved', section);
  } catch (error) {
    handleSaveFailure(key, error, section);
  }
  state.detailStatus = 'ready';
  renderDetail();
  renderRoster();
}

function followUpPayload() {
  const titleField = document.getElementById('hrReviewFollowUpTitle');
  const ownerField = document.getElementById('hrReviewFollowUpOwner');
  const dueField = document.getElementById('hrReviewFollowUpDue');
  return {
    title: titleField ? titleField.value : '',
    owner_email: ownerField ? ownerField.value : '',
    due_date: dueField ? dueField.value : '',
  };
}

async function runAction(action, extra) {
  const detail = state.detail;
  if (!detail) return;
  const key = itemKey(detail);
  state.detailStatus = 'saving';
  renderDetail();
  try {
    const data = await postJson('/reviews/' + encodeURIComponent(detail.employee_id) + '/actions',
      detailBody(Object.assign({ action: action }, extra || {})));
    applyDetailPayload(data);
    setNotice(key, 'saved');
  } catch (error) {
    handleSaveFailure(key, error, '');
  }
  state.detailStatus = 'ready';
  renderDetail();
  renderRoster();
}

function addFollowUp() {
  const detail = state.detail;
  if (!detail) return;
  const checked = validateFollowUp(followUpPayload());
  if (!checked.ok) {
    setNotice(itemKey(detail), 'error', 'followup');
    renderDetail();
    return;
  }
  runAction('add_followup', checked.value);
}

function bindEvents() {
  const roster = document.getElementById('hrReviewRoster');
  const inspector = document.getElementById('hrReviewDetail');
  if (roster && !roster.dataset.gbReviewBound) {
    roster.dataset.gbReviewBound = '1';
    roster.addEventListener('click', (event) => {
      const target = event.target && event.target.closest ? event.target : null;
      const card = target && target.closest('[data-review-key]');
      if (card) openReview(card.getAttribute('data-review-key'));
      if (target && target.closest('[data-review-action="retry-roster"]')) loadReviewRoster(true);
    });
  }
  if (inspector && !inspector.dataset.gbReviewBound) {
    inspector.dataset.gbReviewBound = '1';
    inspector.addEventListener('click', (event) => {
      const target = event.target && event.target.closest ? event.target : null;
      if (!target) return;
      const action = target.closest('[data-review-action]');
      if (!action) return;
      const name = action.getAttribute('data-review-action');
      if (name === 'retry-detail') openReview(state.selectedKey);
      else if (name === 'save-self') saveSection('self');
      else if (name === 'save-feedback') saveSection('feedback');
      else if (name === 'acknowledge') runAction('acknowledge');
      else if (name === 'agree') runAction('agree', { agreement: 'agree' });
      else if (name === 'disagree') runAction('disagree', { agreement: 'disagree' });
      else if (name === 'request-revision') runAction('request_revision');
      else if (name === 'finalize') runAction('finalize');
      else if (name === 'add-followup') addFollowUp();
      else if (name === 'resume-save') {
        const last = state.lastSave[itemKey(state.detail || {})];
        if (last) saveSection(last.section);
      } else if (name === 'reopen-followup') {
        runAction('reopen_followup', { followup_id: action.getAttribute('data-followup-id') });
      } else if (name === 'complete-followup') {
        runAction('complete_followup', { followup_id: action.getAttribute('data-followup-id') });
      } else if (name === 'assign-reviewer') {
        const select = document.getElementById('hrReviewReviewer');
        if (select && select.value) runAction('assign_reviewer', { reviewer_id: select.value });
      }
    });
    inspector.addEventListener('input', (event) => {
      const field = event.target;
      if (!field || !field.getAttribute || !field.getAttribute('data-review-section')) return;
      const detail = state.detail;
      if (!detail) return;
      state.drafts[itemKey(detail) + '/' + field.getAttribute('data-review-section')] = field.value;
    });
  }
  if (!document.body || document.body.dataset.hrReviewDelegated !== '1') {
    if (document.body) document.body.dataset.hrReviewDelegated = '1';
    document.addEventListener('click', (event) => {
      const target = event.target && event.target.closest ? event.target : null;
      if (target && target.closest('.tab[data-tab="performance"]')) loadReviewRoster();
    });
    window.addEventListener('i18n:localeChanged', () => {
      rp.captureDrafts();
      renderRoster();
      renderDetail();
    });
  }
}

function init() {
  bindEvents();
  const panel = document.getElementById('panel-performance');
  if (panel && panel.classList && panel.classList.contains('active')) loadReviewRoster();
}

Object.assign(rp, {
  load: loadReviewRoster,
  open: openReview,
  save: saveSection,
  runAction: runAction,
  addFollowUp: addFollowUp,
  init: init,
  bindEvents: bindEvents,
  applyDetailPayload: applyDetailPayload,
});

Object.assign(app, {
  loadReviewRoster: loadReviewRoster,
  openReview: openReview,
  saveReviewSection: saveSection,
});

if (typeof document !== 'undefined') {
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
}
})(window.__gbHr);
