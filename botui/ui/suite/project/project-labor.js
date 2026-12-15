(function (window, document) {
    'use strict';

    const panel = document.getElementById('project-labor-forecast');
    if (!panel) return;
    const status = panel.querySelector('[data-labor-status]');
    const content = panel.querySelector('[data-labor-content]');
    const refresh = panel.querySelector('[data-labor-refresh]');
    const pageSize = 20;
    let activeProject = null;
    let activeRequest = null;

    const issueText = {
        missing_actuals: ['project-labor-missing-actuals', 'Approved actual labor is missing'],
        missing_assignment: ['project-labor-missing-assignment', 'Work assignment is missing'],
        missing_effort: ['project-labor-missing-effort', 'Outstanding hours are missing'],
        missing_rate: ['project-labor-missing-rate', 'Hourly rate is missing'],
        incompatible_currency: ['project-labor-mixed-currency', 'Currency differs from the project currency'],
        duplicate_actual: ['project-labor-duplicate-actual', 'This approved entry appears on multiple lines'],
        invalid_amount: ['project-labor-invalid-amount', 'The rate cannot be used to calculate an amount'],
    };
    const sourceText = {
        approved_actual: ['project-labor-approved-source', 'Approved labor entry'],
        outstanding_effort: ['project-labor-outstanding-source', 'Outstanding assignment effort and resource rate'],
        planned_effort: ['project-labor-planned-source', 'Planned assignment effort and resource rate'],
    };

    function translate(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function node(tag, text, className) {
        const element = document.createElement(tag);
        if (text != null) element.textContent = text;
        if (className) element.className = className;
        return element;
    }

    function pair(list, label, value) {
        const group = node('div');
        group.append(node('dt', label), node('dd', value));
        list.append(group);
    }

    function locale() {
        return window.i18n?.getLocale() || document.documentElement.lang || 'en';
    }

    function money(amount, currency, fractionDigits) {
        if (amount == null || !currency) return '—';
        return new Intl.NumberFormat(locale(), {
            style: 'currency', currency, currencyDisplay: 'code',
            minimumFractionDigits: fractionDigits, maximumFractionDigits: fractionDigits,
        }).format(amount);
    }

    function minorMoney(minor, forecast) {
        if (minor == null || !forecast.currency) return '—';
        const negative = minor.startsWith('-');
        const places = forecast.fraction_digits;
        const digits = (negative ? minor.slice(1) : minor).padStart(places + 1, '0');
        const amount = places ? `${digits.slice(0, -places)}.${digits.slice(-places)}` : digits;
        return money(negative ? `-${amount}` : amount, forecast.currency, places);
    }

    function effort(minutes) {
        if (minutes == null) return '—';
        const units = [];
        const hours = Math.floor(minutes / 60);
        if (hours) units.push(new Intl.NumberFormat(locale(), { style: 'unit', unit: 'hour' }).format(hours));
        if (minutes % 60 || !hours) {
            units.push(new Intl.NumberFormat(locale(), { style: 'unit', unit: 'minute' }).format(minutes % 60));
        }
        return units.join(' ');
    }

    function detailRow(line, forecast) {
        const entry = node('li', null, 'project-labor-row');
        entry.append(node('h3', line.task_name));
        const details = node('dl', null, 'project-labor-values');
        if (line.assignment_id) {
            pair(details, translate('project-labor-assignment', 'Assignment'), line.resource_name || line.assignment_id);
            pair(details, translate('project-labor-assignment-id', 'Assignment ID'), line.assignment_id);
        }
        const dates = new Intl.DateTimeFormat(locale(), { dateStyle: 'medium', timeZone: 'UTC' });
        const start = dates.format(new Date(`${line.start_date}T00:00:00Z`));
        const end = dates.format(new Date(`${line.end_date}T00:00:00Z`));
        pair(details, translate('label-date', 'Date'), start === end ? start : `${start} – ${end}`);
        pair(details, translate('project-labor-effort', 'Work'), effort(line.minutes));
        if (line.rate_kind) {
            const label = line.rate_kind === 'overtime'
                ? translate('project-labor-overtime-rate', 'Overtime hourly rate')
                : translate('project-labor-standard-rate', 'Standard hourly rate');
            const ratePlaces = line.rate_amount?.split('.')[1]?.length || 0;
            pair(details, label, money(line.rate_amount, line.currency, Math.min(20, ratePlaces)));
        }
        const source = sourceText[line.source];
        if (source) {
            const label = translate(...source);
            pair(details, translate('project-labor-source', 'Source'),
                line.source_reference ? `${label} · ${line.source_reference}` : label);
        }
        pair(details, translate('project-labor-amount', 'Labor amount'), minorMoney(line.amount_minor, forecast));
        entry.append(details);
        const issue = issueText[line.issue];
        if (issue) entry.append(node('p', translate(...issue), 'project-labor-issue'));
        return entry;
    }

    function drillDown(forecast) {
        const details = node('details');
        details.open = forecast.partial;
        details.append(node('summary', translate('project-labor-breakdown', 'Assignment breakdown')));
        const list = node('ul', null, 'project-labor-lines');
        const lines = [...forecast.lines].sort((a, b) => Number(Boolean(b.issue)) - Number(Boolean(a.issue)));
        const pager = node('div', null, 'project-labor-pager');
        const previous = node('button', translate('action-previous', 'Previous'), 'btn-secondary');
        const next = node('button', translate('action-next', 'Next'), 'btn-secondary');
        previous.type = 'button';
        next.type = 'button';
        const pageStatus = node('span');
        pageStatus.setAttribute('role', 'status');
        pageStatus.setAttribute('aria-live', 'polite');
        pager.append(previous, pageStatus, next);
        details.append(list, pager);
        pager.hidden = lines.length <= pageSize;
        let first = 0;
        function renderPage() {
            const end = Math.min(first + pageSize, lines.length);
            list.replaceChildren(...lines.slice(first, end).map(line => detailRow(line, forecast)));
            pageStatus.textContent = `${first + 1}–${end} / ${lines.length}`;
            previous.disabled = first === 0;
            next.disabled = end === lines.length;
        }
        previous.addEventListener('click', () => {
            first -= pageSize;
            renderPage();
            if (previous.disabled) next.focus();
        });
        next.addEventListener('click', () => {
            first += pageSize;
            renderPage();
            if (next.disabled) previous.focus();
        });
        renderPage();
        return details;
    }

    function render(forecast) {
        const totals = node('dl', null, 'project-labor-values project-labor-totals');
        pair(totals, translate('project-labor-actual', 'Approved actual labor'), minorMoney(forecast.actual_minor, forecast));
        pair(totals, translate('project-labor-remaining', 'Remaining labor'), minorMoney(forecast.remaining_minor, forecast));
        if (forecast.partial) {
            pair(totals, translate('project-labor-known', 'Known labor subtotal'), minorMoney(forecast.known_minor, forecast));
        } else {
            pair(totals, translate('project-labor-total', 'Total forecast'), minorMoney(forecast.forecast_minor, forecast));
        }
        pair(totals, translate('project-labor-budget', 'Labor budget'), forecast.budget_minor == null
            ? translate('project-labor-no-budget', 'Budget not set') : minorMoney(forecast.budget_minor, forecast));
        if (forecast.variance_minor != null) {
            const variance = forecast.variance_minor;
            const label = variance.startsWith('-') ? translate('project-labor-under', 'Under budget')
                : variance === '0' ? translate('project-labor-on', 'On budget') : translate('project-labor-over', 'Over budget');
            pair(totals, label, minorMoney(variance.replace(/^-/, ''), forecast));
        }
        content.replaceChildren(totals);
        if (forecast.lines.length) content.append(drillDown(forecast));
        status.textContent = !forecast.currency ? translate('project-labor-no-currency', 'Project currency is missing')
            : forecast.partial ? translate('project-labor-incomplete', 'Forecast is incomplete. Review the assignment breakdown.')
                : translate('project-labor-updated', 'Labor forecast up to date');
    }

    function reset() {
        activeRequest?.abort();
        activeRequest = null;
        activeProject = null;
        panel.hidden = true;
        content.replaceChildren();
        status.textContent = '';
    }

    async function load(projectId, force = false) {
        if (!projectId) return reset();
        if (!force && activeProject === projectId && activeRequest) return;
        activeRequest?.abort();
        const request = new AbortController();
        activeRequest = request;
        activeProject = projectId;
        panel.hidden = false;
        content.replaceChildren();
        status.textContent = translate('project-labor-loading', 'Loading labor forecast…');
        try {
            const response = await fetch(`/api/projects/${encodeURIComponent(projectId)}/labor-forecast`, {
                signal: request.signal,
                cache: 'no-store',
            });
            if (activeRequest !== request || !panel.isConnected) return;
            if (response.status === 403) {
                status.textContent = translate('project-labor-denied', 'You do not have access to this labor forecast');
                return;
            }
            if (!response.ok) throw new Error();
            const forecast = await response.json();
            if (activeRequest !== request || !panel.isConnected) return;
            render(forecast);
        } catch (error) {
            if (activeRequest !== request || !panel.isConnected) return;
            status.textContent = translate('project-labor-load-failed', 'Labor forecast could not be loaded. Try refreshing.');
        } finally {
            if (activeRequest === request) activeRequest = null;
        }
    }

    refresh.addEventListener('click', () => load(activeProject, true));
    window.GBProjectLabor = { load, reset };
})(window, document);
