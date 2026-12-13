(function () {
    'use strict';
    if (window.GBAppLifecycle) GBAppLifecycle.begin('hr');
    const root = document.querySelector('.hr-app:not([data-bound])');
    if (!root) return;
    root.dataset.bound = 'true';
    const get = id => root.querySelector('#' + id);
    const t = (key, fallback) => window.gbT?.(key, fallback) || fallback;
    const esc = value => String(value ?? '').replace(/[&<>"']/g, c => ({
        '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'
    })[c]);
    const empty = () => '<div class="hr-empty">' + esc(t('hr-none', 'No matching records')) + '</div>';
    const list = data => {
        if (!Array.isArray(data)) throw new Error('Invalid HR response');
        return data;
    };

    function badge(value) {
        const names = {
            active: t('label-active', 'Active'),
            on_leave: t('hr-status-on-leave', 'On leave'),
            terminated: t('hr-status-terminated', 'Terminated'),
            open: t('hr-open', 'Open'),
            completed: t('learn-completed', 'Completed'),
            draft: t('hr-draft', 'Draft'),
            present: t('hr-present', 'Present')
        };
        return '<span class="hr-badge" data-status="' + esc(value) + '">' +
            esc(Object.hasOwn(names, value) ? names[value] : value || '—') + '</span>';
    }

    function feedback(text, error = false) {
        const el = get('hrFeedback');
        el.textContent = text;
        el.classList.toggle('hr-problem', error);
    }

    async function fetchApi(path, payload, method = 'POST') {
        const headers = { Accept: 'application/json' };
        const opts = { credentials: 'same-origin', headers, cache: 'no-store' };
        if (payload) {
            opts.method = method;
            opts.body = JSON.stringify(payload);
            headers['Content-Type'] = 'application/json';
            const token = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
            if (token) headers['X-CSRF-Token'] = decodeURIComponent(token[1]);
        }
        const request = window.GBSession?.fetch?.bind(window.GBSession) || fetch;
        const response = await request('/api/hr/' + path, opts);
        if (!response.ok || response.redirected) throw Object.assign(new Error(), {status:response.status});
        return response.json();
    }

    function edit(title, fields, save, {description, confirm} = {}) {
        const dialog = root.querySelector('.hr-dialog');
        const form = get('hrForm');
        const inputs = form.querySelector('.hr-fields');
        const warning = form.querySelector('.hr-problem');
        const submit = form.querySelector('[type=submit]');
        const cancel = get('hrCancel');
        get('hrDialogTitle').textContent = title;
        inputs.replaceChildren();
        if (description) {
            const p = document.createElement('p');
            p.textContent = description;
            inputs.append(p);
        }
        warning.textContent = '';
        submit.textContent = confirm || t('action-save', 'Save');
        cancel.onclick = () => dialog.close();
        dialog.oncancel = event => { if (submit.disabled) event.preventDefault(); };
        for (const [name, caption, value = '', type = 'text', optional = false] of fields) {
            const label = document.createElement('label');
            label.textContent = caption;
            const input = document.createElement(Array.isArray(type) ? 'select' : 'input');
            if (Array.isArray(type)) {
                for (const [key, text] of type) input.add(new Option(text, key));
            } else {
                input.type = type;
                if (type === 'text' && !optional) input.pattern = '.*\\S.*';
                if (name === 'role' || name === 'department') input.maxLength = 100;
            }
            input.value = value;
            input.name = name;
            input.required = !optional;
            label.append(input);
            inputs.append(label);
        }
        form.onsubmit = async event => {
            event.preventDefault();
            if (submit.disabled) return;
            const data = Object.fromEntries([...new FormData(form)].map(([key, value]) => [key, value.trim()]));
            if (data.end_date < data.start_date) {
                warning.textContent = t('hr-check-dates', 'End date cannot precede start date');
                return;
            }
            submit.disabled = cancel.disabled = true;
            try {
                await save(data);
                dialog.close();
                await app.reload(t('hr-saved', 'Saved'));
            } catch (error) {
                warning.textContent = error.status === 409 ? t('hr-duplicate', 'This period already exists') :
                    t('hr-save-failed', 'Could not save. Check the fields and try again.');
            } finally {
                submit.disabled = cancel.disabled = false;
            }
        };
        dialog.showModal();
    }

    const app = { root, get, t, esc, empty, list, badge, feedback, fetchApi, edit };
    window.__gbHr = app;
})();
