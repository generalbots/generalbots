"use strict";
(function () {
    function labels() {
        const gbT = window.gbT || ((key, fallback) => fallback);
        return {
            "heading": gbT("xrm-auto-heading", "Contact harvesting"),
            "summary": gbT("xrm-auto-summary", "Scan public pages, review proposed contacts and prepare follow-up tasks."),
            "urls": gbT("xrm-auto-urls", "Public URLs · one per line"),
            "limit": gbT("xrm-auto-limit", "Enter up to 25 public HTTP or HTTPS URLs without credentials."),
            "lane": gbT("xrm-auto-lane", "Route to"),
            "auto": gbT("xrm-auto-auto", "Detect automatically"),
            "capital": gbT("xrm-auto-capital", "Capital"),
            "grant": gbT("xrm-auto-grant", "Grant"),
            "credit": gbT("xrm-auto-credit", "Credit"),
            "programme": gbT("xrm-auto-programme", "Programme"),
            "perk": gbT("xrm-auto-perk", "Perk"),
            "media": gbT("xrm-auto-media", "Media"),
            "distribution": gbT("xrm-auto-distribution", "Distribution"),
            "lead": gbT("xrm-auto-lead", "Lead"),
            "preview": gbT("xrm-auto-preview", "Preview harvest"),
            "stop": gbT("xrm-auto-stop", "Stop"),
            "results": gbT("xrm-auto-results", "Scan results"),
            "empty": gbT("xrm-auto-empty", "Preview a page to see its public contacts and proposed follow-up."),
            "running": gbT("xrm-auto-running", "Scanning"),
            "stopped": gbT("xrm-auto-stopped", "Scan stopped"),
            "complete": gbT("xrm-auto-complete", "Scan complete"),
            "failed": gbT("xrm-auto-failed", "Request failed. Check the source and your access, then try again."),
            "conflict": gbT("xrm-auto-conflict", "Page changed since preview. Scan again before saving."),
            "retry": gbT("xrm-auto-retry", "Scan again"),
            "save": gbT("xrm-auto-save", "Save and queue"),
            "explain": gbT("xrm-auto-explain", "Saves the programme, first email if available and a follow-up task. Nothing is sent."),
            "no-email": gbT("xrm-auto-no-email", "No public email found"),
            "saved": gbT("xrm-auto-saved", "Saved to XRM"),
            "prepare": gbT("xrm-auto-prepare", "Prepare human review"),
            "review": gbT("xrm-auto-review", "Open review queue"),
            "ready": gbT("xrm-auto-ready", "Ready for review"),
            "skipped": gbT("xrm-auto-skipped", "Already submitted"),
            "missing": gbT("xrm-auto-missing", "Missing profile fields"),
            "prompts": gbT("xrm-auto-prompts", "Review prompts"),
            "guide": gbT("xrm-auto-guide", "These branch instructions guide reviewers. Scanning and form mapping use fixed rules."),
            "hunt": gbT("xrm-auto-hunt", "Harvesting"),
            "system": gbT("xrm-auto-system", "General"),
            "form": gbT("xrm-auto-form", "Form mapping"),
            "save-prompt": gbT("xrm-auto-save-prompt", "Publish version"),
            "reload": gbT("xrm-auto-reload", "Reload saved"),
            "readonly": gbT("xrm-auto-readonly", "Only a branch administrator can publish changes."),
            "version": gbT("xrm-auto-version", "Version"),
            "changed": gbT("xrm-auto-changed", "Another editor published changes. Copy your draft before reloading."),
            "published": gbT("xrm-auto-published", "Version published"),
            "loading": gbT("xrm-auto-loading", "Loading…"),
            "pending": gbT("xrm-auto-pending", "Saving…"),
            "mapping": gbT("xrm-auto-mapping", "Mapping fields…"),
            "dirty": gbT("xrm-auto-dirty", "Unpublished changes"),
            "draft": gbT("xrm-auto-draft", "Prompt instructions"),
            "queue": gbT("xrm-auto-queue", "Follow-up tasks"),
            "queue-empty": gbT("xrm-auto-queue-empty", "No open form tasks."),
            "refresh": gbT("xrm-auto-refresh", "Refresh"),
            "reset": gbT("xrm-auto-reset", "Clear results")
        };
    }

    function add(parent, tag, text, cls) {
        const el = document.createElement(tag);
        if (cls) el.className = cls;
        if (text) el.textContent = text;
        parent.append(el);
        return el;
    }

    function action(parent, text, fn, primary = false) {
        const btn = add(parent, "button", text, primary ? "btn-primary" : "btn-secondary");
        btn.type = "button";
        btn.addEventListener("click", fn);
        return btn;
    }

    function status(parent) {
        const el = add(parent, "span", "", "xa-status");
        el.setAttribute("role", "status");
        el.setAttribute("aria-live", "polite");
        return el;
    }

    async function api(path, body, method = body ? "POST" : "GET", signal) {
        const headers = { "Content-Type": "application/json" };
        const csrf = document.cookie.match(/(?:^|;\s*)csrf_token=([^;]+)/);
        if (csrf && method !== "GET") headers["X-CSRF-Token"] = decodeURIComponent(csrf[1]);
        const request = window.GBSession?.fetch?.bind(window.GBSession) || fetch;
        const response = await request("/api/xrm/" + path, {
            method, signal, credentials: "same-origin", cache: "no-store",
            headers,
            body: JSON.stringify(body)
        });
        if (!response.ok) throw Object.assign(new Error(), { status: response.status });
        return response.json();
    }

    function prompts(parent, t) {
        const card = add(parent, "section", "", "xa-card");
        add(card, "h3", t.prompts);
        add(card, "p", t.guide);
        const select = add(card, "select");
        select.setAttribute("aria-label", t.prompts);
        const drafts = new Map();
        for (const slug of ["hunt", "system", "form"]) {
            add(select, "option", t[slug]).value = slug;
        }
        select.value = "hunt";
        const body = add(card, "textarea");
        body.rows = 8;
        body.maxLength = 16000;
        body.setAttribute("aria-label", t.draft);
        const info = status(card);
        const actions = add(card, "div", "", "xa-row");
        const save = action(actions, t["save-prompt"], () => request(true), true);
        const reload = action(actions, t.reload, () => request(false));
        const current = () => drafts.get(select.value);

        function sync(message) {
            const item = current();
            const dirty = item && item.body !== body.value;
            body.readOnly = !item || !item.can_edit;
            save.disabled = body.readOnly || !dirty || !body.value.trim();
            info.textContent = [
                item && t.version + " " + item.version,
                item && !item.can_edit && t.readonly,
                dirty && t.dirty,
                message
            ].filter(Boolean).join(" · ");
        }

        async function request(publish) {
            select.disabled = save.disabled = reload.disabled = body.disabled = true;
            info.textContent = publish ? t.pending : t.loading;
            const slug = select.value;
            const previous = current();
            try {
                const record = await api("prompts/" + slug, publish ?
                    { body: body.value, version: previous.version } : undefined, publish ? "PUT" : "GET");
                if (publish && (!record || record.source !== "branch" || !record.can_edit
                    || !(record.version > previous.version) || record.body !== body.value)) {
                    throw Object.assign(new Error(), { status: 409 });
                }
                drafts.set(slug, { ...record, draft: record.body });
                body.value = record.body;
                sync(publish ? t.published : "");
            } catch (error) {
                sync(error.status === 409 ? t.changed : t.failed);
            } finally {
                select.disabled = reload.disabled = body.disabled = false;
            }
        }

        select.onchange = () => {
            body.value = current()?.draft || "";
            if (current()) sync();
            else request(false);
        };
        body.oninput = () => {
            const item = current();
            if (item) item.draft = body.value;
            sync();
        };
        request(false);
    }

    function queue(parent, t) {
        const card = add(parent, "section", "", "xa-card");
        const header = add(card, "div", "", "xa-row");
        add(header, "h3", t.queue);
        const refresh = action(header, t.refresh, load);
        action(header, t.review, () => window.openXrmView("tasks"));
        const info = status(card);
        const list = add(card, "div", "", "xa-list");
        let generation = 0;
        const pending = new Set();

        async function load() {
            const token = ++generation;
            refresh.disabled = true;
            list.replaceChildren();
            info.textContent = t.loading;
            try {
                const rows = await api("tasks?type=form&status=open");
                if (token !== generation) return;
                info.textContent = rows.length ? String(rows.length) : t["queue-empty"];
                for (const task of rows) {
                    const row = add(list, "div", "", "xa-task");
                    add(row, "strong", task.title);
                    add(row, "p", task.payload?.url);
                    if (!task.payload?.url) continue;
                    const btn = action(row, t.prepare, async () => {
                        if (pending.has(task.id)) return;
                        pending.add(task.id);
                        btn.disabled = true;
                        info.textContent = t.mapping;
                        try {
                            const result = await api("autopilot/step", {
                                task_id: task.id, requires_human: true
                            });
                            await load();
                            const fields = result.field_map?.missing_facts || [];
                            info.textContent = result.skipped ? t.skipped : t.ready +
                                (fields.length ? " · " + t.missing + " " + fields.join(", ") : "");
                        } catch {
                            await load();
                            info.textContent = t.failed;
                        } finally {
                            pending.delete(task.id);
                            btn.disabled = false;
                        }
                    });
                }
            } catch {
                if (token === generation) info.textContent = t.failed;
            } finally {
                if (token === generation) refresh.disabled = false;
            }
        }
        load();
        return load;
    }

    function sources(value) {
        const urls = new Set();
        for (const line of value.split(/\r?\n/)) {
            if (!line.trim()) continue;
            const url = new URL(line.trim());
            if (!["http:", "https:"].includes(url.protocol) || url.username || url.password) {
                throw new Error();
            }
            url.hash = "";
            urls.add(url.href);
        }
        if (!urls.size || urls.size > 25) throw new Error();
        return [...urls];
    }

    function harvest(root, parent, t, reloadQueue) {
        const card = add(parent, "section", "", "xa-card");
        add(card, "h2", t.heading);
        add(card, "p", t.summary);
        const urls = add(add(card, "label", t.urls), "textarea");
        urls.rows = 4;
        urls.spellcheck = false;
        urls.placeholder = "https://example.org/contact";
        const controls = add(card, "div", "", "xa-row");
        const route = add(add(controls, "label", t.lane), "select");
        const lanes = ["auto", "capital", "grant", "credit", "programme", "perk", "media", "distribution", "lead"];
        for (const lane of lanes) add(route, "option", t[lane]).value = lane;
        route.value = "auto";
        const preview = action(controls, t.preview, run, true);
        const stop = action(controls, t.stop, () => controller?.abort());
        stop.hidden = true;
        const progress = status(card);
        const results = add(parent, "section", "", "xa-card");
        const header = add(results, "div", "", "xa-row");
        add(header, "h3", t.results);
        const clear = action(header, t.reset, reset);
        const list = add(results, "div", "", "xa-list");
        let controller;
        let writes = 0;

        function reset() {
            list.replaceChildren();
            add(list, "p", t.empty);
            clear.hidden = true;
            progress.textContent = "";
        }

        function busy() {
            preview.disabled = clear.disabled = Boolean(controller || writes);
            stop.hidden = !controller;
            route.disabled = urls.disabled = Boolean(controller);
        }

        async function scan(row, url, lane, signal) {
            row.replaceChildren();
            add(row, "p", url);
            const message = status(row);
            message.textContent = t.running;
            const retry = () => {
                writes++;
                busy();
                scan(row, url, lane).finally(() => { writes--; busy(); });
            };
            try {
                const { proposal } = await api("hunt/dry-run", { url }, "POST", signal);
                const selected = lane === "auto" ? proposal.lane : lane;
                message.textContent = "";
                add(row, "strong", proposal.title);
                add(row, "p", [t[selected] || selected, proposal.vendor, proposal.task.title].join(" · "));
                add(row, "div", proposal.emails.map(item => item.email).join(", ") || t["no-email"], "xa-email");
                for (const [network, links] of Object.entries(proposal.socials || {})) {
                    add(row, "p", network + " · " + links.join(", "));
                }
                const explain = add(row, "p", t.explain);
                const save = action(row, t.save, async () => {
                    writes++;
                    busy();
                    save.disabled = true;
                    message.textContent = t.pending;
                    try {
                        const applied = await api("hunt/apply", { url, lane: selected, confirm: true, expected_proposal: proposal });
                        if (!applied || applied.written !== true || !applied.run_id || applied.status !== "applied") {
                            throw Object.assign(new Error(), { status: 409 });
                        }
                        message.textContent = t.saved + " · " + String(applied.run_id).slice(0, 8);
                        explain.remove();
                        save.remove();
                        await reloadQueue();
                    } catch (error) {
                        if (error.status === 409) {
                            message.textContent = t.conflict;
                            save.remove();
                            action(row, t.retry, retry);
                        } else {
                            message.textContent = t.failed;
                            save.disabled = false;
                        }
                    } finally {
                        writes--;
                        busy();
                    }
                }, true);
                return true;
            } catch {
                message.textContent = signal?.aborted ? t.stopped : t.failed;
                action(row, t.retry, retry);
                return false;
            }
        }

        async function run() {
            let batch;
            try {
                batch = sources(urls.value);
            } catch {
                progress.textContent = t.limit;
                urls.focus();
                return;
            }
            list.replaceChildren();
            clear.hidden = false;
            controller = new AbortController();
            root.__xrmAutomationController = controller;
            busy();
            let count = 0;
            try {
                for (const url of batch) {
                    if (controller.signal.aborted || !root.isConnected) break;
                    progress.textContent = t.running + " · " + (list.children.length + 1) + " / " + batch.length;
                    const row = add(list, "article", "", "xa-task");
                    if (await scan(row, url, route.value, controller.signal)) count++;
                }
                progress.textContent = (controller.signal.aborted ? t.stopped : t.complete) +
                    " · " + count + " / " + batch.length;
            } finally {
                if (root.__xrmAutomationController === controller) root.__xrmAutomationController = null;
                controller = null;
                busy();
            }
        }
        reset();
    }

    window.loadXrmAutomation = function (scopeRoot) {
        const root = scopeRoot && scopeRoot.querySelector
            ? scopeRoot.querySelector("#xrm-automation-view")
            : document.getElementById("xrm-automation-view");
        if (!root) return;
        if (!root.__xrmAutomationDisposeRegistered && scopeRoot) {
            root.__xrmAutomationDisposeRegistered = true;
            (scopeRoot.__xrmViewDisposers || (scopeRoot.__xrmViewDisposers = [])).push(function () {
                if (root.__xrmAutomationController) root.__xrmAutomationController.abort();
                root.reloadQueue = null;
            });
        }
        if (root.reloadQueue) return root.reloadQueue();
        const t = labels();
        const grid = add(root, "div", "", "xa-grid");
        const main = add(grid, "div", "", "xa-stack");
        const side = add(grid, "div", "", "xa-stack");
        prompts(side, t);
        root.reloadQueue = queue(side, t);
        harvest(root, main, t, root.reloadQueue);
    };
})();
