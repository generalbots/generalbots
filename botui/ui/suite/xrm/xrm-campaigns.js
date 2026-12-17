"use strict";
(function () {
    const byId = id => document.getElementById(id);
    const view = byId("xrm-campaigns-view");
    if (!view || view.dataset.campaignsBound) return;
    view.dataset.campaignsBound = "true";
    const list = byId("xrmCampaignsList");
    const modal = byId("xrm-modal-content");
    const notice = byId("campaign-result");
    const search = byId("cp-search");
    const filter = byId("cp-status");
    const api = "/api/xrm/campaigns";
    const gbT = window.gbT || ((key, fallback) => fallback);
    const t = {
        "create": gbT("xrm-cp-create", "New campaign"),
        "edit": gbT("xrm-cp-edit", "Edit draft"),
        "search": gbT("xrm-cp-search", "Search campaigns"),
        "all": gbT("xrm-cp-all", "All statuses"),
        "refresh": gbT("xrm-cp-refresh", "Refresh"),
        "audience": gbT("xrm-cp-audience", "Relationship audience"),
        "choose": gbT("xrm-cp-choose", "Choose a category"),
        "subject": gbT("xrm-cp-subject", "Email subject"),
        "content": gbT("xrm-cp-content", "Message"),
        "help": gbT("xrm-cp-help", "Use {{name}} and {{email}} to personalize the message. Saving a draft never sends email."),
        "schedule": gbT("xrm-cp-schedule", "Planned date (local time)"),
        "save": gbT("xrm-cp-save", "Save draft"),
        "review": gbT("xrm-cp-review", "Review"),
        "duplicate": gbT("xrm-cp-duplicate", "Duplicate"),
        "request": gbT("xrm-cp-request", "Request approval"),
        "approve": gbT("xrm-cp-approve", "Approve"),
        "reject": gbT("xrm-cp-reject", "Return to draft"),
        "note": gbT("xrm-cp-note", "Review note"),
        "send": gbT("xrm-cp-send", "Send now"),
        "confirm": gbT("xrm-cp-confirm", "Confirm email delivery"),
        "confirm-text": gbT("xrm-cp-confirm-text", "This will email the reviewed audience immediately. Delivery cannot be undone."),
        "recipients": gbT("xrm-cp-recipients", "Eligible recipients"),
        "excluded": gbT("xrm-cp-excluded", "Excluded"),
        "sample": gbT("xrm-cp-sample", "Recipient sample"),
        "draft": gbT("xrm-cp-draft", "Draft"),
        "approved": gbT("xrm-cp-approved", "Approved"),
        "pending": gbT("xrm-cp-pending", "In review"),
        "rejected": gbT("xrm-cp-rejected", "Changes requested"),
        "sent": gbT("xrm-cp-sent", "Sent"),
        "sending": gbT("xrm-cp-sending", "Sending"),
        "delivered": gbT("xrm-cp-delivered", "Delivered"),
        "opened": gbT("xrm-cp-opened", "Opened"),
        "clicked": gbT("xrm-cp-clicked", "Clicked"),
        "failed": gbT("xrm-cp-failed", "Failed"),
        "copy": gbT("xrm-cp-copy", "Copy"),
        "error": gbT("xrm-cp-error", "Campaign action failed. Refresh and try again."),
        "conflict": gbT("xrm-cp-conflict", "Campaign or audience changed. Refresh and review again."),
        "empty": gbT("xrm-cp-empty", "No campaigns yet. Create a draft to start."),
        "none": gbT("xrm-cp-none", "No campaigns match these filters."),
        "legacy": gbT("xrm-cp-legacy", "Use Campaign Studio for campaigns without an XRM email audience."),
        "saved": gbT("xrm-cp-saved", "Draft saved"),
        "no-recipients": gbT("xrm-cp-no-recipients", "No eligible recipients. Check email addresses and consent."),
        "incomplete": gbT("xrm-cp-incomplete", "Add a subject and message before requesting approval."),
        "stale": gbT("xrm-cp-stale", "Audience changed. Edit and save to restart review."),
        "load": gbT("xrm-cp-load", "Loading campaigns…"),
        "performance": gbT("xrm-cp-performance", "Performance"),
        "unavailable": gbT("xrm-cp-unavailable", "Audience preview unavailable. Check your server version."),
        "result": gbT("xrm-cp-result", "Delivery results"),
        "metrics-error": gbT("xrm-cp-metrics-error", "Live metrics unavailable. Showing saved counters."),
        "transport-unavailable": gbT("xrm-cp-transport-unavailable", "Delivery transport is not configured. The draft and audience were kept; configure the channel and try again."),
        "source": gbT("xrm-cp-source", "Message source (HTML)")
    };
    let campaigns = [], categories = [], generation = 0;
    const category = slug => categories.find(item => item.slug === slug)?.label || slug;
    const status = c => c.sent_at ? "sent" : c.status === "draft"
        ? (["pending", "approved", "rejected"].includes(c.metrics?.approval?.state) ? c.metrics.approval.state : "draft")
        : c.status || "draft";
    const route = c => api + "/" + encodeURIComponent(c.id);
    const errorText = error => error.status === 409 ? t.conflict : t.error;

    async function request(url, method = "GET", data) {
        const headers = data ? {"Content-Type": "application/json"} : {};
        const token = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (method !== "GET" && token) headers["X-CSRF-Token"] = decodeURIComponent(token[1]);
        const send = window.GBSession?.fetch?.bind(window.GBSession) || fetch;
        const response = await send(url, {
            method, headers, credentials: "same-origin",
            body: data ? JSON.stringify(data) : undefined
        });
        if (!response.ok) throw Object.assign(new Error(response.statusText), {status: response.status});
        return response.json();
    }

    function add(parent, tag, value, className) {
        const node = document.createElement(tag);
        if (className) node.className = className;
        if (value != null) node.textContent = value;
        parent.append(node);
        return node;
    }

    function button(parent, label, handler, style = "secondary") {
        const control = add(parent, "button", label, "xrm-form-btn " + style);
        control.type = "button";
        control.addEventListener("click", handler);
        return control;
    }

    function render() {
        const query = search.value.trim().toLocaleLowerCase();
        list.replaceChildren();
        for (const c of campaigns) {
            const state = status(c);
            const audience = category(c.metrics?.xrm_category);
            if (filter.value && filter.value !== state) continue;
            if (![c.name, c.metrics?.subject, audience, c.campaign_type].join(" ").toLocaleLowerCase().includes(query)) continue;
            const card = add(list, "article", null, "cp-card");
            const head = add(card, "div", null, "cp-head");
            add(head, "span", [c.campaign_type, audience].filter(Boolean).join(" · "));
            add(head, "span", Object.hasOwn(t, state) ? t[state] : state, "cp-state").dataset.state = state;
            add(card, "h3", c.name);
            add(card, "p", c.metrics?.subject);
            const date = c.sent_at || c.starts_at;
            if (date) add(card, "small", (c.sent_at ? t.sent : t.schedule) + " · " + new Date(date).toLocaleString());
            const actions = add(card, "div", null, "cp-actions");
            if (c.metrics?.xrm_category && c.status === "draft" && !c.sent_at) {
                button(actions, t.edit, () => compose(c));
            }
            button(actions, t.duplicate, () => compose(c, true));
            button(actions, c.sent_at ? t.performance : t.review, () => review(c), "primary");
        }
        if (!list.childElementCount) add(list, "p", campaigns.length ? t.none : t.empty, "cp-empty");
    }

    async function reload() {
        const current = ++generation;
        list.textContent = t.load;
        try {
            const [rows, taxonomy] = await Promise.all([request(api), request("/api/xrm/categories")]);
            if (current !== generation) return;
            campaigns = rows;
            categories = taxonomy;
            render();
        } catch (error) {
            if (current === generation) list.textContent = errorText(error);
        }
    }

    function plainText(metrics) {
        if (!metrics?.body) return "";
        // XRM drafts are plain text stored as escaped HTML for the email renderer.
        // Decode only our own encoding. Never insert campaign HTML into the DOM.
        return metrics.body.replace(/<br\s*\/?>/gi, "\n").replace(/<[^>]*>/g, "")
            .replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&amp;", "&");
    }

    async function compose(c = {}, copy = false, slug) {
        const editing = c.id && !copy;
        modal.replaceChildren(byId("campaign-form-template").content.cloneNode(true));
        const form = modal.querySelector("form");
        form.querySelector(".xrm-form-title").textContent = editing ? t.edit : t.create;
        form.querySelectorAll("[data-i18n]").forEach(node => {
            node.textContent = gbT(node.dataset.i18n, node.textContent);
        });
        const help = form.querySelector("small");
        help.removeAttribute("data-i18n");
        help.textContent = t.help.replaceAll("NAME_TOKEN", "{{name}}").replaceAll("EMAIL_TOKEN", "{{email}}");
        const fields = form.elements;
        const error = form.querySelector('[role="alert"]');
        const submit = form.querySelector('[type="submit"]');
        form.querySelectorAll('[type="button"]').forEach(btn => btn.onclick = window.closeXrmModal);
        fields.namedItem("name").value = ((copy ? t.copy + " · " : "") + (c.name || "")).slice(0, 100);
        fields.subject.value = c.metrics?.subject || "";
        fields.body.value = plainText(c.metrics);
        fields.budget.value = c.budget ?? "";
        if (editing && c.starts_at) {
            const date = new Date(c.starts_at);
            fields.scheduled_at.value = new Date(date.getTime() - date.getTimezoneOffset() * 60000).toISOString().slice(0, 16);
        }
        fields.category.add(new Option(t.choose, ""));
        submit.disabled = true;
        form.onsubmit = async event => {
            event.preventDefault();
            if (submit.disabled) return;
            const data = new FormData(form);
            const body = data.get("body").replaceAll("&", "&amp;").replaceAll("<", "&lt;")
                .replaceAll(">", "&gt;").replaceAll("\n", "<br>");
            const payload = {
                name: data.get("name").trim(), campaign_type: "email",
                scheduled_at: data.get("scheduled_at") ? new Date(data.get("scheduled_at")).toISOString() : "",
                metrics: {xrm_category: data.get("category"), subject: data.get("subject").trim(), body}
            };
            if (editing) payload.expected_update = c.updated_at;
            if (data.get("budget")) payload.budget = Number(data.get("budget"));
            else if (editing && c.budget != null) payload.budget = 0;
            submit.disabled = true;
            try {
                const saved = await request(editing ? route(c) : api, editing ? "PUT" : "POST", payload);
                notice.textContent = t.saved;
                search.value = filter.value = "";
                reload();
                if (form.isConnected) review(saved);
            } catch (failure) {
                error.textContent = errorText(failure);
                submit.disabled = false;
            }
        };
        window.openXrmModal();
        fields.namedItem("name").focus();
        try {
            if (!categories.length) categories = await request("/api/xrm/categories");
            categories.forEach(item => fields.category.add(new Option(item.label, item.slug)));
            fields.category.value = slug || c.metrics?.xrm_category || "";
            submit.disabled = false;
        } catch (failure) {
            error.textContent = errorText(failure);
        }
    }

    function counters(parent, values, keys) {
        const row = add(parent, "dl", null, "cp-counters");
        keys.forEach(key => {
            const cell = add(row, "div");
            add(cell, "dt", t[key]);
            add(cell, "dd", values[key] == null ? "—" : Number(values[key]).toLocaleString());
        });
    }

    async function review(record) {
        modal.replaceChildren();
        const panel = add(modal, "section", null, "xrm-form cp-review");
        const head = add(panel, "div", null, "xrm-form-header");
        add(head, "h2", record.name, "xrm-form-title");
        const close = button(head, "×", window.closeXrmModal);
        close.setAttribute("aria-label", gbT("action-close", "Close"));
        window.openXrmModal();
        close.focus();
        const info = add(panel, "p", t.load);
        try {
            const c = await request(route(record));
            if (!panel.isConnected) return;
            const metrics = c.metrics || {};
            const state = status(c);
            info.textContent = [category(metrics.xrm_category), c.campaign_type, t[state] || state].filter(Boolean).join(" · ");
            add(panel, "h3", metrics.subject);
            const message = add(panel, "div", plainText(metrics), "cp-message");
            const approval = metrics.approval || {};
            if (approval.requested_by) add(panel, "p", [approval.requested_by, approval.decided_by, approval.note].filter(Boolean).join(" · "));
            if (c.status !== "draft" || c.sent_at) {
                let live = {};
                try { live = await request("/api/xrm/metrics/campaign/" + encodeURIComponent(c.id)); }
                catch { add(panel, "p", t["metrics-error"]); }
                const counts = {...metrics, ...live};
                if (metrics.xrm_category) {
                    counts.sent = metrics.sent;
                    counts.failed = metrics.failed;
                    counts.delivered = metrics.delivered || null;
                }
                counters(panel, counts, ["sent", "failed", "delivered", "opened", "clicked"]);
                return;
            }
            if (!metrics.xrm_category) { add(panel, "p", t.legacy); return; }
            const audience = await request(route(c) + "/recipients");
            if (!audience.fingerprint) { add(panel, "p", t.unavailable); return; }
            if (audience.updated_at !== c.updated_at) { add(panel, "p", t.conflict); return; }
            counters(panel, audience, ["recipients", "excluded"]);
            const sample = add(panel, "details");
            add(sample, "summary", t.sample);
            for (const item of audience.items) {
                button(sample, [item.name, item.email].filter(Boolean).join(" · "), () => {
                    message.textContent = plainText(metrics).replace(/{{(name|email)}}/g, (_, key) => item[key] || "");
                });
            }
            button(sample, t.content, () => { message.textContent = plainText(metrics); });
            const warning = add(panel, "p");
            warning.setAttribute("role", "alert");
            if (!audience.recipients) warning.textContent = t["no-recipients"];
            else if (!metrics.subject?.trim() || !plainText(metrics).trim()) warning.textContent = t.incomplete;
            else if (["approved", "pending"].includes(state) && approval.fingerprint !== audience.fingerprint) warning.textContent = t.stale;
            const note = state !== "approved" ? add(panel, "input", null, "xrm-form-input") : null;
            if (note) {
                note.placeholder = t.note;
                note.setAttribute("aria-label", t.note);
            }
            const actions = add(panel, "div", null, "cp-actions");
            async function act(action) {
                const sending = action === "send";
                actions.querySelectorAll("button").forEach(btn => btn.disabled = true);
                try {
                    const result = await request(route(c) + (sending ? "/send" : "/approval"), "POST",
                        {action, note: note?.value, fingerprint: audience.fingerprint});
                    if (sending) {
                        if (result && result.error === "transport_unavailable") {
                            warning.textContent = t["transport-unavailable"];
                            actions.querySelectorAll("button").forEach(btn => btn.disabled = false);
                            reload();
                            return;
                        }
                        if (!result || result.status !== "completed") {
                            throw Object.assign(new Error(), { status: 409 });
                        }
                        notice.textContent = [t.result, t.sent + " " + result.sent, t.failed + " " + result.failed].join(" · ");
                    } else {
                        const expected = action === "approve" ? "approved"
                            : action === "reject" ? "rejected" : "pending";
                        if (!result?.approval || result.approval.state !== expected
                            || (action !== "request" && (!result.approval.decided_by
                                || !result.approval.decided_at))) {
                            throw Object.assign(new Error(), { status: 409 });
                        }
                        notice.textContent = t[result.approval.state];
                    }
                    reload();
                    if (panel.isConnected) review(c);
                } catch (error) {
                    warning.textContent = errorText(error);
                    reload();
                }
            }
            button(actions, t.edit, () => compose(c));
            if (state === "pending") button(actions, t.reject, () => act("reject"));
            if (warning.textContent) return;
            if (state === "approved") {
                button(actions, t.send, () => {
                    actions.replaceChildren();
                    message.textContent = plainText(metrics);
                    sample.open = false;
                    warning.textContent = t["confirm-text"];
                    button(actions, gbT("action-cancel", "Cancel"), () => review(c));
                    button(actions, t.confirm + " · " + audience.recipients, () => act("send"), "primary");
                }, "primary");
            } else if (state === "pending") {
                button(actions, t.approve, () => act("approve"), "primary");
            } else {
                button(actions, t.request, () => act("request"), "primary");
            }
        } catch (error) {
            info.textContent = errorText(error);
        }
    }

    search.placeholder = t.search;
    filter.add(new Option(t.all, ""));
    ["draft", "pending", "approved", "rejected", "sending", "sent"].forEach(key => filter.add(new Option(t[key], key)));
    search.oninput = filter.onchange = render;
    byId("campaign-new-btn").onclick = () => compose();
    byId("cp-refresh").onclick = () => { notice.textContent = ""; reload(); };
    window.openXrmCampaign = slug => compose({}, false, slug);
    window.loadXrmCampaigns = reload;
    const active = () => { if (view.classList.contains("active")) reload(); };
    new MutationObserver(active).observe(view, {attributes: true, attributeFilter: ["class"]});
    active();
})();
