"use strict";

/*
 * #3218 — goal picker, part 2 of 3: the component.
 *
 * One combobox, one chip row, one popover — rendered with DOM APIs only (no
 * innerHTML for user data). The chip reuses the #3219 `.gb-related-chip`
 * classes so a linked objective looks the same here as in the Related panel.
 */
(function () {
    var api = window.GBGoalPicker;
    if (!api || typeof api.pickerModel !== "function") return;

    var t = api.t;
    var cache = api.cache;

    function el(tag, className, attrs) {
        var node = document.createElement(tag);
        if (className) node.className = className;
        Object.keys(attrs || {}).forEach(function (name) {
            node.setAttribute(name, attrs[name]);
        });
        return node;
    }

    function toast(message, kind) {
        if (window.GBToasts && typeof window.GBToasts.show === "function") {
            window.GBToasts.show(t("app-goals-name", "Goals"), message, kind || "info");
        }
    }

    function openLink(link) {
        if (window.GBLinks && typeof window.GBLinks.open === "function" && window.GBLinks.open(link)) {
            return;
        }
        if (typeof window.openDeepLink === "function") {
            window.openDeepLink("goals", { okr_id: String(link).replace("gb://goal/", "") });
        }
    }

    function openGoals() {
        if (typeof window.openDeepLink === "function") {
            window.openDeepLink("goals", {});
        } else if (window.WindowManager && typeof window.WindowManager.openDeepLink === "function") {
            window.WindowManager.openDeepLink("goals", {});
        }
    }

    function request(spec) {
        var init = { method: spec.method, headers: api.headers(false) };
        if (spec.body) {
            init.headers = api.headers(true);
            init.body = JSON.stringify(spec.body);
        }
        return fetch(spec.url, init).then(function (response) {
            if (!response.ok) throw new Error("HTTP " + response.status);
            return response.json();
        });
    }

    function status(state, message) {
        if (state.statusNode) state.statusNode.textContent = message || "";
    }

    function setGoals(state, goals) {
        state.goals = Array.isArray(goals) ? goals : [];
        render(state);
    }

    function render(state) {
        if (!state.root) return;
        var model = api.pickerModel(state);
        renderChips(state, model.chips);
        renderOptions(state, model.options, model.empty);
        if (state.input) {
            state.input.setAttribute("aria-expanded", state.open ? "true" : "false");
        }
        state.add.setAttribute("aria-expanded", String(state.open));
        if (state.popover) state.popover.hidden = !state.open;
        if (state.list) state.list.hidden = !state.open;
    }

    function renderChips(state, chips) {
        var list = state.chipList;
        if (!list) return;
        while (list.firstChild) list.removeChild(list.firstChild);
        chips.forEach(function (chip) {
            var item = el("li", "gb-goal-chip-item");
            var button = el("button", "gb-related-chip", {
                type: "button",
                "data-gb-link": chip.link,
                "data-gb-kind": "goal",
                title: chip.title
            });
            var title = el("span", "gb-related-chip-title");
            title.textContent = chip.title;
            var app = el("span", "gb-related-chip-app", { "data-i18n": "app-goals-name" });
            app.textContent = t("app-goals-name", "Goals");
            button.appendChild(title);
            button.appendChild(app);
            button.addEventListener("click", function () { openLink(chip.link); });
            var detach = el("button", "gb-goal-detach", {
                type: "button",
                "data-gb-goal-detach": chip.id,
                "data-i18n-aria-label": "goals-link-detach",
                "data-i18n-title": "goals-link-detach",
                "aria-label": t("goals-link-detach", "Unlink objective"),
                title: t("goals-link-detach", "Unlink objective")
            });
            detach.textContent = "\u00d7";
            detach.addEventListener("click", function (event) {
                event.preventDefault();
                event.stopPropagation();
                detachGoal(state, chip.id);
            });
            item.appendChild(button);
            item.appendChild(detach);
            list.appendChild(item);
        });
        list.hidden = chips.length === 0;
    }

    function renderOptions(state, options, empty) {
        var list = state.list;
        if (!list) return;
        while (list.firstChild) list.removeChild(list.firstChild);
        state.active = options.length ? 0 : -1;
        options.forEach(function (option, index) {
            var item = el("li", "gb-goal-option", {
                role: "option",
                id: state.id + "-option-" + index,
                "data-gb-goal-option": option.id,
                "aria-selected": index === state.active ? "true" : "false"
            });
            item.textContent = option.title;
            // Keep focus on the combobox when dragging, commit only on click.
            item.addEventListener("mousedown", function (event) { event.preventDefault(); });
            item.addEventListener("click", function () {
                if (!state.open || !list.contains(item)) return;
                attachGoal(state, option.id, option.title);
            });
            item.addEventListener("mousemove", function () {
                setActive(state, index, options);
            });
            list.appendChild(item);
        });
        list.scrollTop = 0;
        if (state.open && options.length) {
            state.input.setAttribute("aria-activedescendant", state.id + "-option-0");
        } else {
            state.input.removeAttribute("aria-activedescendant");
        }
        if (state.emptyNode) {
            state.emptyNode.hidden = empty === "";
            state.emptyAction.hidden = empty !== "no-goals";
            state.emptyText.textContent = empty === "no-match"
                ? t("goals-link-empty-search", "No objective matches that search.")
                : t("goals-link-empty", "No objectives yet.");
            state.emptyText.setAttribute("data-i18n", empty === "no-match"
                ? "goals-link-empty-search" : "goals-link-empty");
        }
    }

    function setActive(state, index, options, reveal) {
        var items = state.list ? state.list.querySelectorAll("[data-gb-goal-option]") : [];
        if (!options[index] || !items[index]) return;
        state.active = index;
        if (reveal) {
            var bounds = state.list.getBoundingClientRect();
            var row = items[index].getBoundingClientRect();
            if (row.top < bounds.top) state.list.scrollTop += row.top - bounds.top;
            else if (row.bottom > bounds.bottom) state.list.scrollTop += row.bottom - bounds.bottom;
        }
        Array.prototype.forEach.call(items, function (item, position) {
            item.setAttribute("aria-selected", position === index ? "true" : "false");
        });
        if (state.input && options[index]) {
            state.input.setAttribute("aria-activedescendant", state.id + "-option-" + index);
        }
    }

    function openPicker(state) {
        state.open = true;
        state.query = "";
        if (state.input) state.input.value = "";
        render(state);
        ensureObjectives(state).then(function () { render(state); });
        if (state.input && typeof state.input.focus === "function") state.input.focus();
    }

    function closePicker(state) {
        state.open = false;
        if (state.statusNode) state.statusNode.textContent = "";
        render(state);
    }

    function ensureObjectives(state) {
        var now = Date.now();
        if (state.objectivesLoaded && now - state.loadedAt < api.TTL) {
            return Promise.resolve(state.objectives);
        }
        if (cache.pending && now - cache.at < api.TTL) {
            return cache.pending.then(function (list) {
                state.objectives = list;
                state.objectivesLoaded = true;
                return list;
            });
        }
        cache.at = now;
        cache.pending = fetch("/api/goals/objectives?limit=200", { headers: api.headers(false) })
            .then(function (response) {
                if (!response.ok) throw new Error("HTTP " + response.status);
                return response.json();
            })
            .then(function (list) {
                return (Array.isArray(list) ? list : []).filter(function (goal) {
                    return goal && goal.id && goal.title;
                });
            })
            .catch(function (error) {
                cache.pending = null;
                cache.at = 0;
                status(state, t("goals-link-load-failed", "Objectives are unavailable right now."));
                if (window.gbLogError) window.gbLogError(error, "GBGoalPicker.objectives");
                return [];
            });
        return cache.pending.then(function (list) {
            state.objectives = list;
            state.objectivesLoaded = true;
            state.loadedAt = Date.now();
            return list;
        });
    }

    function refresh(state) {
        return fetch("/api/goals/links?subject=" + encodeURIComponent(state.subject), {
            headers: api.headers(false)
        })
            .then(function (response) {
                if (!response.ok) throw new Error("HTTP " + response.status);
                return response.json();
            })
            .then(function (data) { setGoals(state, data && data.goals); })
            .catch(function (error) {
                status(state, t("goals-link-load-failed", "Objectives are unavailable right now."));
                if (window.gbLogError) window.gbLogError(error, "GBGoalPicker.refresh");
            });
    }

    function attachGoal(state, objectiveId, title) {
        if (!objectiveId) return;
        status(state, "");
        request(api.attachRequest(state.subject, objectiveId))
            .then(function (data) {
                setGoals(state, data && data.goals);
                closePicker(state);
                toast(t("goals-link-saved", "Objective linked.") + (title ? " " + title : ""), "success");
            })
            .catch(function (error) {
                status(state, t("goals-link-attach-failed", "Could not link the objective."));
                if (window.gbLogError) window.gbLogError(error, "GBGoalPicker.attach");
            });
    }

    function detachGoal(state, objectiveId) {
        status(state, "");
        request(api.detachRequest(state.subject, objectiveId))
            .then(function (data) {
                setGoals(state, data && data.goals);
                toast(t("goals-link-unlinked", "Objective unlinked."), "success");
            })
            .catch(function (error) {
                status(state, t("goals-link-detach-failed", "Could not unlink the objective."));
                if (window.gbLogError) window.gbLogError(error, "GBGoalPicker.detach");
            });
    }

    function buildRoot(state) {
        state.id = "gb-goal-picker-" + state.subject.replace(/[^A-Za-z0-9_-]/g, "-");
        var root = el("div", "gb-goal-picker", { "data-gb-goal-picker": "", "data-subject": state.subject });
        var chips = el("ul", "gb-goal-chips", { role: "list" });
        chips.hidden = true;
        var add = el("button", "gb-goal-add", { type: "button", "data-i18n": "goals-link-add" });
        add.textContent = t("goals-link-add", "Link to objective");
        var popover = el("div", "gb-goal-popover", { hidden: "", id: state.id + "-popover" });
        add.setAttribute("aria-controls", popover.id);
        add.setAttribute("aria-expanded", "false");
        state.add = add;
        var input = el("input", "gb-goal-search", {
            type: "search",
            role: "combobox",
            id: state.id + "-input",
            "aria-expanded": "false",
            "aria-autocomplete": "list",
            "aria-controls": state.id + "-list",
            "aria-label": t("goals-link-picker-label", "Search objectives"),
            "data-i18n-aria-label": "goals-link-picker-label",
            placeholder: t("goals-link-placeholder", "Search objectives…"),
            "data-i18n-placeholder": "goals-link-placeholder"
        });
        var list = el("ul", "gb-goal-options", { role: "listbox", id: state.id + "-list" });
        list.hidden = true;
        var emptyNode = el("p", "gb-goal-empty", { hidden: "" });
        var emptyText = el("span", "");
        var emptyAction = el("button", "gb-goal-create", { type: "button", "data-i18n": "goals-link-empty-action" });
        emptyAction.textContent = t("goals-link-empty-action", "Create an objective");
        emptyAction.addEventListener("click", openGoals);
        emptyNode.appendChild(emptyText);
        emptyNode.appendChild(emptyAction);
        var statusNode = el("p", "gb-goal-status", { role: "status", "aria-live": "polite" });
        popover.appendChild(input);
        popover.appendChild(list);
        popover.appendChild(emptyNode);
        popover.appendChild(statusNode);
        root.appendChild(chips);
        root.appendChild(add);
        root.appendChild(popover);

        state.root = root;
        state.chipList = chips;
        state.popover = popover;
        state.input = input;
        state.list = list;
        state.emptyNode = emptyNode;
        state.emptyText = emptyText;
        state.emptyAction = emptyAction;
        state.statusNode = statusNode;

        add.addEventListener("click", function () {
            if (state.open) closePicker(state);
            else openPicker(state);
        });
        input.addEventListener("input", function () {
            state.query = input.value;
            state.open = true;
            render(state);
        });
        input.addEventListener("keydown", function (event) {
            var options = api.pickerModel(state).options;
            if (event.key === "Escape") {
                event.preventDefault();
                closePicker(state);
                add.focus({ preventScroll: true });
            } else if (event.key === "ArrowDown") {
                event.preventDefault();
                setActive(state, Math.min(state.active + 1, options.length - 1), options, true);
            } else if (event.key === "ArrowUp") {
                event.preventDefault();
                setActive(state, Math.max(state.active - 1, 0), options, true);
            } else if (event.key === "Enter") {
                event.preventDefault();
                var chosen = options[state.active];
                if (chosen) attachGoal(state, chosen.id, chosen.title);
            }
        });
        root.addEventListener("focusout", function () {
            window.setTimeout(function () {
                if (state.open && !root.contains(document.activeElement)) closePicker(state);
            }, 150);
        });
        return root;
    }

    function mount(container, rawSubject) {
        var element = typeof container === "string" ? document.querySelector(container) : container;
        if (!element) return null;
        var subject = api.parseSubject(rawSubject);
        var existing = element.querySelector("[data-gb-goal-picker]");
        if (!subject || !subject.kind) {
            if (existing) existing.remove();
            return null;
        }
        if (existing && existing.getAttribute("data-subject") === subject.value) {
            return existing;
        }
        if (existing) existing.remove();
        var state = {
            subject: subject.value,
            goals: [],
            objectives: [],
            objectivesLoaded: false,
            loadedAt: 0,
            query: "",
            open: false,
            active: -1
        };
        var root = buildRoot(state);
        element.appendChild(root);
        refresh(state);
        return root;
    }

    function unmount(container) {
        var element = typeof container === "string" ? document.querySelector(container) : container;
        if (!element) return;
        var root = element.querySelector("[data-gb-goal-picker]");
        if (root) root.remove();
    }

    api.mount = mount;
    api.unmount = unmount;
})();
