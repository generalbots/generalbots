(function (app) {
    'use strict';
    const {get, fetchApi, t, esc, empty, list, live, feedback} = app;
    const host = get('hrCandidateList');
    const search = get('hrCandidateSearch');
    const queue = get('hrCandidateQueue');
    const prev = get('hrCandidatePrev');
    const next = get('hrCandidateNext');
    const count = get('hrCandidateCount');
    const PAGE = 25;
    const DISPOSITIONS = {
        advance: { label: 'hr-review-state-advance', fallback: 'Advanced' },
        hold: { label: 'hr-review-state-hold', fallback: 'On hold' },
        reject: { label: 'hr-review-state-reject', fallback: 'Rejected' },
        unrelated: { label: 'hr-review-state-unrelated', fallback: 'Unrelated' }
    };
    let vacancies = [];
    let ticket = 0;

    function stateBadge(person) {
        const decision = DISPOSITIONS[person.review?.disposition];
        const state = decision ? person.review.disposition : queue.value;
        const label = decision ? t(decision.label, decision.fallback) :
            state === 'applications' ? t('hr-review-state-application', 'Application') :
                t('hr-review-state-none', 'Needs review');
        return '<span class="hr-badge" data-status="' + esc(state) + '">' + esc(label) + '</span>';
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
        const review = person.review;
        if (!review) return '';
        const parts = [];
        if (review.vacancy_position) parts.push(esc(review.vacancy_position));
        if (review.reason) parts.push('“' + esc(review.reason) + '”');
        parts.push(esc(review.actor_email || t('hr-review-unknown-actor', 'Unknown reviewer')));
        const when = formatDate(review.reviewed_at);
        if (when) parts.push(esc(when));
        return '<div class="hr-review-detail">' + parts.join(' · ') + '</div>';
    }

    function vacancyOptions(selected) {
        const options = ['<option value="">' + esc(t('hr-review-none-vacancy', 'No vacancy')) + '</option>'];
        vacancies.forEach(function (job) {
            const value = String(job.id || '');
            if (!value) return;
            const label = [job.position, job.department].filter(Boolean).join(' — ') || value;
            options.push('<option value="' + esc(value) + '"' +
                (value === String(selected || '') ? ' selected' : '') + '>' +
                esc(label) + '</option>');
        });
        return options.join('');
    }

    function dispositionOptions(selected) {
        return ['advance', 'hold', 'reject', 'unrelated'].map(function (value) {
            const meta = DISPOSITIONS[value];
            return '<option value="' + value + '"' +
                (value === String(selected || '') ? ' selected' : '') + '>' +
                esc(t(meta.label, meta.fallback)) + '</option>';
        }).join('');
    }

    function reviewForm(person) {
        const review = person.review || {};
        const current = DISPOSITIONS[review.disposition] ? review.disposition : 'hold';
        const needsVacancy = current === 'advance';
        return '<details class="hr-review-panel">' +
            '<summary>' + esc(t(review.disposition ? 'hr-review-change' : 'hr-review-open',
                review.disposition ? 'Change disposition' : 'Review disposition')) + '</summary>' +
            '<div class="hr-review-body">' +
            '<label class="hr-review-field"><span>' + esc(t('hr-review-disposition', 'Disposition')) + '</span>' +
            '<select data-hr-disposition>' + dispositionOptions(current) + '</select></label>' +
            '<label class="hr-review-field" data-hr-vacancy-field' + (needsVacancy ? '' : ' hidden') + '><span>' +
            esc(t('hr-review-vacancy', 'Vacancy')) + '</span>' +
            '<select data-hr-vacancy' + (needsVacancy ? '' : ' disabled') + '>' +
            vacancyOptions(review.vacancy_id) + '</select></label>' +
            '<label class="hr-review-field hr-review-reason"><span>' +
            esc(t('hr-review-reason', 'Reason')) + '</span>' +
            '<input type="text" maxlength="1000" data-hr-reason value="' +
            esc(review.reason || '') + '" placeholder="' +
            esc(t('hr-review-reason-placeholder', 'Why this decision?')) + '"></label>' +
            '<div class="hr-review-actions">' +
            '<button type="button" class="btn-secondary" data-hr-cancel>' +
            esc(t('action-cancel', 'Cancel')) + '</button>' +
            '<button type="button" class="btn-primary" data-hr-save>' +
            esc(t('hr-review-save', 'Save review')) + '</button>' +
            '</div></div></details>';
    }

    function cardHtml(person) {
        return '<article class="hr-item hr-candidate-card" data-contact="' + esc(person.id) + '">' +
            '<div class="hr-candidate-head"><div><strong>' +
            esc(person.name || t('label-unknown', 'Unknown')) + '</strong><small>' + esc(person.title) +
            '</small><div class="hr-review-line">' + stateBadge(person) + reviewDetail(person) +
            '</div></div><div class="hr-actions">' +
            '<button type="button" class="btn-secondary" data-profile>' +
            esc(t('hr-open-profile', 'Open profile')) + '</button>' +
            '<button type="button" class="btn-secondary" data-open-chat>' +
            esc(t('entity-chat-open', 'Open in Chat')) + '</button></div></div>' +
            reviewForm(person) + '</article>';
    }

    function openRecord(person, chat) {
        const {id, name} = person;
        const type = person.type === 'contact' ? 'contact' : 'person';
        if (chat && window.GBEntityChat?.open) {
            window.GBEntityChat.open({type, id, name});
        } else if (!chat && window.WindowManager?.openDeepLink) {
            const params = type === 'contact' ? {contact_id: id} : {employee_id: id};
            window.WindowManager.openDeepLink('people', params);
        } else {
            feedback(t('app-service-unavailable', 'Service unavailable'), true);
        }
    }

    async function saveReview(card, current, render) {
        const save = card.querySelector('[data-hr-save]');
        if (save.disabled) return;
        const disposition = card.querySelector('[data-hr-disposition]').value;
        const reasonField = card.querySelector('[data-hr-reason]');
        const reason = reasonField.value.trim();
        const vacancy = card.querySelector('[data-hr-vacancy]');
        if (!reason) {
            feedback(t('hr-review-reason-required', 'Add a reason before saving.'), true);
            reasonField.focus();
            return;
        }
        if (disposition === 'advance' && !vacancy.value) {
            feedback(t('hr-review-vacancy-required', 'Choose a vacancy to advance this candidate.'), true);
            vacancy.focus();
            return;
        }
        const body = {disposition, reason};
        if (disposition === 'advance') body.vacancy_id = vacancy.value;
        save.disabled = true;
        try {
            await fetchApi('candidates/' + encodeURIComponent(card.dataset.contact), body);
            if (!current()) return;
            feedback(t('hr-review-saved', 'Review saved.'));
            await render();
        } catch (error) {
            if (!current()) return;
            feedback(error.status === 401 || error.status === 403
                ? t('hr-queue-restricted', 'HR administrator access required')
                : t('hr-review-failed', 'Could not save the review.'), true);
        } finally {
            save.disabled = false;
        }
    }

    app.loadCandidates = function (version, jobs) {
        vacancies = jobs;
        let offset = 0;
        let timer;
        host.onchange = event => {
            const select = event.target.closest('[data-hr-disposition]');
            if (!select) return;
            const card = select.closest('[data-contact]');
            const hide = select.value !== 'advance';
            card.querySelector('[data-hr-vacancy-field]').hidden = hide;
            card.querySelector('[data-hr-vacancy]').disabled = hide;
        };
        async function render() {
            const request = ++ticket;
            const current = () => live(version) && request === ticket;
            prev.disabled = next.disabled = true;
            host.textContent = t('xrm-loading', 'Loading…');
            count.textContent = '';
            try {
                const query = new URLSearchParams({
                    review: String(queue.value === 'review'), q: search.value.trim(), offset, with_reviews: true
                });
                const data = await fetchApi('candidates?' + query);
                if (!current()) return;
                const rows = list(data.items);
                if (!rows.length && offset > 0) {
                    offset = Math.max(0, offset - PAGE);
                    return render();
                }
                host.innerHTML = rows.map(cardHtml).join('') || empty();
                host.onclick = event => {
                    if (!current()) return;
                    const card = event.target.closest('[data-contact]');
                    if (!card) return;
                    const person = rows.find(row => row.id === card.dataset.contact);
                    if (!person) return;
                    if (event.target.closest('[data-profile]')) openRecord(person, false);
                    if (event.target.closest('[data-open-chat]')) openRecord(person, true);
                    if (event.target.closest('[data-hr-cancel]')) card.querySelector('details').open = false;
                    if (event.target.closest('[data-hr-save]')) saveReview(card, current, render);
                };
                count.textContent = data.total ? (offset + 1) + '–' + (offset + rows.length) + ' / ' + data.total : '0';
                prev.disabled = offset === 0;
                next.disabled = offset + rows.length >= data.total;
            } catch (error) {
                if (!current()) return;
                host.textContent = error.status === 401 || error.status === 403
                    ? t('hr-queue-restricted', 'HR administrator access required')
                    : t('app-service-unavailable', 'Service unavailable');
            }
        }
        prev.onclick = () => { offset = Math.max(0, offset - PAGE); render(); };
        next.onclick = () => { offset += PAGE; render(); };
        search.oninput = queue.onchange = () => {
            ++ticket;
            clearTimeout(timer);
            prev.disabled = next.disabled = true;
            offset = 0;
            timer = setTimeout(() => { if (live(version)) render(); }, 250);
        };
        render();
    };
})(window.__gbHr);
