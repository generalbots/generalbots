/*
 * #3357/#3444 — candidate reconciliation and actionable review.
 *
 * HR shows two disjoint queues over the People directory:
 *   - "Application records": rows that carry explicit application evidence
 *     (kind/status/application_id) and are therefore candidates.
 *   - "Imports to review": legacy rows that cannot be verified as applications
 *     (legacy id/uuid or a legacy XRM source), so a human classifies them.
 * Rows that also exist as HR employees are dropped, and every row is de-duped
 * by normalized email (falling back to its record id) so an import cannot
 * appear twice.
 *
 * A review is a decision, not a reclassification: it is stored in
 * `hr_candidate_reviews` with the disposition, reason, vacancy, actor and time.
 * The contact record itself is never rewritten, so a legacy import stays in the
 * review queue until a reviewer explicitly decides what it is.
 */
(function (app) {
    'use strict';

    const PAGE = 25;
    const APPLICATION_KINDS = ['candidate', 'applicant'];
    const APPLICATION_STAGES = ['applied', 'applicant', 'candidate', 'screening', 'interview'];
    const LEGACY_SOURCES = ['legacy-xrm', 'legacy_xrm', 'xrm'];
    const DISPOSITIONS = {
        advance: { label: 'hr-review-state-advance', fallback: 'Advanced', badge: 'badge-info' },
        hold: { label: 'hr-review-state-hold', fallback: 'On hold', badge: 'badge-warning' },
        reject: { label: 'hr-review-state-reject', fallback: 'Rejected', badge: 'badge-danger' },
        unrelated: { label: 'hr-review-state-unrelated', fallback: 'Unrelated', badge: 'badge-neutral' },
        link: { label: 'hr-link-existing', fallback: 'Linked contact', badge: 'badge-info' },
        request_info: { label: 'hr-request-info', fallback: 'Information requested', badge: 'badge-warning' }
    };
    let offset = 0;
    let rows = [];
    let total = 0;
    let ticket = 0;
    let vacancies = [];
    let reviews = new Map();
    let reviewsDenied = false;
    let actionsBound = false;

    function t(key, fallback, params) {
        let text = fallback;
        try {
            if (typeof window.gbT === 'function') text = window.gbT(key, fallback, params) || fallback;
        } catch (error) {
            text = fallback;
        }
        if (!params) return text;
        return Object.keys(params).reduce(function (out, name) {
            return out.replace(new RegExp('\\{\\s*\\$?' + name + '\\s*\\}', 'g'), String(params[name]));
        }, text);
    }

    function el(id) {
        return document.getElementById(id);
    }

    function displayName(person) {
        return [person.first_name, person.last_name].filter(Boolean).join(' ').trim() ||
            person.email || String(person.id || '');
    }

    function readable(value) {
        return String(value === null || value === undefined ? '' : value).trim().toLowerCase();
    }

    function classify(person) {
        const custom = person.custom_fields && typeof person.custom_fields === 'object'
            ? person.custom_fields : {};
        const hasApplication = !!String(custom.application_id || '').trim();
        const applicant = hasApplication ||
            APPLICATION_KINDS.indexOf(readable(custom.kind)) !== -1 ||
            APPLICATION_STAGES.indexOf(readable(custom.status)) !== -1;
        const legacy = !!(custom.legacy_id || custom.legacy_uuid) ||
            LEGACY_SOURCES.indexOf(readable(person.source)) !== -1;
        return { applicant: applicant, review: legacy && !applicant };
    }

    function identity(person) {
        const email = readable(person.email);
        return email ? 'email:' + email : 'id:' + String(person.id || '');
    }

    function employeeKeys(employees) {
        const keys = new Set();
        (employees || []).forEach(function (row) {
            if (row.id) keys.add('id:' + String(row.id));
            if (readable(row.email)) keys.add('email:' + readable(row.email));
        });
        return keys;
    }

    async function loadDirectory() {
        const sender = window.GBSession && typeof window.GBSession.fetch === 'function'
            ? window.GBSession.fetch.bind(window.GBSession)
            : window.fetch.bind(window);
        const response = await sender('/api/people/directory?limit=500', {
            credentials: 'same-origin',
            headers: { 'Accept': 'application/json' }
        });
        if (!response.ok) {
            const failure = new Error('HTTP ' + response.status);
            failure.status = response.status;
            throw failure;
        }
        const data = await response.json();
        return Array.isArray(data) ? data : (data.items || data.contacts || []);
    }

    async function loadVacancies() {
        try {
            const data = await app.fetchApi('/recruitment');
            const list = Array.isArray(data) ? data : (data.items || []);
            vacancies = list.filter(function (job) {
                return !!job && !!job.id;
            });
        } catch (error) {
            vacancies = [];
        }
    }

    async function loadReviews() {
        try {
            const data = await app.fetchApi('/candidates');
            const list = Array.isArray(data) ? data : (data.items || []);
            reviews = new Map(list.map(function (review) {
                return [String(review.contact_id || review.contactId || ''), review];
            }));
            reviewsDenied = false;
        } catch (error) {
            reviews = new Map();
            reviewsDenied = String(error && error.status) === '401' ||
                String(error && error.status) === '403';
        }
    }

    function queueValue() {
        const select = el('hrCandidateQueue');
        return select && select.value === 'applications' ? 'applications' : 'review';
    }

    function visibleRows() {
        const term = readable(el('hrCandidateSearch') && el('hrCandidateSearch').value);
        return rows.filter(function (row) {
            if (!term) return true;
            return (displayName(row) + ' ' + (row.job_title || '')).toLowerCase().indexOf(term) !== -1;
        });
    }

    function openProfile(id) {
        if (!id || !window.WindowManager || typeof window.WindowManager.openDeepLink !== 'function') return;
        window.WindowManager.openDeepLink('people', { person_id: String(id) });
    }

    function reviewOf(person) {
        return reviews.get(String(person.id || '')) || null;
    }

    function stateBadge(person) {
        const review = reviewOf(person);
        if (review && DISPOSITIONS[review.disposition]) {
            const meta = DISPOSITIONS[review.disposition];
            return '<span class="badge ' + meta.badge + '">' +
                app.esc(t(meta.label, meta.fallback)) + '</span>';
        }
        const kind = classify(person);
        return kind.applicant
            ? '<span class="badge badge-info">' + app.esc(t('hr-review-state-application', 'Application')) + '</span>'
            : '<span class="badge badge-warning">' + app.esc(t('hr-review-state-none', 'Needs review')) + '</span>';
    }

    function formatDate(value) {
        if (!value) return '';
        const date = new Date(value);
        if (isNaN(date.getTime())) return '';
        try {
            return date.toLocaleString();
        } catch (error) {
            return date.toISOString().slice(0, 16).replace('T', ' ');
        }
    }

    function reviewDetail(person) {
        const review = reviewOf(person);
        if (!review) return '';
        const parts = [];
        if (review.vacancy_position) parts.push(app.esc(review.vacancy_position));
        if (review.reason) parts.push('“' + app.esc(review.reason) + '”');
        parts.push(app.esc(review.actor_email || t('hr-review-unknown-actor', 'Unknown reviewer')));
        const when = formatDate(review.reviewed_at);
        if (when) parts.push(app.esc(when));
        return '<div class="hr-review-detail">' + parts.join(' · ') + '</div>';
    }

    function vacancyOptions(selected) {
        const options = ['<option value="">' + app.esc(t('hr-review-none-vacancy', 'No vacancy')) + '</option>'];
        vacancies.forEach(function (job) {
            const value = String(job.id || '');
            if (!value) return;
            const label = [job.position, job.department].filter(Boolean).join(' — ') || value;
            options.push('<option value="' + app.escAttr(value) + '"' +
                (value === String(selected || '') ? ' selected' : '') + '>' +
                app.esc(label) + '</option>');
        });
        return options.join('');
    }

    function dispositionOptions(selected) {
        return ['advance', 'hold', 'request_info', 'link', 'reject', 'unrelated'].map(function (value) {
            const meta = DISPOSITIONS[value];
            return '<option value="' + value + '"' +
                (value === String(selected || '') ? ' selected' : '') + '>' +
                app.esc(t(meta.label, meta.fallback)) + '</option>';
        }).join('');
    }

    function reviewForm(person) {
        const review = reviewOf(person) || {};
        const current = DISPOSITIONS[review.disposition] ? review.disposition : 'hold';
        const needsVacancy = current === 'advance';
        return '<details class="hr-review-panel">' +
            '<summary>' + app.esc(t(review.disposition ? 'hr-review-change' : 'hr-review-open',
                review.disposition ? 'Change disposition' : 'Review disposition')) + '</summary>' +
            '<div class="hr-review-body">' +
            '<label class="hr-review-field"><span>' + app.esc(t('hr-review-disposition', 'Disposition')) + '</span>' +
            '<select data-hr-disposition>' + dispositionOptions(current) + '</select></label>' +
            '<label class="hr-review-field" data-hr-vacancy-field' + (needsVacancy ? '' : ' hidden') + '><span>' +
            app.esc(t('hr-review-vacancy', 'Vacancy')) + '</span>' +
            '<select data-hr-vacancy' + (needsVacancy ? '' : ' disabled') + '>' +
            vacancyOptions(review.vacancy_id) + '</select></label>' +
            '<label class="hr-review-field hr-review-reason"><span>' +
            app.esc(t('hr-review-reason', 'Reason')) + '</span>' +
            '<input type="text" maxlength="1000" data-hr-reason value="' +
            app.escAttr(review.reason || '') + '" placeholder="' +
            app.escAttr(t('hr-review-reason-placeholder', 'Why this decision?')) + '"></label>' +
            '<div class="hr-review-actions">' +
            '<button type="button" class="btn-secondary" data-hr-cancel>' +
            app.esc(t('action-cancel', 'Cancel')) + '</button>' +
            '<button type="button" class="btn-primary" data-hr-save>' +
            app.esc(t('hr-review-save', 'Save review')) + '</button>' +
            '</div></div></details>';
    }

    function render() {
        const host = el('hrCandidateList');
        const count = el('hrCandidateCount');
        const prev = el('hrCandidatePrev');
        const next = el('hrCandidateNext');
        if (!host) return;
        const filtered = visibleRows();
        total = filtered.length;
        const page = filtered.slice(offset, offset + PAGE);
        if (prev) prev.disabled = offset === 0;
        if (next) next.disabled = offset + PAGE >= total;
        if (count) {
            count.textContent = total
                ? (offset + 1) + '–' + (offset + page.length) + ' / ' + total
                : '0';
        }
        if (!page.length) {
            host.innerHTML = '<div class="empty-state"><p>' +
                app.esc(t('hr-none', 'No matching records')) + '</p></div>';
            return;
        }
        const denied = reviewsDenied
            ? '<p class="hr-review-denied" role="status">' +
              app.esc(t('hr-review-restricted', 'Review states are unavailable (HR access required).')) +
              '</p>'
            : '';
        host.innerHTML = denied + page.map(function (person) {
            const id = String(person.id || '');
            return '<article class="job-card hr-candidate-card" data-contact="' + app.esc(id) + '">' +
                '<div class="hr-candidate-head">' +
                '<div class="job-info">' +
                '<div class="job-title">' + app.esc(displayName(person)) + '</div>' +
                '<div class="job-meta"><span>' +
                app.esc(person.job_title || t('hr-position', 'Position')) + '</span>' +
                (person.email ? '<span>' + app.esc(person.email) + '</span>' : '') + '</div>' +
                '<div class="hr-review-line">' + stateBadge(person) + reviewDetail(person) + '</div>' +
                '</div>' +
                (person.email
                    ? '<button type="button" class="btn-outline btn-email" data-gb-send-email data-to="' +
                      app.escAttr(person.email) + '" data-app="hr" data-entity="candidate" data-record-id="' +
                      app.escAttr(id) + '" data-record-label="' + app.escAttr(displayName(person)) + '">' +
                      app.esc(t('contacts-action-send-email', 'Send Email')) + '</button>'
                    : '') +
                '<button type="button" class="btn-outline btn-view" data-profile="' +
                app.escAttr(id) + '">' + app.esc(t('hr-open-profile', 'Open profile')) + '</button>' +
                '<button type="button" class="btn-secondary" data-hr-chat="' + app.escAttr(id) + '">' + app.esc(t('entity-chat-open', 'Open in Chat')) + '</button>' +
                '</div>' +
                reviewForm(person) +
                '</article>';
        }).join('');
        host.querySelectorAll('[data-profile]').forEach(function (button) {
            button.addEventListener('click', function () {
                openProfile(button.getAttribute('data-profile'));
            });
        });
        bindActions(host);
    }

    function bindActions(host) {
        if (actionsBound) return;
        actionsBound = true;
        host.addEventListener('change', function (event) {
            const select = event.target.closest('[data-hr-disposition]');
            if (!select) return;
            const card = select.closest('.hr-candidate-card');
            if (!card) return;
            const field = card.querySelector('[data-hr-vacancy-field]');
            const vacancy = card.querySelector('[data-hr-vacancy]');
            const needsVacancy = select.value === 'advance';
            if (field) field.hidden = !needsVacancy;
            if (vacancy) vacancy.disabled = !needsVacancy;
        });
        host.addEventListener('click', function (event) {
            const cancel = event.target.closest('[data-hr-cancel]');
            if (cancel) {
                const panel = cancel.closest('details');
                if (panel) panel.open = false;
                return;
            }
            const save = event.target.closest('[data-hr-save]');
            if (save) saveReview(save.closest('.hr-candidate-card'));
        });
    }

    async function saveReview(card) {
        if (!card) return;
        const contactId = card.getAttribute('data-contact');
        const disposition = (card.querySelector('[data-hr-disposition]') || {}).value || '';
        const reasonField = card.querySelector('[data-hr-reason]');
        const reason = reasonField ? reasonField.value.trim() : '';
        const vacancyField = card.querySelector('[data-hr-vacancy-field]');
        const vacancy = vacancyField && !vacancyField.hidden
            ? (card.querySelector('[data-hr-vacancy]') || {}).value || ''
            : '';
        if (!reason) {
            app.showFeedback(t('hr-review-reason-required', 'Add a reason before saving.'), 'error');
            if (reasonField) reasonField.focus();
            return;
        }
        if (disposition === 'advance' && !vacancy) {
            app.showFeedback(t('hr-review-vacancy-required', 'Choose a vacancy to advance this candidate.'), 'error');
            const select = card.querySelector('[data-hr-vacancy]');
            if (select) select.focus();
            return;
        }
        const body = { disposition: disposition, reason: reason };
        if (vacancy) body.vacancy_id = vacancy;
        try {
            await app.fetchApi('/candidates/' + encodeURIComponent(contactId), {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify(body)
            });
            app.showFeedback(t('hr-review-saved', 'Review saved.'), 'success');
            await loadReviews();
            render();
        } catch (error) {
            const denied = String(error && error.status) === '401' || String(error && error.status) === '403';
            app.showFeedback(denied
                ? t('hr-queue-restricted', 'HR administrator access required')
                : t('hr-review-failed', 'Could not save the review.'), 'error');
        }
    }

    async function loadCandidates() {
        const host = el('hrCandidateList');
        if (!host) return;
        const request = ++ticket;
        host.textContent = t('xrm-loading', 'Loading…');
        const count = el('hrCandidateCount');
        if (count) count.textContent = '';
        try {
            const results = await Promise.all([
                loadDirectory(),
                app.fetchApi('/employees').catch(function (error) {
                    // Without the employee list we cannot prove a row is not
                    // already staff, so a denied call must not import it.
                    if (String(error && error.message).indexOf('403') !== -1) throw error;
                    return { items: [] };
                }),
                loadVacancies(),
                loadReviews()
            ]);
            if (request !== ticket) return;
            const employees = Array.isArray(results[1]) ? results[1] : (results[1].items || []);
            const keys = employeeKeys(employees);
            const seen = new Set();
            const queue = queueValue();
            rows = (results[0] || []).filter(function (person) {
                const kind = classify(person);
                const review = reviews.get(String(person.id || ''));
                // An explicit review may put a record in the queue even when
                // its import carried no application evidence — the human
                // decision is visible, the contact itself stays untouched.
                const inApplications = kind.applicant ||
                    (review && review.disposition === 'advance');
                const inReview = kind.review || (review && !kind.applicant);
                if (queue === 'applications' ? !inApplications : !inReview) return false;
                const key = identity(person);
                // An employee already owns the record; do not re-import it.
                if (keys.has(key) || (person.id && keys.has('id:' + String(person.id)))) return false;
                if (seen.has(key)) return false;
                seen.add(key);
                return true;
            }).sort(function (a, b) {
                return displayName(a).localeCompare(displayName(b));
            });
            offset = 0;
            render();
        } catch (error) {
            if (request !== ticket) return;
            rows = [];
            const status = error && (error.status || String(error.message || '').match(/\b(401|403)\b/)?.[1]);
            const denied = String(status) === '401' || String(status) === '403';
            host.innerHTML = '<div class="empty-state"><p>' +
                app.esc(denied
                    ? t('hr-queue-restricted', 'HR administrator access required')
                    : t('app-service-unavailable', 'Service unavailable')) + '</p></div>';
            if (count) count.textContent = '0';
        }
    }

    function bind() {
        const search = el('hrCandidateSearch');
        const select = el('hrCandidateQueue');
        const prev = el('hrCandidatePrev');
        const next = el('hrCandidateNext');
        if (!el('hrCandidateList') || !select) return;
        let timer;
        if (search) {
            search.addEventListener('input', function () {
                clearTimeout(timer);
                offset = 0;
                timer = setTimeout(render, 200);
            });
        }
        select.addEventListener('change', loadCandidates);
        if (prev) prev.addEventListener('click', function () {
            offset = Math.max(0, offset - PAGE);
            render();
        });
        if (next) next.addEventListener('click', function () {
            offset += PAGE;
            render();
        });
        loadCandidates();
    }

    app.loadCandidates = loadCandidates;
    app.renderCandidates = render;

    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', bind);
    else bind();
})(window.__gbHr = window.__gbHr || {});
