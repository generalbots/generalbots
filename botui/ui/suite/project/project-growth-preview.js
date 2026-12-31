"use strict";

// A Goals revision can be explored here without opening or mutating a live Project.
(function (window, document) {
    const previous = window.ProjectGrowthPreview;
    if (previous) previous.dispose();
    const strings = {
        "heading": "Work breakdown and Gantt preview",
        "stale": "This plan revision has changed. Reopen the current draft in Goals.",
        "unavailable": "This plan is unavailable or you lack access.",
        "notice": "Preview only. Changes here do not create or update live work.",
        "effort": "Effort (hours)",
        "capacity": "Uncovered hours",
        "invalid": "Check dates, dependencies and effort before continuing.",
        "finish": "Calculated finish",
        "start": "Earliest start",
        "outside": "Outside the target period",
        "empty": "This draft has no included work.",
        "return": "Return to this Goals draft",
        "reset": "Reset preview",
        "close": "Close preview",
        "loading": "Loading the plan…",
        "task": "Work item",
        "dependencies": "Dependencies",
        "readonly": "Read-only preview",
        "deadline": "Finish by"
};
    const t = key => typeof window.gbT === "function"
        ? window.gbT("project-growth-preview-" + key, strings[key]) : strings[key];
    let dialog;
    let pending;

    function element(parent, tag, text, className) {
        const child = document.createElement(tag);
        if (text !== undefined) child.textContent = text;
        if (className) child.className = className;
        parent.appendChild(child);
        return child;
    }

    function close() {
        if (pending) pending.abort();
        pending = null;
        if (dialog) {
            const old = dialog;
            dialog = null;
            old.close();
            old.remove();
        }
    }

    function buildRows(plan) {
        const initiatives = new Map(plan.initiatives
            .filter(item => item.included && !item.excluded_reason)
            .map(item => [item.item_key, item]));
        const hours = new Map();
        for (const assignment of plan.assignment_preview.assignments) {
            const key = assignment.work_item_key;
            hours.set(key, (hours.get(key) || 0) + assignment.hours);
        }
        return plan.work_items.filter(task => !task.initiative_key || initiatives.has(task.initiative_key))
            .map(task => {
                const initiative = initiatives.get(task.initiative_key);
                return {
                    key: task.item_key,
                    title: task.title,
                    start: initiative?.start_date || plan.revenue.target_window_start,
                    due: task.due_date || initiative?.finish_date || plan.revenue.target_window_end,
                    hours: task.effort_hours,
                    available: hours.get(task.item_key) || 0,
                    dependencies: task.predecessor_keys || []
                };
            });
    }

    function render(plan, body) {
        const rows = buildRows(plan);
        const editable = plan.review?.can_edit === true && plan.status === "draft";
        body.replaceChildren();
        element(body, "p", t(editable ? "notice" : "readonly"));
        const summary = element(body, "p", "", "growth-preview-summary");
        summary.setAttribute("role", "status");
        const list = element(body, "div", undefined, "growth-preview-list");
        const titles = new Map(rows.map(row => [row.key, row.title]));
        function input(parent, row, key, label, type) {
            const field = element(element(parent, "label", t(label)), "input");
            field.type = type;
            field.value = row[key] ?? "";
            field.disabled = !editable;
            if (type === "number") {
                field.min = "0.01";
                field.step = "0.01";
            }
            field.addEventListener("input", () => {
                row[key] = type === "date" ? field.value : field.valueAsNumber;
                calculate();
            });
        }
        const controls = rows.map(row => {
            const card = element(list, "article", undefined, "growth-preview-item");
            element(card, "h3", row.title || t("task"));
            if (row.dependencies.length) {
                element(card, "p", t("dependencies") + " · " + row.dependencies.map(key => titles.get(key) || "—").join(", "));
            }
            const inputs = element(card, "div", undefined, "growth-preview-inputs");
            input(inputs, row, "start", "start", "date");
            input(inputs, row, "due", "deadline", "date");
            input(inputs, row, "hours", "effort", "number");
            const bar = element(element(card, "div", undefined, "growth-preview-track"), "span");
            return { card, bar, output: element(card, "p") };
        });
        function calculate() {
            if (!rows.length) {
                summary.textContent = t("empty");
                return;
            }
            try {
                const schedule = window.ProjectGrowthSchedule.calculate(rows, plan.revenue.target_window_end);
                const start = Math.min(...schedule.rows.map(row => Date.parse(row.calculatedStart)));
                const end = Math.max(...schedule.rows.map(row => Date.parse(row.finish)));
                const day = 86400000;
                const span = end - start + day;
                summary.textContent = t("capacity") + " · " + schedule.uncovered +
                    (schedule.outside.length ? " · " + t("outside") : "");
                schedule.rows.forEach((row, index) => {
                    const { card, bar, output } = controls[index];
                    const left = Date.parse(row.calculatedStart);
                    bar.style.marginInlineStart = 100 * (left - start) / span + "%";
                    bar.style.width = 100 * (Date.parse(row.finish) - left + day) / span + "%";
                    card.classList.toggle("is-late", row.outside);
                    output.textContent = row.calculatedStart + " → " + row.finish +
                        " · " + t("capacity") + " " + row.uncovered + (row.outside ? " · " + t("outside") : "");
                });
            } catch (_) {
                summary.textContent = t("invalid");
                controls.forEach(({ card, output, bar }) => {
                    card.classList.remove("is-late");
                    bar.style.width = "0";
                    output.textContent = "";
                });
            }
        }
        calculate();
        const footer = element(body, "footer");
        const query = new URLSearchParams({ tab: "growth-plan", plan_id: plan.draft_id, revision: plan.revision });
        const link = element(footer, "a", t("return"));
        link.href = window.location.pathname === "/suite/project/project.html"
            ? "/suite/goals/goals.html?" + query : "app://goals?" + query;
        if (editable && rows.length) {
            const reset = element(footer, "button", t("reset"));
            reset.type = "button";
            reset.addEventListener("click", () => {
                render(plan, body);
                body.querySelector("input")?.focus();
            });
        }
    }

    async function open(params) {
        close();
        const root = document.querySelector(".project-app");
        if (!root) return;
        dialog = element(root, "dialog", undefined, "project-growth-preview");
        dialog.setAttribute("aria-label", t("heading"));
        const header = element(dialog, "header");
        element(header, "h2", t("heading"));
        const dismiss = element(header, "button", t("close"));
        dismiss.type = "button";
        dismiss.addEventListener("click", close);
        dialog.addEventListener("cancel", close);
        const body = element(dialog, "div", t("loading"), "growth-preview-body");
        dialog.showModal();
        const id = String(params.growth_plan_id || "");
        if (!/^[\da-f]{8}-(?:[\da-f]{4}-){3}[\da-f]{12}$/i.test(id) ||
            !/^[1-9]\d*$/.test(String(params.revision))) {
            body.textContent = t("unavailable");
            return;
        }
        const controller = new AbortController();
        pending = controller;
        try {
            const result = await fetch("/api/goals/growth-plan/" + id, {
                credentials: "same-origin", cache: "no-store", signal: controller.signal
            });
            const plan = result.ok ? await result.json() : null;
            if (pending !== controller) return;
            if (!plan || plan.draft_id !== id || !plan.review || plan.review.restricted_finance) {
                body.textContent = t("unavailable");
            } else if (plan.revision !== Number(params.revision)) {
                body.textContent = t("stale");
            } else {
                render(plan, body);
            }
        } catch (_) {
            if (pending === controller) body.textContent = t("unavailable");
        }
    }

    function navigate(event) {
        const detail = event.detail || {};
        if (detail.appId && !/^project(?:-|$)/.test(detail.appId)) return;
        const params = detail.params || {};
        if (params.preview === "wbs") open(params);
        else if (params.project_id) close();
    }

    function boot() {
        const query = Object.fromEntries(new URLSearchParams(window.location.search));
        const params = window.__gbAppParams__ || {};
        const initial = params.preview ? params : query;
        if (initial.preview === "wbs" && !dialog) open(initial);
    }

    function dispose() {
        close();
        document.removeEventListener("gb:deep-link", navigate);
        document.removeEventListener("DOMContentLoaded", boot);
        window.removeEventListener("pagehide", dispose);
    }
    document.addEventListener("gb:deep-link", navigate);
    window.addEventListener("pagehide", dispose);
    window.ProjectGrowthPreview = { dispose, close };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot, { once: true });
    else boot();
})(window, document);
