(function () {
        function peopleT(key, fallback, params) {
            return window.gbT ? window.gbT(key, fallback, params) : fallback;
        }

        const scope = window.__peopleScope;
        const state = scope.state;
        const loadContacts = scope.loadContacts;
        const renderContacts = scope.renderContacts;
        const applyFilters = scope.applyFilters;
        const applyLetter = scope.applyLetter;
        const escapeHtml = scope.escapeHtml;
        const openDeepLinkedContact = scope.openDeepLinkedContact;

        function init() {
            bindAdvancedSearch();
            bindSearch();
            bindDirectoryKeyboard();
            bindContactsKeyboard();
            bindShortcuts();
            loadContacts();
            const params = window.__gbAppParams__ || {};
            if (params.person_id) {
                openDeepLinkedContact(params.person_id);
            }
        }

        function bindAdvancedSearch() {
            const form = document.querySelector(".adv-search-form");
            const runBtn = document.getElementById("adv-search-run");
            if (runBtn) {
                runBtn.addEventListener("click", () => {
                    state.filters.name = (document.getElementById("adv-search-name") || {}).value || "";
                    state.filters.email = (document.getElementById("adv-search-email") || {}).value || "";
                    state.filters.company = (document.getElementById("adv-search-company") || {}).value || "";
                    state.filters.title = (document.getElementById("adv-search-title") || {}).value || "";
                    state.filters.tags = (document.getElementById("adv-search-tags") || {}).value || "";
                    state.filters.source = (document.getElementById("adv-search-source") || {}).value || "";
                    loadContacts();
                });
            }
            if (form) {
                form.addEventListener("reset", () => {
                    state.filters.name = "";
                    state.filters.email = "";
                    state.filters.company = "";
                    state.filters.title = "";
                    state.filters.tags = "";
                    state.filters.source = "";
                    window.setTimeout(loadContacts, 0);
                });
            }
            const exportBtn = document.getElementById("adv-search-export-csv");
            if (exportBtn) exportBtn.addEventListener("click", (event) => window.exportCsv(event.currentTarget));
            const exportPackBtn = document.getElementById("adv-search-export-pack");
            if (exportPackBtn) exportPackBtn.addEventListener("click", (event) => window.exportPack(event.currentTarget));
            const importBtn = document.getElementById("adv-search-import-csv");
            const importInput = document.getElementById("adv-search-import-input");
            if (importBtn && importInput) {
                importBtn.addEventListener("click", () => importInput.click());
                importInput.addEventListener("change", function (event) { window.importCsv(event); });
            }

        }

        function bindSearch() {
            var input = document.getElementById("people-search");
            if (input) {
                input.addEventListener("input", function () {
                    state.filters.name = (input.value || "").toLowerCase();
                    renderContacts(applyLetter(applyFilters(state.contacts)));
                    if (state.directory) renderDirectory(state.directory);
                });
            }
        }

        async function apiGetPeople(path) {
            var resp = await fetch("/api/people" + path, {
                headers: scope.authHeaders({ "Content-Type": "application/json" }),
            });
            if (!resp.ok) throw Object.assign(new Error("HTTP " + resp.status), { status: resp.status });
            var ct = resp.headers.get("content-type") || "";
            return ct.includes("application/json") ? await resp.json() : null;
        }

        function showTab(tab, btn) {
            document.querySelectorAll(".tab-btn").forEach(function (b) {
                b.classList.remove("active");
                b.setAttribute("aria-selected", "false");
            });
            document.querySelectorAll(".tab-content").forEach(function (c) {
                c.classList.remove("active");
            });
            var content = document.getElementById(tab + "-tab");
            if (content) content.classList.add("active");
            if (btn) {
                btn.classList.add("active");
                btn.setAttribute("aria-selected", "true");
            }
            if (tab === "contacts") {
                loadContacts();
            } else if (tab === "groups") {
                if (typeof scope.loadOrganization === "function") scope.loadOrganization();
                else loadGroups();
            } else if (tab === "directory") {
                loadDirectory();
            } else if (tab === "recent") {
                loadRecent();
            } else if (tab === "activity") {
                if (typeof scope.loadActivity === "function") scope.loadActivity();
            }
        }

        function filterByLetter(letter, btn) {
            document.querySelectorAll(".alpha-btn").forEach(function (b) {
                b.classList.remove("active");
                b.setAttribute("aria-pressed", "false");
            });
            if (btn) {
                btn.classList.add("active");
                btn.setAttribute("aria-pressed", "true");
            }
            state.activeLetter = letter;
            renderContacts(applyLetter(applyFilters(state.contacts)));
        }

        // #3388 — the list is a set of real buttons, so Enter/Space open the
        // profile without a mouse. Focus returns to the list on Back.
        function openContact(id) {
            if (id && scope.showContact) scope.showContact(id);
        }

        function bindContactsKeyboard() {
            var list = document.getElementById("contacts-list");
            if (!list) return;
            list.addEventListener("click", function (event) {
                var button = event.target.closest("[data-open-contact]");
                if (button) openContact(button.getAttribute("data-open-contact"));
            });
        }

        function isTypingTarget(target) {
            if (!target) return false;
            var tag = String(target.tagName || "").toLowerCase();
            return tag === "input" || tag === "textarea" || tag === "select" || !!target.isContentEditable;
        }

        function focusSearch() {
            var input = document.getElementById("people-search");
            if (!input) return;
            input.focus();
            if (input.select) input.select();
        }

        function clearSearch() {
            var input = document.getElementById("people-search");
            if (input) input.value = "";
            Object.keys(state.filters || {}).forEach(function (key) {
                state.filters[key] = "";
            });
            ["adv-search-name", "adv-search-email", "adv-search-company",
                "adv-search-title", "adv-search-tags", "adv-search-source"].forEach(function (id) {
                var node = document.getElementById(id);
                if (node) node.value = "";
            });
            state.activeLetter = "all";
            document.querySelectorAll(".alpha-btn").forEach(function (button) {
                var isAll = (button.textContent || "").trim().toLowerCase() === "all";
                button.classList.toggle("active", isAll);
                button.setAttribute("aria-pressed", isAll ? "true" : "false");
            });
            loadContacts();
        }

        function bindShortcuts() {
            document.addEventListener("keydown", function (event) {
                if (event.key === "/" && !isTypingTarget(event.target)) {
                    event.preventDefault();
                    focusSearch();
                    return;
                }
                if (event.key !== "Escape") return;
                if (document.querySelector("dialog[open]")) return;
                var panel = document.getElementById("contact-panel");
                if (panel && panel.classList.contains("open")) {
                    event.preventDefault();
                    scope.closeContactPanel();
                    var selected = state.lastContactId &&
                        document.querySelector('[data-open-contact="' + state.lastContactId + '"]');
                    if (selected) selected.focus();
                    return;
                }
                if (document.activeElement === document.getElementById("people-search")) {
                    event.preventDefault();
                    clearSearch();
                }
            });
        }

        async function loadGroups() {
            var el = document.getElementById("groups-list");
            if (!el) return;
            try {
                var teams = await apiGetPeople("/teams");
                teams = Array.isArray(teams) ? teams : [];
                if (!teams.length) {
                    el.innerHTML = '<div class="empty-state"><p>No groups yet</p></div>';
                    return;
                }
                el.innerHTML = teams.map(function (t) {
                    var color = /^#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(String(t.color || ""))
                        ? t.color
                        : "var(--id-accent)";
                    return '<div class="group-card" style="border-left:4px solid ' + color + '">' +
                        '<div class="group-name">' + escapeHtml(t.name || "") + "</div>" +
                        '<div class="group-desc">' + escapeHtml(t.description || "") + "</div>" +
                        "</div>";
                }).join("");
            } catch (e) {
                el.innerHTML = '<div class="empty-state"><p>Unable to load groups</p></div>';
            }
        }

        function directoryMatches(person, query) {
            if (!query) return true;
            var text = [
                person.first_name, person.last_name, person.firstName,
                person.lastName, person.email, person.job_title, person.department,
            ].filter(Boolean).join(" ").toLowerCase();
            return text.indexOf(query) !== -1;
        }

        function renderDirectory(people) {
            var el = document.getElementById("directory-tree");
            if (!el) return;
            var query = (document.getElementById("people-search") || {}).value || "";
            query = query.trim().toLowerCase();
            var items = people.filter(function (person) {
                return directoryMatches(person, query);
            });
            if (!items.length) {
                el.innerHTML = '<div class="empty-state"><p>' +
                    (people.length ? peopleT("people-no-match", "No people match your search") : peopleT("people-no-directory", "No directory entries")) +
                    "</p></div>";
                return;
            }
            el.innerHTML = items.map(function (p) {
                var name = ((p.first_name || p.firstName || "") + " " + (p.last_name || p.lastName || "")).trim();
                var id = p.id || p.contact_id || "";
                var meta = [p.job_title || p.title || "", p.department || "",
                    p.sharedEmail ? p.phone || p.mobile : ""].filter(Boolean).join(" • ");
                var shared = p.sharedEmail
                    ? '<span class="shared-address-badge">' + escapeHtml(peopleT("people-shared-address", "Shared email address")) + '</span>'
                    : "";
                return '<div class="directory-item" role="option" tabindex="0" data-person-id="' +
                    escapeHtml(String(id)) + '">' +
                    '<div class="directory-name">' + escapeHtml(name) + "</div>" +
                    '<div class="directory-meta">' + escapeHtml(meta) + "</div>" + shared +
                    '<button type="button" class="icon-btn small directory-chat" data-person-id="' +
                    escapeHtml(String(id)) + '" title="' + peopleT("people-chat", "Chat") + '">' + peopleT("people-chat", "Chat") + "</button>" +
                    "</div>";
            }).join("");
        }

        async function loadDirectory() {
            var el = document.getElementById("directory-tree");
            if (!el) return;
            el.innerHTML = '<div class="empty-state"><p>' + peopleT("people-loading-directory", "Loading directory…") + "</p></div>";
            try {
                var people = await apiGetPeople("/directory?limit=500");
                people = scope.directoryRows(people);
                if (scope.normalizeContact) people = people.map(scope.normalizeContact);
                // The Directory tab follows the same one-row-per-person rule
                // as the Contacts list (#3388).
                var deduped = typeof scope.dedupeContacts === "function"
                    ? scope.dedupeContacts(people)
                    : { items: people, index: new Map() };
                state.secondaryDirectoryAll = people.filter(Boolean);
                state.directory = deduped.items;
                state.secondaryDuplicateIndex = deduped.index;
                renderDirectory(deduped.items);
            } catch (e) {
                state.directory = null;
                state.secondaryDirectoryAll = [];
                state.secondaryDuplicateIndex = new Map();
                scope.renderContactsError(el, e, loadDirectory);
            }
        }

        function openDirectoryPerson(id) {
            if (!id) return;
            if (scope.showContact) scope.showContact(id);
        }

        function bindDirectoryKeyboard() {
            var tree = document.getElementById("directory-tree");
            if (!tree) return;
            tree.addEventListener("keydown", function (e) {
                var items = Array.prototype.slice.call(tree.querySelectorAll(".directory-item"));
                if (!items.length) return;
                var index = items.indexOf(document.activeElement);
                if (e.key === "ArrowDown") {
                    e.preventDefault();
                    items[Math.min(items.length - 1, index + 1)].focus();
                } else if (e.key === "ArrowUp") {
                    e.preventDefault();
                    items[Math.max(0, index - 1)].focus();
                } else if (e.key === "Enter" || e.key === " ") {
                    if (index >= 0) {
                        e.preventDefault();
                        openDirectoryPerson(items[index].dataset.personId);
                    }
                }
            });
            tree.addEventListener("click", function (e) {
                var chat = e.target.closest(".directory-chat");
                if (chat) {
                    e.stopPropagation();
                    if (scope.startChat) scope.startChat(chat.dataset.personId);
                    return;
                }
                var item = e.target.closest(".directory-item");
                if (item) openDirectoryPerson(item.dataset.personId);
            });
        }

        async function loadRecent() {
            var el = document.getElementById("recent-list");
            if (!el) return;
            try {
                var people = await apiGetPeople("?recent=true&limit=10");
                people = Array.isArray(people) ? people : [];
                // #4635 — normalize and retain the recent rows in the People
                // state so click/Enter can open the same contact panel as the
                // main directory instead of finding an unknown id and no-oping.
                people = people.map(function (p) {
                    return typeof scope.normalizeContact === "function" ? scope.normalizeContact(p) : p;
                });
                people.sort(function (a, b) {
                    var at = new Date(a.updatedAt || a.createdAt || 0).getTime() || 0;
                    var bt = new Date(b.updatedAt || b.createdAt || 0).getTime() || 0;
                    if (bt !== at) return bt - at;
                    return String(a.firstName || "").localeCompare(String(b.firstName || ""));
                });
                people = people.slice(0, 10);
                state.recentContacts = people;
                var tr = function (k, f) { return typeof gbT === "function" ? gbT(k, f) : f; };
                if (!people.length) {
                    el.innerHTML = '<div class="empty-state"><p>' + escapeHtml(tr('people-no-recent-contacts', 'No recent contacts')) + '</p></div>';
                    return;
                }
                el.innerHTML = people.map(function (p) {
                    var name = ((p.firstName || "") + " " + (p.lastName || "")).trim();
                    return '<div class="recent-item" role="button" tabindex="0" data-person-id="' + escapeHtml(p.id || "") + '">' +
                        '<div class="recent-name">' + escapeHtml(name) + "</div>" +
                        '<div class="recent-meta">' + escapeHtml(p.email || "") + "</div>" +
                        "</div>";
                }).join("");
                if (!el.dataset.recentBound) {
                    el.dataset.recentBound = "1";
                    el.addEventListener("click", function (e) {
                        var item = e.target.closest(".recent-item[data-person-id]");
                        if (item) openDirectoryPerson(item.dataset.personId);
                    });
                    el.addEventListener("keydown", function (e) {
                        if (e.key !== "Enter" && e.key !== " ") return;
                        var item = e.target.closest(".recent-item[data-person-id]");
                        if (!item) return;
                        e.preventDefault();
                        openDirectoryPerson(item.dataset.personId);
                    });
                }
            } catch (e) {
                var tr = function (k, f) { return typeof gbT === "function" ? gbT(k, f) : f; };
                el.innerHTML = '<div class="empty-state"><p>' + escapeHtml(tr('people-recent-unavailable', 'Unable to load recent contacts')) + '</p></div>';
            }
        }

        if (document.readyState === "loading") {
            (function(){ var __cb = init; if (document.readyState === "loading") { document.addEventListener("DOMContentLoaded", __cb); } else { __cb(); } })();
        } else {
            init();
        }

        window.showTab = showTab;
        window.filterByLetter = filterByLetter;
        Object.assign(window.__peopleScope, {
            init: init, showTab: showTab, filterByLetter: filterByLetter,
            bindAdvancedSearch: bindAdvancedSearch, bindSearch: bindSearch,
            bindContactsKeyboard: bindContactsKeyboard, bindShortcuts: bindShortcuts,
            focusSearch: focusSearch, clearSearch: clearSearch,
            loadDirectory: loadDirectory, renderDirectory: renderDirectory,
            loadGroupsFallback: loadGroups,
        });
    })();
