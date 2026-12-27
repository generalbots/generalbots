(function (app) {
'use strict';

// #4108 — timeline model. All dates are resolved in local time from the start
// date; completed evidence and the owner who closed it are history. A new start
// date or a manager handover only proposes changes to future, open milestones.

const DAY_MS = 86400000;
const DUE_SOON_DAYS = 7;
const DATE_PREFIX = /^(\d{4})-(\d{2})-(\d{2})/;
const MAX_SHIFT_DAYS = 14;

const state = {
  view: 'employee',
  status: 'idle',
  today: null,
  holidays: [],
  employees: [],
  milestones: [],
  entries: [],
  derived: false,
  focusId: null,
  filters: { employeeId: '', department: '', owner: '' },
};

function t(key, fallback, params) {
  return typeof gbT === 'function' ? gbT(key, fallback, params) : fallback;
}

function pad(value) {
  return String(value).padStart(2, '0');
}

function parseDate(value) {
  if (!value) return null;
  const match = DATE_PREFIX.exec(String(value));
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]) - 1;
  const day = Number(match[3]);
  const date = new Date(year, month, day, 12);
  if (!Number.isFinite(date.getTime()) || date.getFullYear() !== year ||
      date.getMonth() !== month || date.getDate() !== day) return null;
  return date;
}

function isoDate(date) {
  return date.getFullYear() + '-' + pad(date.getMonth() + 1) + '-' + pad(date.getDate());
}

function addDays(date, days) {
  const next = new Date(date.getTime());
  next.setDate(next.getDate() + Number(days));
  return next;
}

function isWorkingDay(date, holidays) {
  const weekday = date.getDay();
  if (weekday === 0 || weekday === 6) return false;
  return holidays.indexOf(isoDate(date)) === -1;
}

function nextWorkingDay(date, holidays) {
  let next = new Date(date.getTime());
  let guard = 0;
  while (!isWorkingDay(next, holidays) && guard < MAX_SHIFT_DAYS) {
    next = addDays(next, 1);
    guard += 1;
  }
  return next;
}

function daysBetween(from, to) {
  const start = Date.UTC(from.getFullYear(), from.getMonth(), from.getDate());
  const end = Date.UTC(to.getFullYear(), to.getMonth(), to.getDate());
  return Math.round((end - start) / DAY_MS);
}

function normalizeToday(value) {
  if (value instanceof Date && Number.isFinite(value.getTime())) return new Date(value.getTime());
  const parsed = parseDate(value);
  if (parsed) return parsed;
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate(), 12);
}

function entryLabel(entry) {
  if (entry.label) return entry.label;
  if (entry.labelKey) return t(entry.labelKey, entry.labelFallback || entry.labelKey);
  return t('hr-timeline-milestone-review', 'First review');
}

function normalizeEmployee(row) {
  return {
    id: String(row.id || row.employee_id || ''),
    name: row.name || row.employee || '',
    department: row.department || '',
    managerId: row.managerId || row.manager_id || '',
    managerName: row.managerName || row.manager_name || '',
    startDate: row.startDate || row.start_date || row.hired_at || row.hiredAt || '',
  };
}

function normalizeMilestone(row, index) {
  const visibility = row.visibility || 'shared';
  return {
    id: String(row.id || 'milestone-' + index),
    employeeId: String(row.employeeId || row.employee_id || ''),
    kind: row.kind || row.type || 'checkin',
    label: row.label || '',
    labelKey: row.labelKey || row.label_key || '',
    labelFallback: row.labelFallback || row.label_fallback || '',
    offsetDays: row.offsetDays !== undefined ? row.offsetDays : row.offset_days,
    fixedDate: row.fixedDate || row.fixed_date || '',
    dueDate: row.dueDate || row.due_date || '',
    fixed: row.fixed === true || row.kind === 'appointment',
    ownerId: row.ownerId || row.owner_id || '',
    ownerName: row.ownerName || row.owner_name || '',
    previousOwnerName: row.previousOwnerName || row.previous_owner_name || '',
    dependencyId: String(row.dependencyId || row.dependency_id || ''),
    completed: row.completed === true || row.status === 'done' ||
      Boolean(row.completedAt || row.completed_at),
    completedAt: row.completedAt || row.completed_at || '',
    completedOwnerName: row.completedOwnerName || row.completed_owner_name || '',
    evidenceId: row.evidenceId || row.evidence_id || '',
    evidenceLabel: row.evidenceLabel || row.evidence_label || '',
    evidenceTab: row.evidenceTab || row.evidence_tab || '',
    sourceUnavailable: row.sourceUnavailable === true || row.source_unavailable === true,
    shared: visibility !== 'private' && row.kind !== 'recruiting',
  };
}

