// #3388 — only XRM contacts can be referred for an explicit HR review.
(() => {
    "use strict";
    const scope = window.__peopleScope;
    if (!scope) return;
    const { state, t, find, api, el, button, displayName, notice } = scope;
    const dialog = find("#hr-refer-modal");
    const vacancies = find("#hr-refer-vacancy");
    const note = find("#hr-refer-note");
    const status = find("#hr-refer-status");
    const submit = find("#hr-refer-submit");
    const cancel = find("#hr-refer-cancel");
    const referred = new Set();
    let loading;
    let saving = false;

    function referralError(error) {
        if (error.status === 401 || error.status === 403) {
            return t("people-refer-restricted", "HR access is required to refer a candidate.");
        }
        return t("people-refer-failed", "Could not record the referral ({reason}).",
            { reason: error.status || t("app-service-unavailable", "Service unavailable") });
    }

    function closeReferral() {
        if (saving) return;
        loading?.abort();
        dialog.close();
    }
    cancel.onclick = closeReferral;
    dialog.oncancel = event => {
        if (saving) event.preventDefault();
        else loading?.abort();
    };

    async function openReferDialog(contact, trigger) {
        if (dialog.open || saving || state.selected !== contact.id) return;
        loading?.abort();
        loading = new AbortController();
        const { signal } = loading;
        find("#hr-refer-contact").textContent = displayName(contact);
        note.value = "";
        vacancies.replaceChildren();
        status.textContent = t("people-refer-loading", "Loading vacancies…");
        submit.disabled = true;
        find("#hr-refer-form").onsubmit = event => {
            event.preventDefault();
            if (!signal.aborted && !submit.disabled) return submitReferral(contact, trigger);
        };
        dialog.showModal();
        try {
            const { data } = await api("/api/hr/recruitment", { signal });
            if (signal.aborted || !dialog.open) return;
            for (const job of Array.isArray(data) ? data : data.items) {
                if (!job.id || (job.status && job.status !== "open")) continue;
                const option = el("option", [job.position, job.department].filter(Boolean).join(" — ") || job.id);
                option.value = job.id;
                vacancies.append(option);
            }
            submit.disabled = !vacancies.options.length;
            status.textContent = submit.disabled
                ? t("people-refer-no-vacancy", "Open a vacancy before referring a candidate.") : "";
            if (!submit.disabled) vacancies.focus();
        } catch (error) {
            if (!signal.aborted) status.textContent = referralError(error);
        }
    }

    async function submitReferral(contact, trigger) {
        if (saving || !dialog.open || state.selected !== contact.id || !vacancies.value) return;
        const reason = note.value.trim();
        if (!reason) {
            status.textContent = t("people-refer-note-required", "Add a reason for this referral.");
            note.focus();
            return;
        }
        const vacancy = vacancies.selectedOptions[0].textContent;
        saving = submit.disabled = cancel.disabled = vacancies.disabled = note.disabled = true;
        status.textContent = t("label-saving", "Saving…");
        try {
            await api("/api/hr/candidates/" + encodeURIComponent(contact.id), {
                method: "POST",
                body: JSON.stringify({ disposition: "advance", reason, vacancy_id: vacancies.value })
            });
            referred.add(contact.id);
            trigger.textContent = t("people-referred-badge", "Referred to HR");
            trigger.disabled = true;
            dialog.close();
            notice(t("people-refer-success", "Referral recorded for {vacancy}.", { vacancy }));
        } catch (error) {
            status.textContent = referralError(error);
        } finally {
            saving = cancel.disabled = vacancies.disabled = note.disabled = false;
            submit.disabled = referred.has(contact.id);
        }
    }

    function decorateProfile(contact, actions, details) {
        const sent = referred.has(contact.id);
        const refer = button(sent ? t("people-referred-badge", "Referred to HR") : t("people-refer-hr", "Refer to HR"),
            () => openReferDialog(contact, refer));
        refer.dataset.action = "refer-hr";
        refer.disabled = sent;
        actions.append(refer);
        const fields = el("dl");
        for (const [label, value] of [
            [t("label-status", "Status"), contact.status],
            [t("attendant-source", "Source"), contact.source],
            [t("contacts-field-tags", "Tags"), contact.tags?.filter(Boolean).join(", ")]
        ]) {
            if (value) fields.append(el("dt", label), el("dd", value));
        }
        if (fields.children.length) details.append(fields);
        const activity = el("dl");
        for (const [label, value] of [
            [t("label-created", "Created"), contact.created_at],
            [t("label-updated", "Updated"), contact.updated_at]
        ]) {
            if (!value || !Number.isFinite(Date.parse(value))) continue;
            activity.append(el("dt", label), el("dd", new Date(value).toLocaleString()));
        }
        if (activity.children.length) details.append(el("h3", t("people-activity", "Activity")), activity);
        scope.renderDuplicates(contact, details);
    }

    scope.decorateProfile = decorateProfile;
})();
