"use strict";

/* People — organization workspace forms, actions and delete flows. */
(function () {
    const scope = window.__peopleScope;
    const core = scope && scope._peopleOrg;
    if (!scope || !core) return;
    const apiFetch = scope.apiFetch;
    const t = core.t;
    const escapeHtml = core.escapeHtml;
    const orgState = core.orgState;
    const personName = core.personName;
    const personOptionLabel = core.personOptionLabel;
    const findPerson = core.findPerson;
    const setOrgStatus = core.setOrgStatus;
    const loadOrganization = core.loadOrganization;

    function ensureModal() {
        let dialog = document.getElementById("org-item-modal");
        if (dialog) return dialog;
        dialog = document.createElement("dialog");
        dialog.id = "org-item-modal";
        dialog.className = "modal org-modal";
        dialog.innerHTML =
            '<div class="modal-content"><div class="modal-header">' +
            '<h2 data-org-modal-title></h2>' +
            '<button type="button" class="close-btn" data-org-modal-close aria-label="' + escapeHtml(t("action-close", "Close")) + '">×</button>' +
            "</div><form data-org-modal-form>" +
            '<div data-org-modal-fields class="org-form-fields"></div>' +
            '<p class="people-status" data-org-modal-status role="status" aria-live="polite"></p>' +
            '<div class="form-actions">' +
            '<button type="button" class="btn btn-secondary" data-org-modal-cancel>' + escapeHtml(t("action-cancel", "Cancel")) + "</button>" +
            '<button type="submit" class="btn btn-primary" data-org-modal-submit>' + escapeHtml(t("action-save", "Save")) + "</button>" +
            "</div></form></div>";
        document.body.appendChild(dialog);
        dialog.querySelector("[data-org-modal-close]").addEventListener("click", function () { dialog.close(); });
        dialog.querySelector("[data-org-modal-cancel]").addEventListener("click", function () { dialog.close(); });
        return dialog;
    }

    function fieldControl(field) {
        const group = document.createElement("div");
        group.className = field.type === "checkbox" ? "form-group org-form-check" : "form-group";
        const label = document.createElement(field.type === "checkbox" ? "label" : "label");
        label.textContent = t(field.labelKey, field.labelFallback);
        if (field.type === "checkbox") {
            const input = document.createElement("input");
            input.type = "checkbox";
            input.name = field.name;
            input.checked = !!field.value;
            group.appendChild(input);
            group.appendChild(label);
            return group;
        }
        group.appendChild(label);
        let input;
        if (field.type === "select") {
            input = document.createElement("select");
            (field.options || []).forEach(function (option) {
                const node = document.createElement("option");
                node.value = String(option.value == null ? "" : option.value);
                node.textContent = option.label;
                if (String(field.value == null ? "" : field.value) === node.value) node.selected = true;
                input.appendChild(node);
            });
        } else if (field.type === "textarea") {
            input = document.createElement("textarea");
            input.rows = 3;
            input.value = field.value == null ? "" : String(field.value);
        } else {
            input = document.createElement("input");
            input.type = field.type === "number" ? "number" : "text";
            input.value = field.value == null ? "" : String(field.value);
        }
        input.name = field.name;
        if (field.required) input.required = true;
        if (field.min != null) input.min = String(field.min);
        group.appendChild(input);
        return group;
    }

    function openForm(config) {
        const dialog = ensureModal();
        const title = dialog.querySelector("[data-org-modal-title]");
        const fieldsHost = dialog.querySelector("[data-org-modal-fields]");
        const form = dialog.querySelector("[data-org-modal-form]");
        const status = dialog.querySelector("[data-org-modal-status]");
        const submit = dialog.querySelector("[data-org-modal-submit]");
        title.textContent = t(config.titleKey, config.titleFallback);
        fieldsHost.replaceChildren();
        (config.fields || []).forEach(function (field) { fieldsHost.appendChild(fieldControl(field)); });
        status.textContent = "";
        submit.disabled = false;
        const submitHandler = async function (event) {
            event.preventDefault();
            if (!scope.state.canManagePeople) return;
            const values = {};
            (config.fields || []).forEach(function (field) {
                const input = form.querySelector('[name="' + field.name + '"]');
                if (!input) return;
                if (field.type === "checkbox") values[field.name] = !!input.checked;
                else if (field.type === "number") values[field.name] = input.value === "" ? null : Number(input.value);
                else values[field.name] = String(input.value || "").trim();
            });
            status.textContent = "";
            submit.disabled = true;
            try {
                await config.onSubmit(values);
                dialog.close();
            } catch (error) {
                status.textContent = t(config.errorKey || "people-org-save-failed", config.errorFallback || "Could not save ({reason}).", { reason: error && error.message ? error.message : String(error) });
            } finally {
                submit.disabled = false;
            }
        };
        form.onsubmit = submitHandler;
        if (dialog.open) dialog.close();
        if (dialog.showModal) dialog.showModal();
        if (status) status.setAttribute("role", "status");
        return dialog;
    }

    function openTeamForm(team) {
        const data = orgState();
        return openForm({
            titleKey: team ? "people-org-edit-team" : "people-org-add-team",
            titleFallback: team ? "Edit team" : "Add team",
            fields: [
                { name: "name", labelKey: "people-org-team-name", labelFallback: "Team name", type: "text", value: team ? team.name : "", required: true },
                { name: "description", labelKey: "people-org-team-desc", labelFallback: "Description", type: "textarea", value: team ? team.description : "" },
                { name: "leader_id", labelKey: "people-org-team-leader", labelFallback: "Leader", type: "select", value: team ? team.leader_id : "", options: [{ value: "", label: t("people-org-no-leader", "No leader") }].concat(data.people.map(function (p) { return { value: p.id, label: personOptionLabel(p) }; })) },
                { name: "parent_team_id", labelKey: "people-org-team-parent", labelFallback: "Parent team", type: "select", value: team ? team.parent_team_id : "", options: [{ value: "", label: t("people-org-no-parent", "No parent team") }].concat(data.teams.filter(function (entry) { return !team || String(entry.id) !== String(team.id); }).map(function (entry) { return { value: entry.id, label: entry.name }; })) },
                { name: "color", labelKey: "people-org-team-color", labelFallback: "Color", type: "text", value: team ? team.color || "" : "" },
            ],
            onSubmit: async function (values) {
                if (!values.name) throw new Error(t("people-org-name-required", "Name is required."));
                const payload = { name: values.name, description: values.description || null, leader_id: values.leader_id || null, parent_team_id: values.parent_team_id || null, color: values.color || null };
                if (team) await apiFetch("/api/people/teams/" + encodeURIComponent(team.id), { method: "PUT", body: JSON.stringify(payload) });
                else await apiFetch("/api/people/teams", { method: "POST", body: JSON.stringify(payload) });
                setOrgStatus(t("people-org-saved", "Saved."));
                await loadOrganization();
            },
        });
    }

    function openDepartmentForm(dept) {
        const data = orgState();
        return openForm({
            titleKey: dept ? "people-org-edit-department" : "people-org-add-department",
            titleFallback: dept ? "Edit department" : "Add department",
            fields: [
                { name: "name", labelKey: "people-org-dept-name", labelFallback: "Department name", type: "text", value: dept ? dept.name : "", required: true },
                { name: "code", labelKey: "people-org-dept-code", labelFallback: "Code", type: "text", value: dept ? dept.code : "", required: true },
                { name: "description", labelKey: "people-org-dept-desc", labelFallback: "Description", type: "textarea", value: dept ? dept.description : "" },
                { name: "parent_id", labelKey: "people-org-dept-parent", labelFallback: "Parent department", type: "select", value: dept ? dept.parent_id : "", options: [{ value: "", label: t("people-org-no-parent-dept", "No parent department") }].concat(data.departments.filter(function (entry) { return !dept || String(entry.id) !== String(dept.id); }).map(function (entry) { return { value: entry.id, label: entry.name }; })) },
                { name: "head_id", labelKey: "people-org-dept-head", labelFallback: "Head", type: "select", value: dept ? dept.head_id : "", options: [{ value: "", label: t("people-org-no-head", "No head") }].concat(data.people.map(function (p) { return { value: p.id, label: personOptionLabel(p) }; })) },
            ],
            onSubmit: async function (values) {
                if (!values.name) throw new Error(t("people-org-name-required", "Name is required."));
                const payload = { name: values.name, code: values.code || null, description: values.description || null, parent_id: values.parent_id || null, head_id: values.head_id || null };
                if (dept) await apiFetch("/api/people/departments/" + encodeURIComponent(dept.id), { method: "PUT", body: JSON.stringify(payload) });
                else await apiFetch("/api/people/departments", { method: "POST", body: JSON.stringify(payload) });
                setOrgStatus(t("people-org-saved", "Saved."));
                await loadOrganization();
            },
        });
    }

    function openSkillForm(skill) {
        return openForm({
            titleKey: skill ? "people-org-edit-skill" : "people-org-add-skill",
            titleFallback: skill ? "Edit skill" : "Add skill",
            fields: [
                { name: "name", labelKey: "people-org-skill-name", labelFallback: "Skill name", type: "text", value: skill ? skill.name : "", required: true },
                { name: "category", labelKey: "people-org-skill-category", labelFallback: "Category", type: "text", value: skill ? skill.category : "" },
                { name: "description", labelKey: "people-org-skill-desc", labelFallback: "Description", type: "textarea", value: skill ? skill.description : "" },
            ],
            onSubmit: async function (values) {
                if (!values.name) throw new Error(t("people-org-name-required", "Name is required."));
                const payload = { name: values.name, category: values.category || null, description: values.description || null };
                if (skill) await apiFetch("/api/people/skills/" + encodeURIComponent(skill.id), { method: "PUT", body: JSON.stringify(payload) });
                else await apiFetch("/api/people/skills", { method: "POST", body: JSON.stringify(payload) });
                setOrgStatus(t("people-org-saved", "Saved."));
                await loadOrganization();
            },
        });
    }

    function chartEntryForNode(entryId) {
        const data = orgState();
        function find(nodes) {
            for (const node of nodes || []) {
                if (String(node.entry_id || "") === String(entryId)) return node;
                const found = find(node.reports || []);
                if (found) return found;
            }
            return null;
        }
        return find(data.chart);
    }

    function openChartForm(entryId, personId) {
        const data = orgState();
        const node = entryId ? chartEntryForNode(entryId) : null;
        const person = node ? node.person : (personId ? findPerson(personId) : null);
        const selectedPerson = person ? person.id : "";
        return openForm({
            titleKey: node ? "people-org-edit-chart" : "people-org-add-entry",
            titleFallback: node ? "Edit org chart entry" : "Add org chart entry",
            fields: [
                { name: "person_id", labelKey: "people-org-chart-person", labelFallback: "Person", type: "select", value: selectedPerson, required: true, options: [{ value: "", label: t("people-org-none", "Select…") }].concat(data.people.map(function (p) { return { value: p.id, label: personOptionLabel(p) }; })) },
                { name: "reports_to_id", labelKey: "people-org-chart-reports-to", labelFallback: "Reports to", type: "select", value: node ? node.reports_to_id || "" : "", options: [{ value: "", label: t("people-org-no-manager", "Top level") }].concat(data.people.filter(function (p) { return String(p.id) !== String(selectedPerson); }).map(function (p) { return { value: p.id, label: personOptionLabel(p) }; })) },
                { name: "position_title", labelKey: "people-org-chart-title-field", labelFallback: "Position title", type: "text", value: node ? node.position_title : (person && (person.job_title || person.title)) || "" },
                { name: "position_level", labelKey: "people-org-chart-level", labelFallback: "Level", type: "number", min: 1, value: node ? node.position_level : 1 },
                { name: "position_order", labelKey: "people-org-chart-order", labelFallback: "Order", type: "number", min: 0, value: node ? node.position_order || 0 : 0 },
            ],
            onSubmit: async function (values) {
                if (!values.person_id) throw new Error(t("people-org-person-required", "Choose a person."));
                const payload = {
                    person_id: values.person_id,
                    reports_to_id: values.reports_to_id || null,
                    position_title: values.position_title || null,
                    position_level: values.position_level == null ? 1 : values.position_level,
                    position_order: values.position_order == null ? 0 : values.position_order,
                };
                if (entryId) await apiFetch("/api/people/org-chart/" + encodeURIComponent(entryId), { method: "PUT", body: JSON.stringify(payload) });
                else await apiFetch("/api/people/org-chart", { method: "POST", body: JSON.stringify(payload) });
                setOrgStatus(t("people-org-saved", "Saved."));
                await loadOrganization();
            },
        });
    }

    function openMemberForm(teamId) {
        const data = orgState();
        return openForm({
            titleKey: "people-org-add-member",
            titleFallback: "Add member",
            fields: [
                { name: "person_id", labelKey: "people-org-chart-person", labelFallback: "Person", type: "select", value: "", required: true, options: [{ value: "", label: t("people-org-none", "Select…") }].concat(data.people.map(function (p) { return { value: p.id, label: personOptionLabel(p) }; })) },
                { name: "role", labelKey: "people-org-member-role", labelFallback: "Role", type: "text", value: "" },
                { name: "is_primary", labelKey: "people-org-member-primary", labelFallback: "Primary team", type: "checkbox", value: false },
            ],
            errorKey: "people-org-member-failed",
            errorFallback: "Could not update membership ({reason}).",
            onSubmit: async function (values) {
                if (!values.person_id) throw new Error(t("people-org-person-required", "Choose a person."));
                await apiFetch("/api/people/teams/" + encodeURIComponent(teamId) + "/members", {
                    method: "POST",
                    body: JSON.stringify({ person_id: values.person_id, role: values.role || null, is_primary: !!values.is_primary }),
                });
                setOrgStatus(t("people-org-member-added", "Member added."));
                await loadOrganization();
            },
        });
    }

    function openSkillLinkForm(skillId) {
        const data = orgState();
        const skill = skillId ? data.skills.find(function (item) { return String(item.id) === String(skillId); }) : null;
        return openForm({
            titleKey: "people-org-link-skill",
            titleFallback: "Assign skill",
            fields: [
                { name: "person_id", labelKey: "people-org-chart-person", labelFallback: "Person", type: "select", value: "", required: true, options: [{ value: "", label: t("people-org-none", "Select…") }].concat(data.people.map(function (p) { return { value: p.id, label: personOptionLabel(p) }; })) },
                { name: "skill_id", labelKey: "people-org-skill", labelFallback: "Skill", type: "select", value: skill ? skill.id : "", required: true, options: [{ value: "", label: t("people-org-none", "Select…") }].concat(data.skills.map(function (item) { return { value: item.id, label: item.name }; })) },
                { name: "proficiency_level", labelKey: "people-org-proficiency", labelFallback: "Proficiency", type: "number", min: 1, value: 3 },
            ],
            errorKey: "people-org-skill-link-failed",
            errorFallback: "Could not update skills ({reason}).",
            onSubmit: async function (values) {
                if (!values.person_id || !values.skill_id) throw new Error(t("people-org-skill-required", "Choose a person and a skill."));
                await apiFetch("/api/people/" + encodeURIComponent(values.person_id) + "/skills", {
                    method: "POST",
                    body: JSON.stringify({ skill_id: values.skill_id, proficiency_level: values.proficiency_level == null ? 3 : values.proficiency_level }),
                });
                setOrgStatus(t("people-org-skill-linked", "Skill assigned."));
                await loadOrganization();
            },
        });
    }

    function confirmAction(message) {
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            return new Promise(function (resolve) {
                try { window.GBModal.confirm(message, t("admin-confirm", "Confirm"), function () { resolve(true); }, function () { resolve(false); }); }
                catch (error) { resolve(false); }
            });
        }
        return Promise.resolve(typeof window.confirm === "function" ? window.confirm(message) : false);
    }

    async function handleDelete(action, id, messageKey, messageFallback, url) {
        if (!id) return;
        const confirmed = await confirmAction(t(messageKey, messageFallback));
        if (!confirmed) return;
        try {
            await apiFetch(url, { method: "DELETE" });
            setOrgStatus(t("people-org-deleted", "Deleted."));
            await loadOrganization();
        } catch (error) {
            setOrgStatus(t("people-org-delete-failed", "Could not delete ({reason}).", { reason: error && error.message ? error.message : String(error) }));
        }
    }

    async function onAction(event) {
        const target = event.target.closest && event.target.closest("[data-org-action]");
        if (!target) return;
        const action = target.getAttribute("data-org-action");
        if (action !== "retry" && !scope.state.canManagePeople) return;
        const id = target.getAttribute("data-id") || "";
        const data = orgState();
        if (action === "team") openTeamForm(null);
        else if (action === "edit-team") openTeamForm(data.teams.find(function (item) { return String(item.id) === String(id); }));
        else if (action === "delete-team") await handleDelete(action, id, "people-org-delete-confirm", "Delete this team?", "/api/people/teams/" + encodeURIComponent(id));
        else if (action === "add-member") openMemberForm(target.getAttribute("data-team-id"));
        else if (action === "remove-member") {
            const teamId = target.getAttribute("data-team-id");
            const personId = target.getAttribute("data-person-id");
            if (!teamId || !personId) return;
            try {
                await apiFetch("/api/people/teams/" + encodeURIComponent(teamId) + "/members/" + encodeURIComponent(personId), { method: "DELETE" });
                setOrgStatus(t("people-org-member-removed", "Member removed."));
                await loadOrganization();
            } catch (error) {
                setOrgStatus(t("people-org-member-failed", "Could not update membership ({reason}).", { reason: error && error.message ? error.message : String(error) }));
            }
        } else if (action === "department") openDepartmentForm(null);
        else if (action === "edit-department") openDepartmentForm(data.departments.find(function (item) { return String(item.id) === String(id); }));
        else if (action === "delete-department") await handleDelete(action, id, "people-org-delete-confirm", "Delete this department?", "/api/people/departments/" + encodeURIComponent(id));
        else if (action === "skill") openSkillForm(null);
        else if (action === "edit-skill") openSkillForm(data.skills.find(function (item) { return String(item.id) === String(id); }));
        else if (action === "delete-skill") await handleDelete(action, id, "people-org-delete-confirm", "Delete this skill?", "/api/people/skills/" + encodeURIComponent(id));
        else if (action === "link") openSkillLinkForm(null);
        else if (action === "link-skill-for") openSkillLinkForm(id);
        else if (action === "unlink-skill") {
            const personId = target.getAttribute("data-person-id");
            const skillId = target.getAttribute("data-skill-id");
            try {
                await apiFetch("/api/people/" + encodeURIComponent(personId) + "/skills/" + encodeURIComponent(skillId), { method: "DELETE" });
                setOrgStatus(t("people-org-skill-unlinked", "Skill removed."));
                await loadOrganization();
            } catch (error) {
                setOrgStatus(t("people-org-skill-link-failed", "Could not update skills ({reason}).", { reason: error && error.message ? error.message : String(error) }));
            }
        } else if (action === "chart") openChartForm(null, null);
        else if (action === "assign-chart") openChartForm(null, target.getAttribute("data-person-id"));
        else if (action === "edit-chart") openChartForm(id, null);
        else if (action === "delete-chart") await handleDelete(action, id, "people-org-delete-confirm", "Remove this org chart entry?", "/api/people/org-chart/" + encodeURIComponent(id));
        else if (action === "retry") await loadOrganization();
    }

    function init() {
        const tab = document.getElementById("groups-tab");
        if (tab && !tab.dataset.orgFormBound) {
            tab.dataset.orgFormBound = "1";
            tab.addEventListener("click", onAction);
        }
    }

    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
    else init();
})();