function deriveMilestones(employee) {
  const prefix = employee.id;
  return [
    {
      id: prefix + '-week-1',
      employeeId: employee.id,
      kind: 'checkin',
      offsetDays: 7,
      labelKey: 'hr-timeline-milestone-first-week',
      labelFallback: 'First week check-in',
      provisional: true,
    },
    {
      id: prefix + '-day-30',
      employeeId: employee.id,
      kind: 'checkin',
      offsetDays: 30,
      dependencyId: prefix + '-week-1',
      labelKey: 'hr-timeline-milestone-thirty-day',
      labelFallback: '30-day check-in',
      provisional: true,
    },
    {
      id: prefix + '-day-90',
      employeeId: employee.id,
      kind: 'review',
      offsetDays: 90,
      dependencyId: prefix + '-day-30',
      labelKey: 'hr-timeline-milestone-ninety-day',
      labelFallback: '90-day review',
      provisional: true,
    },
  ];
}

function resolveDue(milestone, startDate, holidays) {
  if (milestone.fixedDate) {
    const fixed = parseDate(milestone.fixedDate);
    if (fixed) return { date: fixed, fixed: true };
  }
  const stated = parseDate(milestone.dueDate);
  if (stated) return { date: stated, fixed: milestone.fixed };
  if (!startDate) return null;
  const offset = Number(milestone.offsetDays);
  if (milestone.offsetDays === null || milestone.offsetDays === undefined || !Number.isFinite(offset)) {
    return null;
  }
  return { date: nextWorkingDay(addDays(startDate, offset), holidays), fixed: false };
}

function statusOf(entry, today, dependency) {
  if (entry.completed) return 'completed';
  if (entry.sourceUnavailable) return 'source_unavailable';
  if (entry.dependencyId && dependency && !dependency.completed) return 'waiting';
  if (!entry.due) return 'waiting';
  const diff = daysBetween(today, entry.due);
  if (diff < 0) return 'overdue';
  if (diff <= DUE_SOON_DAYS) return 'due_soon';
  if (!entry.ownerName) return 'unassigned';
  return 'upcoming';
}

function makeEntry(milestone, employee, today, holidays) {
  const startDate = parseDate(employee.startDate);
  const resolved = resolveDue(milestone, startDate, holidays);
  const due = resolved ? resolved.date : null;
  const completed = Boolean(milestone.completed && !milestone.sourceUnavailable);
  const entry = {
    id: milestone.id,
    employeeId: employee.id,
    employeeName: employee.name,
    department: employee.department,
    kind: milestone.kind,
    label: milestone.label,
    labelKey: milestone.labelKey,
    labelFallback: milestone.labelFallback,
    due: due,
    dueIso: due ? isoDate(due) : '',
    fixed: Boolean(resolved && resolved.fixed),
    offsetDays: milestone.offsetDays,
    ownerId: milestone.ownerId,
    ownerName: completed ? (milestone.completedOwnerName || milestone.ownerName) : milestone.ownerName,
    previousOwnerName: milestone.previousOwnerName,
    dependencyId: milestone.dependencyId,
    dependencyLabel: '',
    completed: completed,
    completedAt: milestone.completedAt,
    completedOwnerName: milestone.completedOwnerName,
    evidenceId: milestone.evidenceId,
    evidenceLabel: milestone.evidenceLabel,
    evidenceTab: milestone.evidenceTab,
    sourceUnavailable: milestone.sourceUnavailable,
    provisional: Boolean(milestone.provisional),
  };
  entry.status = statusOf(entry, today, null);
  return entry;
}

