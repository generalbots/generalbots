
(function (app) {
'use strict';
const { fetchApi, nameParts, esc, openModal, closeModal, showFeedback,
  hrTr: tr, normalizeCycle, configuredCycle, cycleFromPerformance, cycleLabel,
  sourceTimeFromResults, formatSourceTime } = app;

// #3673 — several app windows share one document. Resolve the window that
// owns this module so tab work never reaches into a sibling window.
function appScope(el) {
return (el && el.closest &&
(el.closest('[data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app'))) || document;
}

const moduleRoot = appScope(document.currentScript);

let currentTab = 'employees';
let employeesData = [];

// #3676 — the header used to declare a fixed cycle and stamp `new Date()` as
// the data time on every load. Keep the last authorized snapshot here so a
// failed/partial refresh can keep showing its real source time instead of the
// local clock or an empty dashboard.
const statsState = {
  hasData: false,
  cycle: null,
  sourceUpdatedAt: null,
  lastRefreshAt: null,
  values: null,
  status: 'idle'
};
let statsLoadTicket = 0;

const loadPayroll = (...args) => app.loadPayroll(...args);
const loadBenefits = (...args) => app.loadBenefits(...args);
const loadTraining = (...args) => app.loadTraining(...args);
const loadReports = (...args) => app.loadReports(...args);
const loadRecruitment = (...args) => app.loadRecruitment(...args);
const postJob = (...args) => app.postJob(...args);
const exportEmployees = (...args) => app.exportEmployees(...args);
const runPayroll = (...args) => app.runPayroll(...args);
const startReview = (...args) => app.startReview(...args);
const addCourse = (...args) => app.addCourse(...args);
const viewJob = (...args) => app.viewJob(...args);
const loadAttendance = (...args) => app.loadAttendance(...args);
const loadPerformance = (...args) => app.loadPerformance(...args);

function bootHr() {
initTabs();
initEvents();
setupDelegation();
loadStats();
loadTab(currentTab);
}

function setupDelegation() {
if (document.body.dataset.hrDelegated === '1') return;
document.body.dataset.hrDelegated = '1';
document.addEventListener('click', (ev) => {
const el = ev.target && ev.target.closest ? ev.target : null;
if (!el) return;
const edit = el.closest('.btn-edit');
if (edit && edit.dataset.id) { editEmployee(edit.dataset.id); return; }
const term = el.closest('.btn-terminate');
if (term && term.dataset.id) { terminateEmployee(term.dataset.id); return; }
const view = el.closest('.btn-view');
if (view && view.dataset.id) { viewJob(view.dataset.id); return; }
const exp = el.closest('.btn-export');
if (exp) { showFeedback('Payslip export not available', 'error'); return; }
});
}

function initTabs() {
moduleRoot.querySelectorAll('.tab').forEach(tab => {
tab.addEventListener('click', () => {
moduleRoot.querySelectorAll('.tab').forEach(t => t.classList.remove('active'));
moduleRoot.querySelectorAll('.tab-panel').forEach(p => p.classList.remove('active'));
tab.classList.add('active');
const tabName = tab.dataset.tab;
const panel = moduleRoot.querySelector('#panel-' + tabName);
if (panel) panel.classList.add('active');
currentTab = tabName;
loadTab(tabName);
});
});
}

function initEvents() {
document.getElementById('refreshBtn').addEventListener('click', () => loadTab(currentTab));
document.getElementById('addEmployeeBtn').addEventListener('click', () => {
document.getElementById('empModalTitle').textContent = 'Add Employee';
document.getElementById('empForm').reset();
openModal('empModal');
});
document.getElementById('closeEmpModal').addEventListener('click', () => closeModal('empModal'));
document.getElementById('cancelEmpBtn').addEventListener('click', () => closeModal('empModal'));
document.getElementById('empForm').addEventListener('submit', handleEmpSubmit);
document.getElementById('empSearch').addEventListener('input', filterEmployees);
document.getElementById('empDeptFilter').addEventListener('change', filterEmployees);
document.getElementById('empStatusFilter').addEventListener('change', filterEmployees);
document.getElementById('postJobBtn').addEventListener('click', postJob);
document.getElementById('exportEmployeesBtn').addEventListener('click', exportEmployees);
document.getElementById('runPayrollBtn').addEventListener('click', runPayroll);
document.getElementById('startReviewBtn').addEventListener('click', startReview);
document.getElementById('addCourseBtn').addEventListener('click', addCourse);
}

function setSyncStatus(state, message) {
  const root = document.querySelector('[data-gb-app="hr"]');
  const marker = state === 'fresh' ? '' : state === 'partial' ? 'partial-error' :
    state === 'denied' ? 'permission' : state;
  if (root) {
    if (marker) root.setAttribute('data-gb-state', marker);
    else root.removeAttribute('data-gb-state');
  }
  const status = document.getElementById('hrSyncStatus');
  if (status) {
    status.textContent = message || '';
    status.hidden = !message;
    if (state) status.setAttribute('data-state', state);
    else status.removeAttribute('data-state');
  }
  if (message && window.GBAppLifecycle && typeof window.GBAppLifecycle.announce === 'function') {
    try { window.GBAppLifecycle.announce(message); } catch (e) {}
  }
}

function renderCycle(cycle) {
  const el = document.getElementById('hrCycle');
  if (!el) return;
  el.textContent = cycleLabel(cycle);
  const range = cycle && [cycle.start_date, cycle.end_date].filter(Boolean).join(' – ');
  if (range) el.setAttribute('title', range);
  else el.removeAttribute('title');
}

function renderStats(values) {
  const cells = { headcount: 'hr-stat-headcount', onLeave: 'hr-stat-leave',
    openReqs: 'hr-stat-reqs', pendingReviews: 'hr-stat-reviews',
    turnover: 'hr-stat-turnover' };
  Object.keys(cells).forEach(key => {
    const el = document.getElementById(cells[key]);
    if (el && values[key] !== undefined && values[key] !== null) el.textContent = values[key];
  });
  const open = document.getElementById('hrOpenPositions');
  if (open && values.openReqs !== undefined && values.openReqs !== null) open.textContent = values.openReqs;
}

function renderFreshness() {
  const updated = document.getElementById('hrUpdated');
  if (updated) updated.textContent = formatSourceTime(statsState.sourceUpdatedAt);
  const refreshed = document.getElementById('hrRefreshed');
  if (refreshed) refreshed.textContent = formatSourceTime(statsState.lastRefreshAt);
}

function statsStatus(failures, total, hasData) {
  if (!failures.length) return { status: 'fresh', message: '' };
  const denied = failures.some(f => {
    const code = f.reason && (f.reason.status || String(f.reason.message || '').match(/\b(401|403)\b/)?.[1]);
    return String(code) === '401' || String(code) === '403';
  });
  if (denied) {
    return { status: 'denied', message: hasData
      ? tr('hr-sync-denied-data', 'Access denied — showing the last authorized data.')
      : tr('hr-sync-denied', 'Access denied — HR data requires an authorized role.') };
  }
  if (failures.length === total) {
    return { status: hasData ? 'stale' : 'error', message: hasData
      ? tr('hr-sync-stale', 'Stale — refresh failed; showing the last loaded data.')
      : tr('hr-sync-error', 'Unavailable — HR data could not be loaded.') };
  }
  return { status: 'partial', message: tr('hr-sync-partial',
    'Partial — some HR data could not be loaded; totals may be incomplete.') };
}

async function loadStats() {
  const ticket = ++statsLoadTicket;
  let results;
  try {
    results = await Promise.allSettled([
      app.fetchApi('/employees'), app.fetchApi('/recruitment'), app.fetchApi('/performance')
    ]);
  } catch (e) {
    results = [{ status: 'rejected', reason: e }, { status: 'rejected', reason: e },
      { status: 'rejected', reason: e }];
  }
  if (ticket !== statsLoadTicket) return;

  const [emp, rec, perf] = results;
  const failures = results.filter(r => r && r.status === 'rejected');
  const next = Object.assign({}, statsState.values || {});
  if (emp.status === 'fulfilled') {
    const emps = (emp.value && emp.value.items) || [];
    next.headcount = emps.length;
    next.onLeave = emps.filter(e => (e.status || '') === 'on_leave').length;
    next.turnover = emps.length
      ? ((emps.filter(e => (e.status || '') === 'terminated').length / emps.length) * 100).toFixed(0) + '%'
      : '0%';
  }
  if (rec.status === 'fulfilled') {
    const recs = (rec.value && rec.value.items) || [];
    next.openReqs = recs.filter(r => (r.status || '') === 'open').length;
  }

  // Declared cycle: explicit deployment configuration or the active cycle the
  // scoped /performance response returns for this branch.
  let cycle = configuredCycle();
  if (!cycle && perf.status === 'fulfilled') cycle = cycleFromPerformance(perf.value);
  if (!cycle && perf.status !== 'fulfilled') cycle = statsState.cycle;
  if (perf.status === 'fulfilled') {
    const cycles = (perf.value && perf.value.review_cycles) || [];
    const selected = cycle && cycle.id
      ? cycles.find(c => String(c && c.id) === String(cycle.id)) : null;
    const total = Number((selected || cycle || {}).total);
    const completed = Number((selected || cycle || {}).completed);
    next.pendingReviews = Number.isFinite(total) && Number.isFinite(completed)
      ? Math.max(0, total - completed) : null;
  }

  const sourceUpdatedAt = failures.length && statsState.sourceUpdatedAt !== null
    ? statsState.sourceUpdatedAt : sourceTimeFromResults(results);
  const hasData = statsState.hasData || failures.length < results.length;
  const state = statsStatus(failures, results.length, hasData);
  Object.assign(statsState, {
    values: next, cycle: cycle || null, sourceUpdatedAt: sourceUpdatedAt,
    lastRefreshAt: failures.length ? statsState.lastRefreshAt : new Date(),
    hasData: hasData, status: state.status
  });
  renderStats(next);
  renderCycle(statsState.cycle);
  renderFreshness();
  setSyncStatus(state.status, state.message);
}

async function loadTab(tab) {
try {
switch (tab) {
case 'employees': await loadEmployees(); break;
case 'recruitment': await loadRecruitment(); break;
case 'attendance': await loadAttendance(); break;
case 'performance': await loadPerformance(); break;
case 'payroll': await loadPayroll(); break;
case 'benefits': await loadBenefits(); break;
case 'training': await loadTraining(); break;
case 'reports': await loadReports(); break;
}
} catch (e) {
console.error('Failed to load ' + tab, e);
}
}

async function loadEmployees() {
const data = await fetchApi('/employees');
employeesData = data.items || [];
renderEmployees(employeesData);
}

function renderEmployees(employees) {
const grid = document.getElementById('employeeGrid');
grid.innerHTML = employees.map((e, i) => {
const np = nameParts(e.name);
return `
<div class="employee-card">
<div class="avatar avatar-${(i % 5) + 1}">${getInitials(np.first, np.last)}</div>
<div class="emp-info">
<div class="emp-name">${esc(e.name)}</div>
<div class="emp-role">${esc(e.role)}</div>
<div class="emp-dept">${esc(e.department)}</div>
<span class="badge ${empStatusBadge(e.status)}">${esc(e.status)}</span>
</div>
<div class="emp-actions">
<button class="btn-sm btn-edit" data-id="${esc(e.id)}">Edit</button>
<button class="btn-sm btn-terminate" data-id="${esc(e.id)}">Terminate</button>
</div>
</div>
`;
}).join('');
}

function getInitials(first, last) {
return ((first || '')[0] || '') + ((last || '')[0] || '');
}

function empStatusBadge(s) {
const map = { active: 'badge-success', on_leave: 'badge-warning', terminated: 'badge-danger', interview: 'badge-info' };
return map[(s || '').toLowerCase()] || 'badge-neutral';
}

function filterEmployees() {
const q = document.getElementById('empSearch').value.toLowerCase();
const dept = document.getElementById('empDeptFilter').value;
const status = document.getElementById('empStatusFilter').value;
let filtered = employeesData;
if (q) filtered = filtered.filter(e => (e.name || '').toLowerCase().includes(q) || (e.role || '').toLowerCase().includes(q));
if (dept) filtered = filtered.filter(e => e.department === dept);
if (status) filtered = filtered.filter(e => e.status === status);
renderEmployees(filtered);
}

function editEmployee(id) {
const emp = employeesData.find(e => e.id === id);
if (!emp) return;
const np = nameParts(emp.name);
document.getElementById('empModalTitle').textContent = 'Edit Employee';
document.getElementById('empFirstName').value = np.first;
document.getElementById('empLastName').value = np.last;
document.getElementById('empEmail').value = emp.email || '';
document.getElementById('empRole').value = emp.role || '';
document.getElementById('empDept').value = emp.department || '';
document.getElementById('empHireDate').value = (emp.hired_at || '').slice(0, 10);
document.getElementById('empForm').dataset.editId = id;
openModal('empModal');
}

async function handleEmpSubmit(e) {
e.preventDefault();
const editId = e.target.dataset.editId;
const first = document.getElementById('empFirstName').value;
const last = document.getElementById('empLastName').value;
const payload = {
name: (first + ' ' + last).trim(),
email: document.getElementById('empEmail').value,
role: document.getElementById('empRole').value,
department: document.getElementById('empDept').value
};
try {
if (editId) {
payload.status = 'active';
await fetchApi('/employees/' + editId, {
method: 'PUT',
headers: { 'Content-Type': 'application/json' },
body: JSON.stringify(payload)
});
delete e.target.dataset.editId;
} else {
await fetchApi('/employees', {
method: 'POST',
headers: { 'Content-Type': 'application/json' },
body: JSON.stringify(payload)
});
}
closeModal('empModal');
e.target.reset();
loadEmployees();
} catch (err) {
console.error('Save failed', err);
}
}

function terminateEmployee(id) {
GBModal.confirm('Are you sure you want to terminate this employee?', async function () {
const emp = employeesData.find(e => e.id === id);
if (!emp) return;
try {
await fetchApi('/employees/' + id, {
method: 'PUT',
headers: { 'Content-Type': 'application/json' },
body: JSON.stringify({
name: emp.name,
email: emp.email || '',
role: emp.role || '',
department: emp.department || '',
status: 'terminated'
})
});
loadEmployees();
} catch (e) {
console.error('Terminate failed', e);
}
});
}

Object.assign(app, {
  bootHr,
  setupDelegation,
  initTabs,
  initEvents,
  loadStats,
  statsState,
  loadTab,
  loadEmployees,
  renderEmployees,
  getInitials,
  empStatusBadge,
  filterEmployees,
  editEmployee,
  handleEmpSubmit,
  terminateEmployee,
});
})(window.__gbHr);
