(function (app) {
'use strict';

app.createEmployeeEditor = function (root, refresh, currentSignal) {
  const { fetchApi, t, nameParts, showFeedback } = app;
  const get = id => root.querySelector('#' + id);
  let draft = null;
  let request = 0;

  async function editEmployee(id) {
    const signal = currentSignal();
    const ticket = ++request;
    try {
      const data = await fetchApi('/employees/' + encodeURIComponent(id), { signal });
      if (ticket !== request || signal.aborted || !root.isConnected) return;
      if (data.item?.id !== id) throw new Error('Invalid employee response');
      openEmployeeForm(data.item);
    } catch (error) {
      if (ticket !== request || signal.aborted) return;
      showFeedback(error.status === 403
        ? t('hr-queue-restricted', 'HR administrator access required')
        : t('hr-load-failed', 'Some HR data could not be loaded. Refresh to retry.'), 'error');
    }
  }

  function closeEmployeeForm() {
    ++request;
    draft = null;
    get('empModal').classList.remove('open');
    get('empForm').reset();
    get('empDept').querySelector('[data-legacy]')?.remove();
    get('empFormStatus').textContent = '';
    const title = get('empModalTitle');
    title.setAttribute('data-i18n', 'hr-add-employee');
    title.textContent = t('hr-add-employee', 'Add Employee');
  }

  function openEmployeeForm(employee) {
    closeEmployeeForm();
    const title = get('empModalTitle');
    const form = get('empForm');
    form.querySelector('button[type="submit"]').disabled = false;
    if (employee) {
      const parts = nameParts(employee.name);
      title.removeAttribute('data-i18n');
      title.textContent = t('action-edit', 'Edit') + ' · ' + employee.name;
      get('empFirstName').value = parts.first;
      get('empLastName').value = parts.last;
      get('empEmail').value = employee.email || '';
      get('empRole').value = employee.role || '';
      const dept = get('empDept');
      if (employee.department && !Array.from(dept.options).some(o => o.value === employee.department)) {
        const option = new Option(employee.department, employee.department);
        option.dataset.legacy = '1';
        dept.add(option);
      }
      dept.value = employee.department || '';
      get('empHireDate').value = (employee.hired_at || '').slice(0, 10);
      get('empLocation').value = employee.location || '';
      get('empManager').value = employee.manager || '';
      get('empSalary').value = employee.salary ?? '';
      get('empType').value = employee.employment_type || '';
    }
    draft = { id: employee?.id, initial: readFields(), saving: false };
    get('empModal').classList.add('open');
    get('empModal').querySelector('.modal').scrollTop = 0;
    title.focus({ preventScroll: true });
  }

  function readFields() {
    return {
      name: (get('empFirstName').value.trim() + ' ' + get('empLastName').value.trim()).trim(),
      email: get('empEmail').value.trim(),
      role: get('empRole').value.trim(),
      department: get('empDept').value,
      hired_at: get('empHireDate').value,
      location: get('empLocation').value,
      manager: get('empManager').value.trim(),
      salary: get('empSalary').value || null,
      employment_type: get('empType').value
    };
  }

  async function handleEmpSubmit(event) {
    event.preventDefault();
    const signal = currentSignal();
    const current = draft;
    if (!current || current.saving) return;
    const submit = event.target.querySelector('button[type="submit"]');
    const status = get('empFormStatus');
    const payload = readFields();
    // Preserve changes made by another administrator, including an updated salary.
    if (current.id) {
      for (const key of Object.keys(payload)) {
        if (key !== 'name' && payload[key] === current.initial[key]) delete payload[key];
      }
    }
    current.saving = true;
    submit.disabled = true;
    status.textContent = '';
    try {
      await fetchApi(current.id ? '/employees/' + encodeURIComponent(current.id) : '/employees', {
        method: current.id ? 'PUT' : 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
        signal
      });
      if (draft === current) closeEmployeeForm();
      if (!signal.aborted) refresh();
    } catch (error) {
      if (draft === current && !signal.aborted) {
        status.textContent = t('hr-save-failed', 'Could not save. Check the fields and try again.');
      }
    } finally {
      current.saving = false;
      if (draft === current) submit.disabled = false;
    }
  }

  return { editEmployee, openEmployeeForm, closeEmployeeForm, handleEmpSubmit };
};
})(window.__gbHr);