function byDue(left, right) {
  if (left.dueIso === right.dueIso) return entryLabel(left).localeCompare(entryLabel(right));
  return left.dueIso < right.dueIso ? -1 : 1;
}

function buildTimeline(options) {
  const opts = options || {};
  const today = normalizeToday(opts.today);
  const holidays = opts.holidays || [];
  const employees = (opts.employees || []).map(normalizeEmployee).filter((employee) => employee.id);
  const byEmployee = new Map();
  (opts.milestones || []).forEach((row, index) => {
    const milestone = normalizeMilestone(row, index);
    if (!milestone.shared) return;
    if (!byEmployee.has(milestone.employeeId)) byEmployee.set(milestone.employeeId, []);
    byEmployee.get(milestone.employeeId).push(milestone);
  });

  const entries = [];
  employees.forEach((employee) => {
    const own = (byEmployee.get(employee.id) || []).slice();
    if (!own.length && opts.derive !== false) own.push(...deriveMilestones(employee));
    own.forEach((milestone) => entries.push(makeEntry(milestone, employee, today, holidays)));
  });

  const byId = new Map(entries.map((entry) => [entry.id, entry]));
  entries.forEach((entry) => {
    if (!entry.dependencyId) return;
    const dependency = byId.get(entry.dependencyId);
    entry.dependencyLabel = dependency ? entryLabel(dependency) : '';
    entry.status = statusOf(entry, today, dependency);
  });
  return entries.sort(byDue);
}

function proposeReschedule(entries, options) {
  const opts = options || {};
  const startDate = parseDate(opts.startDate);
  const today = normalizeToday(opts.today);
  const holidays = opts.holidays || [];
  return entries.map((entry) => {
    if (entry.completed || entry.fixed || !startDate) return entry;
    const offset = Number(entry.offsetDays);
    if (!Number.isFinite(offset)) return entry;
    if (entry.due && daysBetween(today, entry.due) <= 0) return entry;
    const proposed = nextWorkingDay(addDays(startDate, offset), holidays);
    if (daysBetween(today, proposed) < 0) return entry;
    if (entry.due && isoDate(proposed) === entry.dueIso) return entry;
    const proposedIsodate = isoDate(proposed);
    const moved = Object.assign({}, entry, {
      proposedDue: proposed,
      proposedDueIso: proposedIsodate,
    });
    moved.status = statusOf(
      Object.assign({}, entry, { due: proposed, dueIso: proposedIsodate }),
      today,
      null,
    );
    return moved;
  });
}

function applyHandover(entries, nextOwnerName) {
  const owner = String(nextOwnerName || '').trim();
  if (!owner) return entries.slice();
  return entries.map((entry) => {
    if (entry.completed) return entry;
    return Object.assign({}, entry, {
      previousOwnerName: entry.ownerName || entry.previousOwnerName,
      ownerName: owner,
    });
  });
}

function nextCheckin(entries, todayValue) {
  const today = normalizeToday(todayValue);
  const candidates = entries.filter((entry) => {
    if (entry.completed || !entry.due || !entry.ownerName) return false;
    if (entry.kind !== 'checkin' && entry.kind !== 'review' && entry.kind !== 'appointment') return false;
    return daysBetween(today, entry.due) >= 0;
  });
  return candidates.sort(byDue)[0] || null;
}

function filterEntries(entries, filters) {
  const active = filters || {};
  return entries.filter((entry) => {
    if (active.employeeId && entry.employeeId !== active.employeeId) return false;
    if (active.department && entry.department !== active.department) return false;
    if (active.owner && entry.ownerName !== active.owner) return false;
    return true;
  });
}

function configureTimeline(options) {
  const opts = options || {};
  if (opts.today) state.today = normalizeToday(opts.today);
  if (Array.isArray(opts.holidays)) state.holidays = opts.holidays.slice();
}

Object.assign(app, {
  buildTimeline,
  proposeReschedule,
  applyHandover,
  nextCheckin,
  filterEntries,
  deriveMilestones,
  entryLabel,
  configureTimeline,
  timelineState: () => state,
  timelineNormalizeToday: normalizeToday,
});
})(window.__gbHr);
