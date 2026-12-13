(() => {
    "use strict";
    const scope = window.__peopleScope;
    const { root, find, t, el, button, displayName, avatar, profileType, endpoint, api, notice, state, openChat } = scope;
    const panel = find("#contact-panel");
    const details = find("#contact-detail");
    const dialog = find("#contact-modal");
    const form = find("#contact-form");
    let detailRequest;
    let returnFocus;
    let saving = false;

    function closeProfile() {
        detailRequest?.abort();
        state.selected = null;
        panel.hidden = true;
        details.replaceChildren();
        if (returnFocus?.isConnected) returnFocus.focus({ preventScroll: true });
        else (find(".pp-row[aria-current] .pp-profile") || find("#people-search")).focus();
        find(".pp-row[aria-current]")?.removeAttribute("aria-current");
    }

    function linkedPeople(label, rows) {
        if (!rows?.length) return;
        details.append(el("h3", label));
        for (const member of rows) {
            details.append(button(displayName(member), () => showProfile("person", member.id), "pp-link"));
        }
    }

    async function showProfile(type, id) {
        detailRequest?.abort();
        detailRequest = new AbortController();
        const signal = detailRequest.signal;
        if (panel.hidden) returnFocus = document.activeElement;
        if (state.selected !== id) find(".pp-profile-notice").textContent = "";
        state.selected = id;
        panel.hidden = false;
        details.replaceChildren(el("p", t("label-loading", "Loading…")));
        find('[data-action="close"]').focus();
        panel.scrollTop = 0;
        root.querySelectorAll(".pp-row").forEach(row => {
            if (row.dataset.id === id) row.setAttribute("aria-current", "true");
            else row.removeAttribute("aria-current");
        });
        try {
            const { data, canManage } = await api(endpoint(type) + "/" + encodeURIComponent(id), { signal });
            if (signal.aborted) return;
            const row = data.person || data.team || data;
            if (!row?.id || row.id !== id) throw new Error();
            details.replaceChildren(avatar(row), el("h2", displayName(row)));
            if (type === "group") {
                if (row.description) details.append(el("p", row.description));
                linkedPeople(t("people-workspace-manager", "Manager"), data.leader ? [data.leader] : []);
                linkedPeople(t("people-tab-directory", "Directory"), data.members);
                if (!data.members?.length) details.append(el("p", t("contacts-empty-group", "This group has no members")));
                return;
            }
            const summary = [row.job_title, row.department || row.company].filter(Boolean).join(" · ");
            if (summary) details.append(el("p", summary));
            const actions = el("div", null, "pp-buttons");
            actions.append(button(t("entity-chat-open", "Open in Chat"), () => openChat(row, type), "btn-primary"));
            if (type === "contact" || canManage) {
                actions.append(button(t("action-edit", "Edit"), () => edit(type, row)));
            }
            details.append(actions);
            const fields = el("dl");
            for (const [label, value] of [
                [t("people-email", "Email"), row.email],
                [t("people-phone", "Phone"), row.phone || row.mobile],
                [t("people-notes", "Notes"), type === "contact" && row.notes],
                [t("people-tab-groups", "Groups"), data.teams?.map(team => team.name).join(", ")]
            ]) {
                if (!value) continue;
                const line = el("dd", value);
                if (value === row.email && /^[^\s?&#]+@[^\s?&#]+$/.test(value)) {
                    const mail = el("a", value);
                    mail.href = "mailto:" + encodeURIComponent(value).replace("%40", "@");
                    line.replaceChildren(mail);
                }
                fields.append(el("dt", label), line);
            }
            details.append(fields);
            linkedPeople(t("people-workspace-manager", "Manager"), data.manager ? [data.manager] : []);
            linkedPeople(t("people-workspace-reports", "Direct reports"), data.direct_reports);
            if (type === "contact") {
                scope.decorateProfile?.(row, actions, details);
                details.append(button(t("action-delete", "Delete"), event => removeContact(row, event.currentTarget), "pp-delete"));
            }
        } catch {
            if (!signal.aborted) details.replaceChildren(el("p", t("xrm-load-failed", "Could not load records")),
                button(t("action-retry", "Retry"), () => showProfile(type, id)));
        }
    }

    function removeContact(row, trigger) {
        const ask = t("contacts-confirm-delete", "Are you sure you want to delete this contact?");
        const confirm = button(t("action-delete", "Delete"), async () => {
            confirm.disabled = true;
            try {
                await api(endpoint("contact") + "/" + encodeURIComponent(row.id), { method: "DELETE" });
                if (state.selected === row.id) closeProfile();
                notice(t("contacts-success-deleted", "Contact deleted successfully"));
                scope.load();
            } catch {
                notice(t("contacts-error-delete", "Failed to delete contact"));
                confirm.disabled = false;
            }
        }, "pp-delete");
        const cancel = button(t("action-cancel", "Cancel"), () => {
            box.replaceWith(trigger);
            trigger.focus();
        });
        const box = el("div", null, "pp-buttons");
        box.append(el("p", ask), cancel, confirm);
        trigger.replaceWith(box);
        cancel.focus();
    }

    function edit(type, row = {}) {
        const contact = type === "contact";
        const fields = [
            ["first_name", t("people-first-name", "First name")],
            ["last_name", t("people-last-name", "Last name")],
            ["email", t("people-email", "Email"), "email"],
            ["phone", t("people-phone", "Phone"), "tel"],
            ["job_title", t("people-search-job-title", "Job title")],
            contact ? ["company", t("people-company", "Company")] : ["department", t("contacts-field-department", "Department")]
        ];
        if (contact) fields.push(["notes", t("people-notes", "Notes"), "textarea"]);
        find("#pp-form-title").textContent = row.id ? displayName(row) :
            contact ? t("people-add", "Add contact") : t("people-workspace-add", "Add person");
        const grid = find(".pp-fields");
        const error = find(".pp-error");
        grid.replaceChildren();
        error.textContent = "";
        for (const [name, text, kind] of fields) {
            const label = el("label", text);
            const input = el(kind === "textarea" ? "textarea" : "input");
            if (kind && kind !== "textarea") input.type = kind;
            input.name = name;
            input.value = row[name] || "";
            input.required = name === "first_name" && (!contact || !row.id || !!row.first_name);
            label.append(input);
            grid.append(label);
        }
        form.onsubmit = async event => {
            event.preventDefault();
            if (saving) return;
            const body = {};
            for (const [key, value] of new FormData(form)) {
                if (form.elements.namedItem(key).required && !value.trim()) {
                    error.textContent = t("contacts-error-required", "This field is required");
                    return;
                }
                if (value !== (row[key] || "")) body[key] = key === "email" && contact ? value.trim().toLowerCase() : value.trim();
            }
            if (row.id && !Object.keys(body).length) return dialog.close();
            if (row.id && !contact) body.expected_updated_at = row.updated_at;
            saving = true;
            const submit = form.querySelector('[type="submit"]');
            submit.disabled = true;
            error.textContent = t("label-saving", "Saving…");
            try {
                const path = endpoint(type) + (row.id ? "/" + encodeURIComponent(row.id) : "");
                const headers = contact && row.updated_at ? { "If-Match": JSON.stringify(row.updated_at) } : {};
                const { data } = await api(path, { method: row.id ? "PUT" : "POST", headers, body: JSON.stringify(body) });
                if (!data?.id) throw new Error();
                if (!row.id && contact && Object.entries(body).some(([key, value]) => data[key] !== value)) {
                    error.textContent = t("xrm-rel-duplicate", "This record already exists. Review the existing details before making changes.");
                    return;
                }
                dialog.close();
                notice(t("xrm-rel-saved", "Record saved"));
                await scope.load();
                if (root.isConnected && profileType() === type) showProfile(type, data.id);
            } catch (failure) {
                error.textContent = failure.status === 409 ?
                    t("people-workspace-stale", "This profile changed. Reopen it before saving.") : t("xrm-save-failed", "Save failed");
            } finally {
                saving = false;
                submit.disabled = false;
            }
        };
        dialog.showModal();
    }
    dialog.oncancel = event => { if (saving) event.preventDefault(); };
    find('[data-action="cancel"]').onclick = () => { if (!saving) dialog.close(); };
    find('[data-action="close"]').onclick = closeProfile;
    find('[data-action="add"]').onclick = () => edit(profileType());
    root.addEventListener("keydown", event => {
        if (event.key === "Escape" && !find("dialog[open]") && !panel.hidden) {
            event.preventDefault();
            closeProfile();
        }
    });
    Object.assign(scope, { showProfile, closeProfile });
})();
