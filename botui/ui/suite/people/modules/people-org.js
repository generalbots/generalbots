"use strict";

/* People — manage teams, departments, skills and the organization chart.
 * All labels come from gbT catalogs; schema fields mirror the /api/people
 * contracts and every write reloads the branch-scoped view. */
(function () {
    const scope = window.__peopleScope;
    if (!scope) return;
    const state = scope.state;
    const apiFetch = scope.apiFetch;
    const escapeHtml = scope.escapeHtml || function (value) {
        return String(value == null ? "" : value)
            .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
    };

    function t(key, fallback, params) {
        if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
        let text = String(fallback == null ? "" : fallback);
        Object.keys(params || {}).forEach(function (name) {
            const escapedName = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
            text = text.replace(new RegExp("\\{\\s*\\$?" + escapedName + "\\s*\\}", "g"), String(params[name]));
        });
        return text;
    }

    function orgState() {
        state.org = state.org || {
            teams: [], departments: [], skills: [], people: [], chart: [],
            links: [], teamDetails: {}, loaded: false,
        };
        return state.org;
    }

    function personName(person) {
        if (!person) return "";
        return [person.first_name || person.firstName, person.last_name || person.lastName]
            .filter(Boolean).join(" ").trim() || person.email || String(person.id || "");
    }

    function personOptionLabel(person) {
        const name = personName(person);
        return person.job_title || person.title ? name + " · " + (person.job_title || person.title) : name;
    }

    function setOrgStatus(message) {
        const node = document.getElementById("org-status");
        if (node) node.textContent = message || "";
        if (!node && message && window.GBToasts) window.GBToasts.show("People", message, "info");
    }

    function injectWorkspace() {
        const tab = document.getElementById("groups-tab");
        if (!tab || tab.dataset.orgReady) return;
        tab.dataset.orgReady = "1";
        tab.innerHTML =
            '<div class="org-toolbar">' +
              '<div class="org-toolbar-actions">' +
                '<button type="button" class="btn btn-primary" data-org-action="team">' + escapeHtml(t("people-org-add-team", "Add team")) + "</button>" +
                '<button type="button" class="btn btn-secondary" data-org-action="department">' + escapeHtml(t("people-org-add-department", "Add department")) + "</button>" +
                '<button type="button" class="btn btn-secondary" data-org-action="skill">' + escapeHtml(t("people-org-add-skill", "Add skill")) + "</button>" +
                '<button type="button" class="btn btn-secondary" data-org-action="chart">' + escapeHtml(t("people-org-add-entry", "Add org chart entry")) + "</button>" +
                '<button type="button" class="btn btn-secondary" data-org-action="link">' + escapeHtml(t("people-org-link-skill", "Assign skill")) + "</button>" +
              "</div>" +
              '<p class="people-status" id="people-org-access" role="status" aria-live="polite" hidden></p>' +
              '<p class="people-status" id="org-status" role="status" aria-live="polite"></p>' +
            "</div>" +
            '<section class="org-section" aria-labelledby="org-teams-title">' +
              '<h2 id="org-teams-title">' + escapeHtml(t("people-org-teams-title", "Teams")) + "</h2>" +
              '<div class="groups-grid" id="people-teams-list" role="region" aria-label="' + escapeHtml(t("people-org-teams-title", "Teams")) + '"></div>' +
            "</section>" +
            '<section class="org-section" aria-labelledby="org-departments-title">' +
              '<h2 id="org-departments-title">' + escapeHtml(t("people-org-departments-title", "Departments")) + "</h2>" +
              '<div class="org-list" id="departments-list" role="region" aria-label="' + escapeHtml(t("people-org-departments-title", "Departments")) + '"></div>' +
            "</section>" +
            '<section class="org-section" aria-labelledby="org-skills-title">' +
              '<h2 id="org-skills-title">' + escapeHtml(t("people-org-skills-title", "Skills")) + "</h2>" +
              '<div class="org-list" id="skills-list" role="region" aria-label="' + escapeHtml(t("people-org-skills-title", "Skills")) + '"></div>' +
            "</section>" +
            '<section class="org-section" aria-labelledby="org-chart-title">' +
              '<h2 id="org-chart-title">' + escapeHtml(t("people-org-chart-title", "Org chart")) + "</h2>" +
              '<div id="org-chart-tree" role="region" aria-label="' + escapeHtml(t("people-org-chart-title", "Org chart")) + '"></div>' +
            "</section>";
        scope.syncPeopleAccess();
    }

    function injectImportSample() {
        const actions = document.querySelector("#people-filters .form-actions");
        if (!actions || actions.querySelector("[data-people-import-sample]")) return;
        const link = document.createElement("a");
        link.className = "btn btn-secondary";
        link.href = "/api/people/import-sample.csv";
        link.download = "people-import-sample.csv";
        link.setAttribute("data-people-import-sample", "1");
        link.textContent = t("people-import-sample", "Download sample CSV");
        actions.appendChild(link);
    }

    function findPerson(id) {
        return orgState().people.find(function (person) { return String(person.id) === String(id); });
    }

    function findName(list, id) {
        const item = (list || []).find(function (entry) { return String(entry.id) === String(id); });
        return item ? item.name : "";
    }

    function loadErrorHtml(status) {
        return '<div class="empty-state" role="alert"><p>' +
            escapeHtml(t(...scope.loadMessage(status, "people-org-load-error", "Could not load organization data"))) +
            '</p><button type="button" class="btn btn-secondary" data-org-action="retry">' +
            escapeHtml(t("people-activity-retry", "Retry")) + "</button></div>";
    }

    function renderTeams() {
        const host = document.getElementById("people-teams-list");
        if (!host) return;
        const data = orgState();
        if (!data.teams.length) {
            host.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><p>' + escapeHtml(t("people-org-empty-teams", "No teams yet")) + "</p></div>";
            return;
        }
        host.innerHTML = data.teams.map(function (team) {
            const detail = data.teamDetails[team.id];
            if (!detail || !Array.isArray(detail.members)) {
                return '<div class="org-card"><h3>' + escapeHtml(team.name || "") + "</h3>" + loadErrorHtml(detail?.failureStatus) + "</div>";
            }
            const leader = detail.leader || findPerson(team.leader_id);
            const members = (detail.members || []).map(function (member) {
                const isLead = team.leader_id && String(team.leader_id) === String(member.id);
                return '<li><span>' + escapeHtml(personName(member)) +
                    (isLead ? ' <span class="org-badge">' + escapeHtml(t("people-org-leader-badge", "Lead")) + "</span>" : "") +
                    '</span><span class="org-member-actions">' +
                    (isLead ? "" : '<button type="button" class="btn btn-secondary" data-org-action="remove-member" data-team-id="' + escapeHtml(team.id) + '" data-person-id="' + escapeHtml(member.id) + '">' + escapeHtml(t("people-org-remove-member", "Remove")) + "</button>") +
                    "</span></li>";
            }).join("");
            return '<div class="org-card" data-team-id="' + escapeHtml(team.id) + '">' +
                '<div class="org-card-head"><div><div class="org-card-name">' + escapeHtml(team.name || "") + "</div>" +
                '<div class="org-card-meta">' + escapeHtml(leader ? t("people-org-team-leader", "Leader") + ": " + personName(leader) : t("people-org-no-leader", "No leader")) + "</div></div>" +
                '<span class="org-badge">' + escapeHtml(t("people-org-members", "Members") + ": " + (detail.members || []).length) + "</span></div>" +
                (team.description ? '<p class="org-card-desc">' + escapeHtml(team.description) + "</p>" : "") +
                (members ? '<ul class="org-member-list">' + members + "</ul>" : "") +
                '<div class="org-card-actions">' +
                  '<button type="button" class="btn btn-secondary" data-org-action="edit-team" data-id="' + escapeHtml(team.id) + '">' + escapeHtml(t("action-edit", "Edit")) + "</button>" +
                  '<button type="button" class="btn btn-secondary" data-org-action="add-member" data-team-id="' + escapeHtml(team.id) + '">' + escapeHtml(t("people-org-add-member", "Add member")) + "</button>" +
                  '<button type="button" class="btn btn-secondary" data-org-action="delete-team" data-id="' + escapeHtml(team.id) + '">' + escapeHtml(t("action-delete", "Delete")) + "</button>" +
                "</div></div>";
        }).join("");
    }

    function renderDepartments() {
        const host = document.getElementById("departments-list");
        if (!host) return;
        const data = orgState();
        if (!data.departments.length) {
            host.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><p>' + escapeHtml(t("people-org-empty-departments", "No departments yet")) + "</p></div>";
            return;
        }
        host.innerHTML = data.departments.map(function (dept) {
            const head = findPerson(dept.head_id);
            return '<div class="org-card" data-department-id="' + escapeHtml(dept.id) + '">' +
                '<div class="org-card-head"><div class="org-card-name">' + escapeHtml(dept.name || "") + "</div>" +
                (dept.code ? '<span class="org-badge">' + escapeHtml(dept.code) + "</span>" : "") + "</div>" +
                '<div class="org-card-meta">' + escapeHtml(head ? t("people-org-dept-head", "Head") + ": " + personName(head) : t("people-org-no-head", "No head")) +
                "</div>" +
                (dept.description ? '<p class="org-card-desc">' + escapeHtml(dept.description) + "</p>" : "") +
                '<div class="org-card-actions">' +
                  '<button type="button" class="btn btn-secondary" data-org-action="edit-department" data-id="' + escapeHtml(dept.id) + '">' + escapeHtml(t("action-edit", "Edit")) + "</button>" +
                  '<button type="button" class="btn btn-secondary" data-org-action="delete-department" data-id="' + escapeHtml(dept.id) + '">' + escapeHtml(t("action-delete", "Delete")) + "</button>" +
                "</div></div>";
        }).join("");
    }

    function renderSkills() {
        const host = document.getElementById("skills-list");
        if (!host) return;
        const data = orgState();
        if (!data.skills.length) {
            host.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><p>' + escapeHtml(t("people-org-empty-skills", "No skills yet")) + "</p></div>";
            return;
        }
        host.innerHTML = data.skills.map(function (skill) {
            const links = (data.links || []).filter(function (link) { return String(link.skill_id) === String(skill.id); });
            const linked = links.map(function (link) {
                const person = findPerson(link.person_id);
                return '<li><span>' + escapeHtml(personName(person)) + "</span>" +
                    '<button type="button" class="btn btn-secondary" data-org-action="unlink-skill" data-person-id="' + escapeHtml(link.person_id) + '" data-skill-id="' + escapeHtml(skill.id) + '">' + escapeHtml(t("people-org-unlink", "Remove skill")) + "</button></li>";
            }).join("");
            return '<div class="org-card" data-skill-id="' + escapeHtml(skill.id) + '">' +
                '<div class="org-card-head"><div class="org-card-name">' + escapeHtml(skill.name || "") + "</div>" +
                (skill.category ? '<span class="org-badge">' + escapeHtml(skill.category) + "</span>" : "") + "</div>" +
                (skill.description ? '<p class="org-card-desc">' + escapeHtml(skill.description) + "</p>" : "") +
                (linked ? '<ul class="org-member-list">' + linked + "</ul>" : "") +
                '<div class="org-card-actions">' +
                  '<button type="button" class="btn btn-secondary" data-org-action="edit-skill" data-id="' + escapeHtml(skill.id) + '">' + escapeHtml(t("action-edit", "Edit")) + "</button>" +
                  '<button type="button" class="btn btn-secondary" data-org-action="link-skill-for" data-id="' + escapeHtml(skill.id) + '">' + escapeHtml(t("people-org-link-skill", "Assign skill")) + "</button>" +
                  '<button type="button" class="btn btn-secondary" data-org-action="delete-skill" data-id="' + escapeHtml(skill.id) + '">' + escapeHtml(t("action-delete", "Delete")) + "</button>" +
                "</div></div>";
        }).join("");
    }

    function chartNodesHtml(nodes, depth) {
        return '<ul class="org-chart-list' + (depth ? " org-chart-children" : "") + '">' + (nodes || []).map(function (node) {
            const person = node.person || {};
            const actions = '<div class="org-card-actions">' +
                (node.entry_id
                    ? '<button type="button" class="btn btn-secondary" data-org-action="edit-chart" data-id="' + escapeHtml(node.entry_id) + '">' + escapeHtml(t("action-edit", "Edit")) + "</button>" +
                      '<button type="button" class="btn btn-secondary" data-org-action="delete-chart" data-id="' + escapeHtml(node.entry_id) + '">' + escapeHtml(t("action-delete", "Delete")) + "</button>"
                    : '<button type="button" class="btn btn-secondary" data-org-action="assign-chart" data-person-id="' + escapeHtml(person.id) + '">' + escapeHtml(t("people-org-add-entry", "Add org chart entry")) + "</button>") +
                "</div>";
            return '<li class="org-chart-node"><div class="org-chart-card" data-chart-entry="' + escapeHtml(node.entry_id || "") + '" data-person-id="' + escapeHtml(person.id || "") + '">' +
                '<div><div class="org-card-name">' + escapeHtml(personName(person)) + "</div>" +
                '<div class="org-card-meta">' + escapeHtml(node.position_title || person.job_title || "") +
                (node.reports_to_id ? " · " + escapeHtml(t("people-org-reports-to-label", "Reports to {name}", { name: findName(orgState().people.map(function (p) { return { id: p.id, name: personName(p) }; }), node.reports_to_id) })) : "") +
                "</div></div>" + actions + "</div>" +
                ((node.reports || []).length ? chartNodesHtml(node.reports, depth + 1) : "") + "</li>";
        }).join("") + "</ul>";
    }

    function renderChart() {
        const host = document.getElementById("org-chart-tree");
        if (!host) return;
        const data = orgState();
        if (!data.chart.length) {
            host.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><p>' + escapeHtml(t("people-org-empty-chart", "No org chart entries yet")) + "</p></div>";
            return;
        }
        host.innerHTML = chartNodesHtml(data.chart, 0);
    }

    function renderAll() {
        renderTeams();
        renderDepartments();
        renderSkills();
        renderChart();
        scope.syncPeopleAccess();
    }

    let loadRevision = 0;
    async function loadOrganization() {
        const revision = ++loadRevision;
        injectWorkspace();
        const host = document.getElementById("people-teams-list");
        if (host && !orgState().loaded) {
            host.innerHTML = '<div class="empty-state" role="status" aria-live="polite"><p>' + escapeHtml(t("people-org-loading", "Loading organization…")) + "</p></div>";
        }
        try {
            const results = await Promise.all([
                apiFetch("/api/people/teams"),
                apiFetch("/api/people/departments"),
                apiFetch("/api/people/skills"),
                apiFetch("/api/people?limit=500"),
                apiFetch("/api/people/org-chart"),
                apiFetch("/api/people/skill-links"),
            ]);
            if (!results.every(Array.isArray)) throw new TypeError("Invalid organization response");
            const [teams, departments, skills, people, chart, links] = results;
            const teamDetails = Object.create(null);
            await Promise.all(teams.map(async function (team) {
                try {
                    teamDetails[team.id] = await apiFetch("/api/people/teams/" + encodeURIComponent(team.id));
                } catch (error) {
                    teamDetails[team.id] = { failureStatus: error?.status };
                }
            }));
            if (revision !== loadRevision) return;
            Object.assign(orgState(), { teams, departments, skills, people, chart, links, teamDetails, loaded: true });
            renderAll();
        } catch (error) {
            if (revision !== loadRevision) return;
            state.org = null;
            for (const id of ["departments-list", "skills-list", "org-chart-tree"]) {
                const section = document.getElementById(id);
                if (section) section.innerHTML = "";
            }
            if (host) host.innerHTML = loadErrorHtml(error?.status);
        }
    }

    function init() {
        injectWorkspace();
        injectImportSample();
    }

    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
    else init();

    Object.assign(scope, {
        loadOrganization: loadOrganization,
        renderOrganization: renderAll,
        _peopleOrg: {
            t: t,
            escapeHtml: escapeHtml,
            orgState: orgState,
            personName: personName,
            personOptionLabel: personOptionLabel,
            findPerson: findPerson,
            setOrgStatus: setOrgStatus,
            loadOrganization: loadOrganization,
            renderAll: renderAll,
        },
    });
})();
