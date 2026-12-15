"use strict";

(function (window) {
    if (window.GBTicketResolution) return;
    const model = window.GBTicketResolutionModel;
    const cases = new Map();
    const labels = {
        title: "Resolution checklist", article: "Published article", manual: "Manual plan",
        "choose-article": "Choose an article", "use-article": "Load article steps",
        "article-empty": "No published articles. You can write a manual plan.",
        "article-unavailable": "Could not load articles. You can write a manual plan.",
        "article-steps": "This article cannot be loaded as steps. Write a manual plan.",
        "article-changed": "The article changed or is unavailable. Keep these steps as a manual plan.",
        "load-first": "Remove the existing steps before loading a different article.",
        detach: "Use manual plan and keep steps", revision: "Effective version",
        step: "Troubleshooting step", outcome: "Outcome", reason: "Reason or result",
        evidence: "Evidence URL", remove: "Remove step", add: "Add step",
        pending: "Pending", tried: "Tried", worked: "Worked", failed: "Failed", skipped: "Skipped",
        summary: "Internal resolution summary", confirmed: "Customer confirmed the outcome",
        unconfirmed: "Customer confirmation pending", reply: "Customer-safe explanation",
        insert: "Insert selected text into reply draft", "select-reply": "Select text in the explanation first.",
        history: "Previous attempts", "history-empty": "No attempts recorded yet.",
        "history-unavailable": "Could not load previous attempts.", loading: "Loading…",
        review: "Review decision", remaining: "Unresolved steps", "remaining-empty": "No unresolved steps.",
        back: "Back to checklist", record: "Record and keep current status", resolve: "Resolve", close: "Close case",
        saved: "Resolution attempt recorded.", "save-failed": "Could not save the attempt. Retry to keep the same record.",
        "case-changed": "The case status changed. Open the case again to review the latest status.",
        "attempt-reused": "This attempt already exists. Review its saved details under Previous attempts.",
        "invalid-worksheet": "Add a summary or steps. Include reasons for tried, failed or skipped steps and use HTTP or HTTPS evidence URLs.",
        retry: "Retry",
    };
    let pendingOpen = null;
    let mountedView = null;

    function t(key) {
        return window.gbT?.("tickets-resolution-" + key, labels[key]) || labels[key];
    }

    function element(tag, text) {
        const node = document.createElement(tag);
        if (text !== undefined) node.textContent = text;
        return node;
    }

    function button(key, action, prominent = false) {
        const node = element("button", t(key));
        node.type = "button";
        node.className = prominent ? "btn btn-primary" : "btn btn-secondary";
        node.addEventListener("click", action);
        return node;
    }

    function label(key, control) {
        const node = element("label");
        node.append(element("span", t(key)), control);
        return node;
    }

    function option(value, title) {
        const node = element("option", title);
        node.value = value;
        return node;
    }

    function field(tag, value, maxLength, onInput) {
        const node = element(tag);
        node.maxLength = maxLength;
        node.value = value;
        node.addEventListener("input", () => onInput(node.value));
        return node;
    }

    function row(...children) {
        const node = element("div");
        node.className = "ticket-resolution-actions";
        node.append(...children);
        return node;
    }

    function currentDetail() {
        return document.querySelector("#ticket-detail .ticket-detail[data-resolution-case]");
    }

    function entry(id) {
        if (!cases.has(id)) cases.set(id, { worksheet: model.newWorksheet(), action: "record" });
        return cases.get(id);
    }

    function active(view) {
        return view.details.isConnected && currentDetail() === view.detail;
    }

    function endpoint(view, resource) {
        return "/api/tickets/" + encodeURIComponent(view.id) + "/resolution-" + resource;
    }

    async function request(url, options = {}) {
        const response = await fetch(url, { credentials: "same-origin", ...options });
        if (!response.ok) {
            const body = await response.json().catch(() => null);
            throw new Error(body?.code || "request_failed");
        }
        return response.json();
    }

    function notify(view, key) {
        view.state.notice = key;
        view.status.textContent = key ? t(key) : "";
    }

    function sourceText(title, version) {
        const node = element("p");
        node.append(element("strong", title), " · ", t("revision"), " ", element("code", version));
        return node;
    }

    function renderArticle(view) {
        const { source, steps } = view.state.worksheet;
        const host = view.article;
        host.replaceChildren();
        if (source) {
            host.append(sourceText(source.title, source.revision), button("detach", () => {
                view.state.worksheet.source = null;
                notify(view, null);
                renderArticle(view);
                host.querySelector("select, button")?.focus();
            }));
            return;
        }
        host.append(element("strong", t("manual")));
        const articles = view.state.articles;
        if (articles === false) {
            host.append(element("p", t("article-unavailable")), button("retry", () => load(view, "articles", renderArticle)));
        } else if (articles === undefined) {
            host.append(element("p", t("loading")));
        } else if (!articles.length) {
            host.append(element("p", t("article-empty")));
        } else if (steps.length) {
            host.append(element("p", t("load-first")));
        } else {
            const select = element("select");
            select.append(option("", t("choose-article")), ...articles.map(article => option(article.id, article.title)));
            const loadButton = button("use-article", () => {
                const article = articles.find(item => item.id === select.value);
                if (!article || view.state.worksheet.steps.length) return;
                const newSteps = model.articleSteps(article);
                if (!newSteps) return notify(view, "article-steps");
                view.state.worksheet.source = { id: article.id, title: article.title, revision: article.revision };
                view.state.worksheet.steps = newSteps;
                notify(view, null);
                renderArticle(view);
                renderSteps(view);
                view.steps.querySelector("textarea")?.focus();
            });
            loadButton.disabled = true;
            select.addEventListener("change", () => { loadButton.disabled = !select.value; });
            host.append(label("article", select), loadButton);
        }
    }

    function renderSteps(view) {
        const steps = view.state.worksheet.steps;
        view.steps.replaceChildren();
        for (const step of steps) {
            const item = element("li");
            const outcome = element("select");
            outcome.append(...model.outcomes.map(value => option(value, t(value))));
            outcome.value = step.outcome;
            outcome.addEventListener("change", () => { step.outcome = outcome.value; });
            const text = field("textarea", step.text, 1000, value => { step.text = value; });
            text.rows = 2;
            const evidence = field("input", step.evidence, 2000, value => { step.evidence = value; });
            evidence.type = "url";
            item.append(label("step", text), label("outcome", outcome),
                label("reason", field("input", step.reason, 2000, value => { step.reason = value; })),
                label("evidence", evidence), button("remove", () => {
                    steps.splice(steps.indexOf(step), 1);
                    renderSteps(view);
                    renderArticle(view);
                    view.add.focus();
                }));
            view.steps.append(item);
        }
        view.add.disabled = steps.length >= model.STEP_LIMIT;
    }

    function attemptDetails(worksheet, title) {
        const fragment = document.createDocumentFragment();
        fragment.append(worksheet.source ? sourceText(title, worksheet.source.revision) : element("p", t("manual")));
        if (worksheet.summary) fragment.append(element("p", worksheet.summary));
        fragment.append(element("p", t(worksheet.customer_confirmed ? "confirmed" : "unconfirmed")));
        const outcomes = element("ol");
        for (const step of worksheet.steps) {
            const item = element("li");
            item.append(element("strong", step.text), " · ", t(step.outcome));
            if (step.reason) item.append(element("p", step.reason));
            if (step.evidence) item.append(element("p", step.evidence));
            outcomes.append(item);
        }
        if (outcomes.children.length) fragment.append(outcomes);
        fragment.append(element("h4", t("remaining")));
        const remaining = model.unresolved(worksheet.steps);
        if (remaining.length) {
            const list = element("ul");
            list.append(...remaining.map(step => element("li", step.text)));
            fragment.append(list);
        } else fragment.append(element("p", t("remaining-empty")));
        return fragment;
    }

    function renderHistory(view) {
        const items = view.state.attempts;
        view.history.replaceChildren();
        if (!items) {
            view.history.append(element("p", t(items === false ? "history-unavailable" : "loading")));
            if (items === false) view.history.append(button("retry", () => load(view, "attempts", renderHistory)));
        } else if (!items.length) {
            view.history.append(element("p", t("history-empty")));
        } else {
            for (const attempt of items) {
                const time = new Date(attempt.created_at).toLocaleString();
                const item = element("details");
                item.append(element("summary", time + " · " + t(attempt.worksheet.action)),
                    attemptDetails(attempt.worksheet, attempt.source_title));
                view.history.append(item);
            }
        }
    }

    async function load(view, resource, render) {
        const versionKey = resource + "Version";
        const version = (view.state[versionKey] || 0) + 1;
        view.state[versionKey] = version;
        view.state[resource] = undefined;
        render(view);
        let result;
        try { result = await request(endpoint(view, resource)); }
        catch { result = false; }
        if (version !== view.state[versionKey]) return;
        view.state[resource] = result;
        if (mountedView?.id === view.id && active(mountedView)) render(mountedView);
    }

    function openEditor(view) {
        view.state.review = null;
        view.preview.hidden = true;
        view.editor.hidden = false;
        view.actions.querySelector("select").focus();
    }

    function actionOptions(status) {
        const actions = ["record"];
        if (status !== "closed" && status !== "resolved") actions.push("resolve");
        if (status !== "closed") actions.push("close");
        return actions;
    }

    function renderPreview(view, payload) {
        view.editor.hidden = true;
        view.preview.hidden = false;
        const title = element("h3", t("review"));
        title.tabIndex = -1;
        const back = button("back", () => openEditor(view));
        const confirm = button(payload.worksheet.action, async () => {
            if (view.state.saving) return;
            confirm.disabled = back.disabled = view.state.saving = true;
            notify(view, null);
            try {
                const attempt = await request(endpoint(view, "attempts"), {
                    method: "POST", headers: { "Content-Type": "application/json" },
                    body: JSON.stringify(payload),
                });
                const publicDraft = view.state.worksheet.publicDraft;
                view.state.worksheet = { ...model.newWorksheet(), publicDraft };
                view.state.review = null;
                view.state.action = "record";
                const latest = mountedView?.id === view.id && active(mountedView) ? mountedView : null;
                view.state.attemptsVersion = (view.state.attemptsVersion || 0) + 1;
                view.state.attempts = [attempt, ...(view.state.attempts || []).filter(item => item.id !== attempt.id)];
                notify(latest || view, "saved");
                if (latest) {
                    renderEditor(latest);
                    renderHistory(latest);
                    openEditor(latest);
                    if (payload.worksheet.action !== "record") window.GBTicketsPane.refreshCase(view.id);
                    if (latest.state.attempts.length === 1) load(latest, "attempts", renderHistory);
                }
            } catch (error) {
                const known = ["article_changed", "case_changed", "attempt_reused", "invalid_worksheet"].includes(error.message);
                const latest = mountedView?.id === view.id && active(mountedView) ? mountedView : view;
                notify(latest, known ? error.message.replaceAll("_", "-") : "save-failed");
                view.state.saving = false;
                if (latest !== view) renderPreview(latest, payload);
                if (error.message === "attempt_reused" && active(latest)) load(latest, "attempts", renderHistory);
            } finally {
                confirm.disabled = back.disabled = view.state.saving = false;
            }
        }, true);
        confirm.disabled = back.disabled = !!view.state.saving;
        view.preview.replaceChildren(title, attemptDetails(payload.worksheet, view.state.worksheet.source?.title), row(back, confirm));
        title.focus();
    }

    function renderEditor(view) {
        const worksheet = view.state.worksheet;
        view.article = element("section");
        view.steps = element("ol");
        view.steps.className = "ticket-resolution-steps";
        view.add = button("add", () => {
            worksheet.steps.push(model.newStep());
            renderSteps(view);
            renderArticle(view);
            view.steps.lastElementChild.querySelector("textarea").focus();
        });
        const summary = field("textarea", worksheet.summary, 4000, value => { worksheet.summary = value; });
        const reply = field("textarea", worksheet.publicDraft, 4000, value => { worksheet.publicDraft = value; });
        const confirmed = element("input");
        confirmed.type = "checkbox";
        confirmed.checked = worksheet.customerConfirmed;
        confirmed.addEventListener("change", () => { worksheet.customerConfirmed = confirmed.checked; });
        const select = element("select");
        const actions = actionOptions(view.detail.dataset.resolutionStatus);
        select.append(...actions.map(action => option(action, t(action))));
        select.value = actions.includes(view.state.action) ? view.state.action : "record";
        select.setAttribute("aria-label", t("review"));
        select.addEventListener("change", () => { view.state.action = select.value; });
        view.actions = row(select, button("review", () => {
            const payload = model.payload(worksheet, select.value, view.detail.dataset.resolutionStatus);
            notify(view, payload ? null : "invalid-worksheet");
            if (!payload) return;
            view.state.review = payload;
            renderPreview(view, payload);
        }, true));
        const insert = button("insert", () => {
            const text = model.selectedReply(reply);
            if (!text) return notify(view, "select-reply");
            notify(view, null);
            window.GBTicketsPane.insertPublicDraft(view.id, text);
        });
        view.editor.replaceChildren(view.article, view.steps, view.add, label("summary", summary),
            label("confirmed", confirmed), label("reply", reply), insert, view.actions);
        renderArticle(view);
        renderSteps(view);
    }

    function expand(view, action) {
        view.details.open = true;
        if (action && !view.state.review) {
            view.state.action = action;
            renderEditor(view);
        }
        view.details.firstElementChild.focus();
    }

    function mount() {
        const detail = currentDetail();
        if (!detail || detail.querySelector(".ticket-resolution")) return;
        const id = detail.dataset.resolutionCase;
        const details = element("details");
        details.className = "ticket-resolution";
        const status = element("p");
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        const editor = element("div");
        const preview = element("div");
        const history = element("section");
        const view = { id, detail, details, status, editor, preview, history, state: entry(id) };
        mountedView = view;
        const oldAttempts = element("details");
        oldAttempts.append(element("summary", t("history")), history);
        details.append(element("summary", t("title")), status, editor, preview, oldAttempts);
        detail.querySelector(".ticket-comments").before(details);
        preview.hidden = true;
        renderEditor(view);
        renderHistory(view);
        notify(view, view.state.notice);
        if (view.state.review) renderPreview(view, view.state.review);
        details.addEventListener("toggle", () => {
            if (!details.open) return;
            if (!view.state.loaded) {
                view.state.loaded = true;
                load(view, "articles", renderArticle);
                load(view, "attempts", renderHistory);
            }
        });
        details.openWorksheet = action => expand(view, action);
        if (pendingOpen?.id === id) {
            expand(view, pendingOpen.action);
            pendingOpen = null;
        } else if (view.state.notice === "saved" || view.state.review) {
            details.open = true;
        }
    }

    function open(id, action) {
        const detail = currentDetail();
        if (detail?.dataset.resolutionCase === id) {
            mount();
            detail.querySelector(".ticket-resolution").openWorksheet(action);
        } else if (window.selectTicket) {
            pendingOpen = { id, action };
            window.selectTicket(id);
        }
    }

    document.addEventListener("click", event => {
        const action = event.target.closest?.("[data-resolution-action]");
        if (action) open(action.dataset.resolutionCase, action.dataset.resolutionAction);
    });
    document.addEventListener("ticket:opened", event => {
        if (pendingOpen && pendingOpen.id !== event.detail.id) pendingOpen = null;
    });

    window.GBTicketResolution = { mount, open };
})(window);
