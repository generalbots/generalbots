(function (app) {
'use strict';
const { fetchApi, esc, escAttr, buildTimeline, filterEntries, entryLabel, nextCheckin } = app;

// #4108 — timeline view. The employee sees one chronological list of shared
// commitments; the manager view groups the same rows by overdue, due soon and
// unassigned. Private reviewer remarks never reach the renderer.

const timeline = app.timelineState();

const STATUS_META = {
  completed: { key: 'hr-timeline-completed', fallback: 'Completed', badge: 'badge-success' },
  overdue: { key: 'hr-timeline-overdue', fallback: 'Overdue', badge: 'badge-danger' },
  due_soon: { key: 'hr-timeline-due-soon', fallback: 'Due soon', badge: 'badge-warning' },
  unassigned: { key: 'hr-timeline-unassigned', fallback: 'Unassigned', badge: 'badge-neutral' },
  waiting: { key: 'hr-timeline-waiting', fallback: 'Waiting on a dependency', badge: 'badge-info' },
  source_unavailable: {
    key: 'hr-timeline-source-unavailable',
    fallback: 'Linked source unavailable — completion not confirmed',
    badge: 'badge-warning',
  },
  upcoming: { key: 'hr-timeline-upcoming', fallback: 'Upcoming', badge: 'badge-info' },
};

const MANAGER_GROUPS = [
  { id: 'overdue', key: 'hr-timeline-overdue', fallback: 'Overdue', match: (e) => e.status === 'overdue' },
  { id: 'due-soon', key: 'hr-timeline-due-soon', fallback: 'Due soon', match: (e) => e.status === 'due_soon' },
  { id: 'unassigned', key: 'hr-timeline-unassigned', fallback: 'Unassigned', match: (e) => e.status === 'unassigned' },
  {
    id: 'upcoming',
    key: 'hr-timeline-upcoming',
    fallback: 'Upcoming',
    match: (e) => e.status === 'upcoming' || e.status === 'waiting' || e.status === 'source_unavailable',
  },
];

let loadTicket = 0;

function t(key, fallback, params) {
  return typeof gbT === 'function' ? gbT(key, fallback, params) : fallback;
}

function formatDue(iso) {
  if (!iso) return '—';
  const match = /^(\d{4})-(\d{2})-(\d{2})/.exec(iso);
  if (!match) return '—';
  const date = new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]), 12);
  if (typeof gbFormatDate === 'function') {
    try {
      return gbFormatDate(date);
    } catch (error) {
      console.error('hr timeline date format failed', error);
    }
  }
  return iso;
}

function evidenceMarkup(entry) {
  if (entry.sourceUnavailable) {
    return '<span class="hr-timeline-blocked">' + esc(
      t('hr-timeline-source-unavailable', 'Linked source unavailable — completion not confirmed'),
    ) + '</span>';
  }
  if (!entry.completed) return '';
  if (!entry.evidenceLabel) {
    return '<span class="hr-timeline-muted">' + esc(
      t('hr-timeline-evidence-missing', 'No evidence attached'),
    ) + '</span>';
  }
  const label = t('hr-timeline-evidence', 'Evidence: {label}', { label: entry.evidenceLabel });
  if (!entry.evidenceTab) return '<span class="hr-timeline-evidence-static">' + esc(label) + '</span>';
  return '<button type="button" class="hr-timeline-evidence" data-evidence-tab="' +
    escAttr(entry.evidenceTab) + '" data-milestone="' + escAttr(entry.id) + '">' + esc(label) + '</button>';
}

