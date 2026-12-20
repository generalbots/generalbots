
(function (app) {
'use strict';

// #4109 — participant review state. Cycles keep their aggregate card; the
// roster behind it holds one record per employee and cycle with the employee's
// private draft, the reviewer's feedback and the follow-ups both agreed on.
// Acknowledging receipt is recorded apart from agreeing with it.
const STAGES = ['self_assessment', 'manager_review', 'revision_requested', 'completed'];
const STAGE_KEYS = {
  self_assessment: 'hr-review-stage-self',
  manager_review: 'hr-review-stage-manager',
  revision_requested: 'hr-review-stage-revision',
  completed: 'hr-review-stage-completed',
};
const STAGE_FALLBACKS = {
  self_assessment: 'Self-assessment',
  manager_review: 'Manager review',
  revision_requested: 'Revision requested',
  completed: 'Completed',
};
const STAGE_BADGES = {
  self_assessment: 'badge-neutral',
  manager_review: 'badge-info',
  revision_requested: 'badge-warning',
  completed: 'badge-success',
};

const state = {
  cycle: null,
  items: [],
  viewerEmail: '',
  selectedKey: null,
  selectedEmployee: null,
  detail: null,
  detailStatus: 'idle',
  rosterStatus: 'idle',
  drafts: {},
  notices: {},
  lastSave: {},
  ticket: 0,
  detailTicket: 0,
};

const review = app.reviewProgress = app.reviewProgress || {};

function t(key, fallback, params) {
  const text = typeof gbT === 'function' ? gbT(key, fallback, params) : fallback;
  if (!params) return text;
  // Direct navigation can render the roster before the locale helper loads.
  return text.replace(/\{(\w+)\}/g, (token, name) =>
    Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token
  );
}

function cycleId(item) {
  return (item && item.cycle_id) || (state.cycle && state.cycle.id) || '';
}

function reviewKey(cycle, employee, record) {
  return [cycle || '', employee || '', record || 'pending'].join('/');
}

function itemKey(item) {
  return reviewKey(cycleId(item), item && item.employee_id, (item && item.id) || 'pending');
}

function draftPrefix(detail) {
  const role = ((detail && detail.viewer) || {}).role || 'hr';
  return itemKey(detail) + '/' + role + '/';
}

function draftKey(detail, section) {
  return draftPrefix(detail) + section;
}

function canonicalStage(item) {
  const raw = String((item && item.stage) || '').trim().toLowerCase().replace(/-/g, '_');
  return STAGES.indexOf(raw) === -1 ? 'self_assessment' : raw;
}

function nextActor(item) {
  const stage = canonicalStage(item);
  if (stage === 'completed') return '';
  return stage === 'manager_review' ? 'reviewer' : 'employee';
}

function stageLabel(stage) {
  const id = STAGE_KEYS[stage] || STAGE_KEYS.self_assessment;
  return t(id, STAGE_FALLBACKS[stage] || STAGE_FALLBACKS.self_assessment);
}

// Counters are derived from the current roster and its canonical stage, never
// from a stored aggregate: finalizing one review moves `completed` exactly once.
function deriveCounters(items) {
  const list = Array.isArray(items) ? items : [];
  const counts = { total: list.length, completed: 0, acknowledged: 0, followUpsOpen: 0 };
  STAGES.forEach((stage) => { counts[stage] = 0; });
  list.forEach((item) => {
    counts[canonicalStage(item)] += 1;
    if (item.acknowledged_at) counts.acknowledged += 1;
    counts.followUpsOpen += Number(item.open_followups) || 0;
  });
  counts.open = counts.total - counts.completed;
  return counts;
}

function groupRoster(items) {
  const list = Array.isArray(items) ? items : [];
  return STAGES.map((stage) => ({
    stage: stage,
    items: list.filter((item) => canonicalStage(item) === stage),
  })).filter((group) => group.items.length > 0);
}

// Two employees may share a display name; the roster disambiguates by id
// instead of assuming names are unique.
function rosterLabel(item, items) {
  const list = Array.isArray(items) ? items : [];
  const name = (item && (item.employee_name || item.employee_email)) || '';
  const id = String((item && item.employee_id) || '');
  const duplicate = list.filter((row) => (row.employee_name || row.employee_email || '') === name).length > 1;
  return duplicate && id ? name + ' · ' + id.slice(0, 8) : name;
}

// Private drafts are role-scoped. The employee never reads the reviewer's
// draft, the reviewer never reads the employee's draft, and everyone else
// sees only the shared version.
function visibleText(detail, role, section) {
  if (!detail) return '';
  const priv = detail.private || {};
  const shared = detail.shared || {};
  if (section === 'self') {
    if (role === 'employee') {
      return priv.self_draft !== undefined && priv.self_draft !== null ? priv.self_draft : (shared.self || '');
    }
    return shared.self || '';
  }
  if (role === 'reviewer') {
    return priv.feedback_draft !== undefined && priv.feedback_draft !== null ? priv.feedback_draft : (shared.feedback || '');
  }
  return shared.feedback || '';
}

function sectionVisibility(role, section) {
  if (section === 'self') return role === 'employee' ? 'private' : 'shared';
  return role === 'reviewer' ? 'private' : 'shared';
}

function isStale(localVersion, serverVersion) {
  return Number(localVersion) !== Number(serverVersion);
}

// A follow-up needs a goal, an owner and a date; it carries no private text.
function validateFollowUp(followUp) {
  const value = followUp || {};
  const title = String(value.title || '').trim();
  const owner = String(value.owner_email || '').trim();
  const due = String(value.due_date || '').trim();
  if (!title || !owner) return { ok: false, key: 'hr-review-followup-required' };
  if (!/^\d{4}-\d{2}-\d{2}$/.test(due) || Number.isNaN(Date.parse(due))) {
    return { ok: false, key: 'hr-review-followup-required' };
  }
  return { ok: true, value: { title: title, owner_email: owner, due_date: due } };
}

function formatDate(value) {
  if (!value) return '';
  const raw = String(value);
  if (typeof gbFormatDateTime === 'function' && raw.indexOf('T') !== -1) {
    const date = new Date(raw);
    if (Number.isFinite(date.getTime())) return gbFormatDateTime(date);
  }
  return raw.slice(0, 10);
}

function setNotice(key, kind, section) {
  state.notices[key] = kind ? { kind: kind, section: section || '' } : null;
}

function notice(key) {
  return state.notices[key] || null;
}

function badge(text, cls) {
  const { esc } = app;
  return '<span class="badge ' + cls + '">' + esc(text) + '</span>';
}

function emptyBlock(messageKey, fallback) {
  const { esc } = app;
  return '<p class="hr-review-empty">' + esc(t(messageKey, fallback)) + '</p>';
}

Object.assign(review, {
  STAGES: STAGES,
  STAGE_KEYS: STAGE_KEYS,
  STAGE_BADGES: STAGE_BADGES,
  state: state,
  t: t,
  cycleId: cycleId,
  reviewKey: reviewKey,
  itemKey: itemKey,
  draftPrefix: draftPrefix,
  draftKey: draftKey,
  canonicalStage: canonicalStage,
  nextActor: nextActor,
  stageLabel: stageLabel,
  deriveCounters: deriveCounters,
  groupRoster: groupRoster,
  rosterLabel: rosterLabel,
  visibleText: visibleText,
  sectionVisibility: sectionVisibility,
  isStale: isStale,
  validateFollowUp: validateFollowUp,
  formatDate: formatDate,
  setNotice: setNotice,
  notice: notice,
  badge: badge,
  emptyBlock: emptyBlock,
});
})(window.__gbHr);
