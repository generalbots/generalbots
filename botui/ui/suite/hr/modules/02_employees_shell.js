
(function (app) {
'use strict';
const { fetchApi, nameParts, esc, showFeedback } = app;

// #3673 — several app windows share one document. Resolve the window that
// owns this module so tab work never reaches into a sibling window.
function appScope(el) {
return (el && el.closest &&
(el.closest('[data-app-id], [data-gb-window-app], [id^="window-body-"], .gb-app'))) || document;
}

const moduleRoot = appScope(document.currentScript);

let currentTab = 'employees';
let employeesData = [];
let canManage = false;
let employeeTicket = 0;

let employeeScope = new AbortController();
const dashboardRoot = moduleRoot.matches?.('[data-gb-app="hr"]') ? moduleRoot : moduleRoot.querySelector('[data-gb-app="hr"]');
const dashboardEvents = new AbortController();
const { editEmployee, openEmployeeForm, closeEmployeeForm, handleEmpSubmit } =
  app.createEmployeeEditor(moduleRoot, () => { loadEmployees(); loadStats(); }, () => employeeScope.signal);
dashboardEvents.signal.addEventListener('abort', () => employeeScope.abort(), { once: true });
let snapshot = null;
let lastRefreshAt = null;
let statsStatus = 'idle';
let statsLoadTicket = 0;
let selectedOrgId = null;

const loadPayroll = (...args) => app.loadPayroll(...args);
const loadBenefits = (...args) => app.loadBenefits(...args);
const loadTraining = (...args) => app.loadTraining(...args);
const loadReports = (...args) => app.loadReports(...args);
const loadRecruitment = (...args) => app.loadRecruitment(...args);
const postJob = (...args) => app.postJob(...args);
const exportEmployees = () => app.exportEmployees(employeeScope.signal);
const runPayroll = (...args) => app.runPayroll(...args);
const startReview = (...args) => app.startReview(...args);
const addCourse = (...args) => app.addCourse(...args);
const viewJob = (...args) => app.viewJob(...args);
const loadAttendance = (...args) => app.loadAttendance(...args);
const loadPerformance = (...args) => app.loadPerformance(...args);
const loadTimeline = (...args) => app.loadTimeline(...args);

function bootHr() {
initTabs();
initEvents();
setupDelegation();
bindDashboard();
loadStats();
loadTab(currentTab);
}

function setupDelegation() {
if (!dashboardRoot || dashboardRoot.dataset.hrDelegated === '1') return;
dashboardRoot.dataset.hrDelegated = '1';
dashboardRoot.addEventListener('click', (ev) => {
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
// #3658 — the frame's compact select and the rail share this one activation.
window.openHrTab = function (name) {
const target = moduleRoot.querySelector('.tab[data-tab="' + name + '"]');
if (target) target.click();
};
}

function initEvents() {
dashboardRoot?.querySelector('#refreshBtn').addEventListener('click', () => {
  loadStats();
  loadTab(currentTab);
}, { signal: dashboardEvents.signal });
moduleRoot.querySelector('#addEmployeeBtn').addEventListener('click', () => openEmployeeForm(null));
moduleRoot.querySelector('#closeEmpModal').addEventListener('click', closeEmployeeForm);
moduleRoot.querySelector('#cancelEmpBtn').addEventListener('click', closeEmployeeForm);
moduleRoot.querySelector('#empForm').addEventListener('submit', handleEmpSubmit);
moduleRoot.querySelector('#empSearch').addEventListener('input', filterEmployees);
moduleRoot.querySelector('#empDeptFilter').addEventListener('change', filterEmployees);
for (const id of ['empStatusFilter', 'empLocationFilter']) {
  moduleRoot.querySelector('#' + id).addEventListener('change', filterEmployees);
}
document.getElementById('postJobBtn').addEventListener('click', postJob);
moduleRoot.querySelector('#exportEmployeesBtn').addEventListener('click', exportEmployees);
document.getElementById('runPayrollBtn').addEventListener('click', runPayroll);
document.getElementById('startReviewBtn').addEventListener('click', startReview);
document.getElementById('addCourseBtn').addEventListener('click', addCourse);
const addGoalBtn = document.getElementById('addGoalBtn');
if (addGoalBtn && typeof app.addGoal === 'function') addGoalBtn.addEventListener('click', app.addGoal);
const attendanceDate = document.getElementById('hrAttendanceDate');
if (attendanceDate) attendanceDate.addEventListener('change', () => loadAttendance());
}

function clearSnapshot() {
  snapshot = null;
  lastRefreshAt = null;
}

function bindDashboard() {
  if (!dashboardRoot) return;
  const options = { signal: dashboardEvents.signal };
  const sessionKey = () => {
    const user = window.__GB_SESSION__;
    const auth = window.GBSession?.auth;
    return JSON.stringify([user?.user_id, user?.session_id, user?.bot_id, user?.role,
      auth?.org_id, auth?.branch_id]);
  };
  let session = sessionKey();
  window.addEventListener('i18n:localeChanged', () => {
    renderDashboard();
    if (employeesData.length) filterEmployees();
  }, options);
  const clearSession = () => {
    session = null;
    selectedOrgId = null;
    ++statsLoadTicket;
    clearEmployeeScope();
    clearSnapshot();
    statsStatus = 'denied';
    renderDashboard();
  };
  window.addEventListener('gb:session:cleared', clearSession, options);
  window.addEventListener('gb:session:ready', event => {
    if (event.detail?.authenticated === false) return clearSession();
    const next = sessionKey();
    if (next === session) return;
    session = next;
    reloadDashboard();
  }, options);
  window.addEventListener('organizationChanged', event => {
    selectedOrgId = event.detail?.organization?.id || null;
    reloadDashboard();
  }, options);

  const lifecycle = window.GBAppLifecycle;
  const instance = lifecycle?.instanceId?.(dashboardRoot);
  if (instance) lifecycle.onDispose(instance, () => dashboardEvents.abort());
  else lifecycle?.onCleanup('hr', () => dashboardEvents.abort());
}

function clearEmployeeScope() {
  employeeScope.abort();
  closeEmployeeForm();
  moduleRoot.querySelector('#empSearch').value = '';
  for (const id of ['empDeptFilter', 'empStatusFilter', 'empLocationFilter']) {
    moduleRoot.querySelector('#' + id).value = '';
  }
  setDirectory([], false);
}

function reloadDashboard() {
  clearEmployeeScope();
  employeeScope = new AbortController();
  loadEmployees();
  clearSnapshot();
  statsStatus = 'idle';
  renderDashboard();
  loadStats();
}

function hrT(key, fallback) {
  return typeof gbT === 'function' ? gbT(key, fallback) : fallback;
}

function formatTime(value) {
  if (value == null) return hrT('status-unavailable', 'Unavailable');
  const date = new Date(value);
  return typeof gbFormatDateTime === 'function' ? gbFormatDateTime(date) : date.toISOString();
}

function renderDashboard() {
  const cycle = snapshot?.active_cycle;
  const period = cycle ? cycle.start_date + ' – ' + cycle.end_date : '';
  const cycleEl = dashboardRoot.querySelector('#hrCycle');
  cycleEl.textContent = cycle ? [cycle.name, period].filter(Boolean).join(' · ') : '—';
  if (snapshot && !cycle) {
    cycleEl.textContent = hrT('hr-cycle-unconfigured', 'No active review cycle (not configured)');
  }
  const values = {
    hrUpdated: formatTime(snapshot?.source_updated_at),
    hrRefreshed: formatTime(lastRefreshAt),
    hrOpenPositions: snapshot?.open_requisitions,
    'hr-stat-reqs': snapshot?.open_requisitions,
    'hr-stat-headcount': snapshot?.headcount,
    'hr-stat-leave': snapshot?.on_leave,
    'hr-stat-reviews': cycle ? cycle.total - cycle.completed : null,
  };
  for (const [id, value] of Object.entries(values)) {
    dashboardRoot.querySelector('#' + id).textContent = value ?? '—';
  }

  const messages = {
    denied: () => hrT('hr-sync-denied', 'Access denied — HR data requires an authorized role.'),
    stale: () => hrT('hr-sync-stale', 'Stale — refresh failed; showing the last loaded data.'),
    error: () => hrT('hr-sync-error', 'Unavailable — HR data could not be loaded.'),
    partial: () => hrT('hr-sync-incomplete', 'Incomplete HR dashboard response.'),
  };
  const markers = { denied: 'permission', partial: 'partial-error', stale: 'stale', error: 'error' };
  const status = dashboardRoot.querySelector('#hrSyncStatus');
  let message = messages[statsStatus]?.() || '';
  if (statsStatus === 'partial' && snapshot) message += ' ' + messages.stale();
  status.textContent = message;
  status.hidden = !message;
  status.dataset.state = statsStatus;
  if (markers[statsStatus]) dashboardRoot.dataset.gbState = markers[statsStatus];
  else delete dashboardRoot.dataset.gbState;
}

function isCount(value) {
  return Number.isSafeInteger(value) && value >= 0;
}

function isComplete(data) {
  if (!data?.scope?.org_id || !data.scope.branch_id) return false;
  const cycle = data.active_cycle;
  return [data.headcount, data.on_leave, data.open_requisitions].every(isCount)
    && data.on_leave <= data.headcount
    && (data.source_updated_at === null || (typeof data.source_updated_at === 'string'
      && Number.isFinite(Date.parse(data.source_updated_at))))
    && (cycle === null || (cycle?.id && typeof cycle.name === 'string'
      && cycle.start_date && cycle.end_date && isCount(cycle.total)
      && isCount(cycle.completed) && cycle.completed <= cycle.total));
}

async function loadStats() {
  if (!dashboardRoot || dashboardEvents.signal.aborted) return;
  const ticket = ++statsLoadTicket;
  const isCurrent = () => ticket === statsLoadTicket && dashboardRoot.isConnected
    && !dashboardEvents.signal.aborted;
  try {
    const data = await app.fetchApi('/dashboard', { signal: dashboardEvents.signal });
    if (!isCurrent()) return;
    const scope = data?.scope;
    if (scope?.org_id && selectedOrgId && scope.org_id !== selectedOrgId) {
      clearSnapshot();
      statsStatus = 'denied';
    } else {
      if (snapshot && scope && (snapshot.scope.org_id !== scope.org_id
          || snapshot.scope.branch_id !== scope.branch_id)) clearSnapshot();
      if (isComplete(data)) {
        snapshot = data;
        lastRefreshAt = new Date();
        statsStatus = 'fresh';
      } else {
        statsStatus = 'partial';
      }
    }
  } catch (error) {
    if (!isCurrent()) return;
    if (error.status === 401 || error.status === 403) {
      clearSnapshot();
      statsStatus = 'denied';
    } else {
      statsStatus = snapshot ? 'stale' : 'error';
    }
  }
  renderDashboard();
}

async function loadTab(tab) {
try {
switch (tab) {
case 'employees': await loadEmployees(); break;
case 'recruitment': await loadRecruitment(); break;
case 'attendance': await loadAttendance(); if (typeof app.loadTimeOff === 'function') await app.loadTimeOff(); break;
case 'performance': await loadPerformance(); break;
case 'payroll': await loadPayroll(); break;
case 'benefits': await loadBenefits(); if (typeof app.loadOnboarding === 'function') await app.loadOnboarding(); break;
case 'training': await loadTraining(); break;
case 'reports': await loadReports(); break;
case 'timeline': await loadTimeline(); break;
}
} catch (e) {
console.error('Failed to load ' + tab, e);
}
}

function setDirectory(items, manage) {
  employeesData = items;
  canManage = manage;
  const add = moduleRoot.querySelector('#addEmployeeBtn');
  add.hidden = !canManage;
  add.disabled = !canManage;
  moduleRoot.querySelector('#exportEmployeesBtn').disabled = !items.length;
  filterEmployees();
}

async function loadEmployees() {
  const ticket = ++employeeTicket;
  const { signal } = employeeScope;
  if (signal.aborted) return;
  try {
    const data = await fetchApi('/employees', { signal });
    if (ticket !== employeeTicket || signal.aborted) return;
    if (data.can_manage !== true) closeEmployeeForm();
    setDirectory(app.list(data.items), data.can_manage === true);
  } catch (error) {
    if (ticket !== employeeTicket || signal.aborted) return;
    setDirectory([], false);
    if (error.status === 401 || error.status === 403) closeEmployeeForm();
    moduleRoot.querySelector('#employeeGrid').textContent =
      hrT('hr-load-failed', 'Some HR data could not be loaded. Refresh to retry.');
  }
}

function renderEmployees(employees) {
const grid = moduleRoot.querySelector('#employeeGrid');
if (!employees.length) {
  grid.textContent = hrT('label-no-results', 'No results found');
  return;
}
const labels = new Map(Array.from(moduleRoot.querySelectorAll('.emp-toolbar select option[value]:not([value=""])'),
  option => [option.value, option.textContent]));
grid.innerHTML = employees.map((e, i) => {
const np = nameParts(e.name);
return `
<div class="employee-card">
<div class="avatar avatar-${(i % 5) + 1}">${esc(getInitials(np.first, np.last))}</div>
<div class="emp-info">
<div class="emp-name">${esc(e.name)}</div>
<div class="emp-role">${esc(e.role)}</div>
<div class="emp-dept">${esc([e.department, e.location].filter(Boolean).map(code => labels.get(code) || code).join(' · '))}</div>
<span class="badge ${empStatusBadge(e.status)}">${esc(labels.get(e.status) || e.status)}</span>
</div>
${canManage ? `<div class="emp-actions">
<button class="btn-sm btn-edit" data-id="${esc(e.id)}">${esc(hrT('action-edit', 'Edit'))}</button>
<button class="btn-sm btn-terminate" data-id="${esc(e.id)}">${esc(hrT('hr-terminate-employee', 'Terminate'))}</button>
</div>` : ''}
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
const q = moduleRoot.querySelector('#empSearch').value.trim().toLowerCase();
const dept = moduleRoot.querySelector('#empDeptFilter').value;
const status = moduleRoot.querySelector('#empStatusFilter').value;
const location = moduleRoot.querySelector('#empLocationFilter').value;
let filtered = employeesData;
if (location) filtered = filtered.filter(e => e.location === location);
if (q) filtered = filtered.filter(e => (e.name || '').toLowerCase().includes(q) || (e.role || '').toLowerCase().includes(q));
if (dept) filtered = filtered.filter(e => e.department === dept);
if (status) filtered = filtered.filter(e => e.status === status);
renderEmployees(filtered);
}

function terminateEmployee(id) {
const { signal } = employeeScope;
GBModal.confirm(hrT('hr-confirm-termination', 'Are you sure you want to terminate this employee?'), async function () {
const emp = employeesData.find(e => e.id === id);
if (signal.aborted || !canManage || !emp) return;
try {
await fetchApi('/employees/' + id, {
method: 'PUT',
signal,
headers: { 'Content-Type': 'application/json' },
body: JSON.stringify({
name: emp.name,
status: 'terminated'
})
});
if (signal.aborted) return;
loadEmployees();
loadStats();
} catch (e) {
if (signal.aborted) return;
showFeedback(hrT('hr-save-failed', 'Could not save. Check the fields and try again.'), 'error');
}
});
}

Object.assign(app, {
  bootHr,
  setupDelegation,
  initTabs,
  initEvents,
  loadStats,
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