function renderItem(entry) {
  const status = STATUS_META[entry.status] || STATUS_META.upcoming;
  const statusText = t(status.key, status.fallback);
  const dueIso = entry.proposedDueIso || entry.dueIso;
  const meta = [];
  meta.push('<span class="hr-timeline-due">' + esc(t('hr-timeline-due', 'Due')) +
    ' <time datetime="' + escAttr(dueIso) + '">' + esc(formatDue(dueIso)) + '</time></span>');
  if (entry.proposedDueIso) {
    meta.push('<span class="hr-timeline-proposed">' + esc(
      t('hr-timeline-proposed', 'Proposed: {date}', { date: formatDue(entry.proposedDueIso) }),
    ) + '</span>');
  }
  if (entry.ownerName) {
    meta.push('<span class="hr-timeline-owner">' + esc(t('hr-timeline-owner-filter', 'Owner')) +
      ': ' + esc(entry.ownerName) + '</span>');
  } else {
    meta.push('<span class="hr-timeline-owner is-empty">' + esc(
      t('hr-timeline-unassigned', 'Unassigned'),
    ) + '</span>');
  }
  if (entry.previousOwnerName && entry.previousOwnerName !== entry.ownerName) {
    meta.push('<span class="hr-timeline-muted">' + esc(
      t('hr-timeline-previous-owner', 'Previously {name}', { name: entry.previousOwnerName }),
    ) + '</span>');
  }
  if (entry.completed && entry.completedOwnerName) {
    meta.push('<span class="hr-timeline-muted">' + esc(
      t('hr-timeline-completed-by', 'Completed by {name}', { name: entry.completedOwnerName }),
    ) + '</span>');
  }
  if (entry.dependencyLabel) {
    meta.push('<span class="hr-timeline-dependency">' + esc(
      t('hr-timeline-dependency', 'Depends on {label}', { label: entry.dependencyLabel }),
    ) + '</span>');
  }
  meta.push(evidenceMarkup(entry));
  const aria = [entryLabel(entry), statusText, entry.ownerName].filter(Boolean).join(', ');
  return '<li class="hr-timeline-item" data-status="' + escAttr(entry.status) +
    '" data-milestone="' + escAttr(entry.id) + '" tabindex="-1" aria-label="' + escAttr(aria) + '">' +
    '<div class="hr-timeline-main"><span class="hr-timeline-label">' + esc(entryLabel(entry)) + '</span>' +
    (entry.employeeName ? '<span class="hr-timeline-employee">' + esc(entry.employeeName) + '</span>' : '') +
    '<span class="badge ' + status.badge + '">' + esc(statusText) + '</span></div>' +
    '<div class="hr-timeline-meta">' + meta.join('') + '</div></li>';
}

function renderList(entries) {
  if (!entries.length) {
    return '<p class="hr-timeline-empty">' + esc(
      t('hr-timeline-empty', 'No commitments match these filters.'),
    ) + '</p>';
  }
  return '<ol class="hr-timeline-list">' + entries.map(renderItem).join('') + '</ol>';
}

function renderGroups(entries) {
  return MANAGER_GROUPS.map((group) => {
    const rows = entries.filter(group.match);
    return '<section class="hr-timeline-group" aria-labelledby="hr-timeline-group-' + group.id + '">' +
      '<h3 id="hr-timeline-group-' + group.id + '">' + esc(t(group.key, group.fallback)) +
      ' <span class="hr-timeline-count">' + rows.length + '</span></h3>' + renderList(rows) + '</section>';
  }).join('');
}

function option(value, label) {
  return '<option value="' + escAttr(value) + '">' + esc(label) + '</option>';
}

function fillSelect(id, selected, items) {
  const select = document.getElementById(id);
  if (!select) return;
  select.innerHTML = items.map((item) => option(item.value, item.label)).join('');
  select.value = selected;
}

function uniqueValues(entries, key) {
  const seen = [];
  entries.forEach((entry) => {
    const value = entry[key];
    if (value && seen.indexOf(value) === -1) seen.push(value);
  });
  return seen.sort();
}

function fillFilters() {
  const all = [{ value: '', label: t('hr-timeline-all', 'All') }];
  fillSelect('timelineEmployee', timeline.filters.employeeId, all.concat(
    timeline.employees.map((employee) => ({ value: employee.id, label: employee.name })),
  ));
  fillSelect('timelineDept', timeline.filters.department, all.concat(
    uniqueValues(timeline.entries, 'department').map((value) => ({ value: value, label: value })),
  ));
  fillSelect('timelineOwner', timeline.filters.owner, all.concat(
    uniqueValues(timeline.entries, 'ownerName').map((value) => ({ value: value, label: value })),
  ));
}

function announce(entries) {
  const status = document.getElementById('timelineStatus');
  if (!status) return;
  let message;
  if (timeline.status === 'error' || timeline.status === 'denied') {
    message = t('hr-timeline-unavailable', 'The timeline source is unavailable; nothing is shown as completed.');
  } else if (!timeline.employees.length || !entries.length) {
    message = t('hr-timeline-empty', 'No commitments match these filters.');
  } else {
    message = t('hr-timeline-announce', '{count} commitments shown.', { count: entries.length });
  }
  if (timeline.derived && timeline.status === 'fresh') {
    message += ' ' + t('hr-timeline-derived', 'Milestones are proposed from each start date; linked records are not available.');
  }
  status.textContent = message;
}

function renderNext(entries) {
  const target = document.getElementById('timelineNext');
  if (!target) return;
  const next = nextCheckin(entries, timeline.today);
  if (!next) {
    target.textContent = t('hr-timeline-next-none', 'No check-in agreed.');
    return;
  }
  target.textContent = t('hr-timeline-next-checkin', 'Next check-in: {label} — {date} ({owner})', {
    label: entryLabel(next),
    date: formatDue(next.proposedDueIso || next.dueIso),
    owner: next.ownerName,
  });
}

function restoreFocus() {
  if (!timeline.focusId) return;
  const wanted = timeline.focusId;
  timeline.focusId = null;
  const items = document.querySelectorAll('[data-milestone]');
  for (const item of items) {
    if (item.getAttribute('data-milestone') === wanted && typeof item.focus === 'function') {
      item.focus();
      return;
    }
  }
}

function renderTimeline() {
  const host = document.getElementById('timelineList');
  if (!host) return;
  fillFilters();
  const filtered = filterEntries(timeline.entries, timeline.filters);
  host.innerHTML = timeline.view === 'manager' ? renderGroups(filtered) : renderList(filtered);
  renderNext(filtered);
  announce(filtered);
  restoreFocus();
}

function setTimelineView(view) {
  timeline.view = view === 'manager' ? 'manager' : 'employee';
  document.querySelectorAll('[data-timeline-view]').forEach((button) => {
    const active = button.getAttribute('data-timeline-view') === timeline.view;
    button.setAttribute('aria-pressed', active ? 'true' : 'false');
    button.classList.toggle('is-active', active);
  });
  renderTimeline();
}

function openEvidence(tab, milestoneId) {
  if (!tab || !/^[a-z0-9-]+$/.test(tab)) return;
  timeline.focusId = milestoneId || null;
  const target = document.querySelector('.tab[data-tab="' + tab + '"]');
  if (target && typeof target.click === 'function') target.click();
}

function onListClick(event) {
  const trigger = event.target && event.target.closest
    ? event.target.closest('[data-evidence-tab]')
    : null;
  if (!trigger) return;
  openEvidence(trigger.getAttribute('data-evidence-tab'), trigger.getAttribute('data-milestone'));
}

function onFilterChange() {
  const employee = document.getElementById('timelineEmployee');
  const department = document.getElementById('timelineDept');
  const owner = document.getElementById('timelineOwner');
  timeline.filters = {
    employeeId: employee ? employee.value : '',
    department: department ? department.value : '',
    owner: owner ? owner.value : '',
  };
  renderTimeline();
}

function initTimeline() {
  const root = document.querySelector('[data-gb-app="hr"]');
  if (!root || root.dataset.hrTimelineBound === '1') return;
  root.dataset.hrTimelineBound = '1';
  document.querySelectorAll('[data-timeline-view]').forEach((button) => {
    button.addEventListener('click', () => setTimelineView(button.getAttribute('data-timeline-view')));
  });
  ['timelineEmployee', 'timelineDept', 'timelineOwner'].forEach((id) => {
    const select = document.getElementById(id);
    if (select) select.addEventListener('change', onFilterChange);
  });
  const host = document.getElementById('timelineList');
  if (host) host.addEventListener('click', onListClick);
}

async function loadTimeline() {
  initTimeline();
  const ticket = ++loadTicket;
  timeline.status = 'loading';
  timeline.today = timeline.today || app.timelineNormalizeToday();
  try {
    const timelineRequest = fetchApi('/timeline').catch((error) => {
      if (error && error.status === 404) return null;
      throw error;
    });
    const results = await Promise.all([fetchApi('/employees'), timelineRequest]);
    if (ticket !== loadTicket) return;
    const employees = results[0];
    const timelineData = results[1];
    timeline.employees = ((employees && employees.items) || []).map((row) => ({
      id: String(row.id || ''),
      name: row.name || row.employee || '',
      department: row.department || '',
      startDate: row.startDate || row.start_date || row.hired_at || row.hiredAt || '',
    }));
    timeline.milestones = timelineData && Array.isArray(timelineData.items) ? timelineData.items : [];
    const covered = new Set(timeline.milestones.map((row) => String(row.employee_id || row.employeeId || '')));
    timeline.derived = !timelineData || timeline.employees.some((employee) => !covered.has(employee.id));
    timeline.status = 'fresh';
  } catch (error) {
    if (ticket !== loadTicket) return;
    const status = error && error.status;
    timeline.status = status === 401 || status === 403 ? 'denied' : 'error';
  }
  timeline.entries = buildTimeline({
    employees: timeline.employees,
    milestones: timeline.milestones,
    today: timeline.today,
    holidays: timeline.holidays,
  });
  renderTimeline();
}

Object.assign(app, {
  loadTimeline,
  renderTimeline,
  initTimeline,
  setTimelineView,
  openEvidence,
});
})(window.__gbHr);
