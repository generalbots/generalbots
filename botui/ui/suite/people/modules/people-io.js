(() => {
    "use strict";
    const scope = window.__peopleScope;
    const { root, find, t, request, api, notice, contactsQuery } = scope;
    async function download(format, button) {
        button.disabled = true;
        try {
            const response = await request("/api/people/export." + format + "?" + contactsQuery());
            if (!response.ok || response.redirected || /text\/html/.test(response.headers.get("Content-Type"))) throw new Error();
            const url = URL.createObjectURL(await response.blob());
            const link = document.createElement("a");
            link.href = url;
            link.download = "contacts." + format;
            root.append(link);
            link.click();
            link.remove();
            setTimeout(() => URL.revokeObjectURL(url), 1000);
            notice(t("contacts-success-exported", "Contacts exported successfully"));
        } catch {
            notice(t("contacts-error-export", "Failed to export contacts"));
        } finally {
            button.disabled = false;
        }
    }
    for (const button of root.querySelectorAll("[data-export]")) {
        button.onclick = () => download(button.dataset.export, button);
    }
    // Retain the original CSV records for server validation, including quoted
    // commas and line breaks. Read identity fields only for the review queue.
    function csvRows(text) {
        const rows = [];
        let cells = [], value = "", quoted = false, start = 0, line = 1, firstLine = 1;
        for (let i = 0; i <= text.length; i++) {
            const ch = text[i];
            if (ch === '"') {
                if (quoted && text[i + 1] === '"') {
                    value += '"';
                    i++;
                } else quoted = !quoted;
            } else if (ch === "," && !quoted) {
                cells.push(value.trim());
                value = "";
            } else if (!quoted && (ch === "\n" || ch === "\r" || i === text.length)) {
                const raw = text.slice(start, i);
                if (raw.trim()) rows.push({ raw, line: firstLine, cells: [...cells, value.trim()] });
                if (ch === "\r" && text[i + 1] === "\n") i++;
                start = i + 1;
                firstLine = ++line;
                cells = [];
                value = "";
            } else {
                value += ch;
                if (ch === "\n") line++;
            }
        }
        if (quoted) throw new Error();
        return rows;
    }

    // XRM's server-side duplicate check covers email. Check phone-only
    // identities against the unfiltered directory, even beyond the first page.
    async function knownPhones() {
        const keys = new Set();
        let offset = 0;
        while (root.isConnected) {
            const { data, total } = await api("/api/people/directory?limit=500&offset=" + offset);
            if (!Array.isArray(data) || !data.length) break;
            for (const row of data) {
                const key = scope.identityKey(row);
                if (key) keys.add(key);
            }
            offset += data.length;
            if (offset >= total) break;
        }
        return keys;
    }

    async function prepareImport(text) {
        const aliases = { firstname: "first_name", lastname: "last_name", title: "job_title", jobtitle: "job_title" };
        const [header, ...rows] = csvRows(text.replace(/^\uFEFF/, ""));
        if (!header || !rows.length) throw new Error();
        const fields = header.cells.map(name => {
            const key = name.toLowerCase().replace(/\s/g, "");
            return Object.hasOwn(aliases, key) ? aliases[key] : name.toLowerCase();
        });
        const keys = new Set();
        const accepted = [], review = [];
        let phones, duplicates = 0;
        for (const row of rows) {
            const contact = Object.fromEntries(fields.map((field, index) => [field, row.cells[index]]));
            const key = scope.identityKey(contact);
            if (!key) {
                review.push(row);
                continue;
            }
            if (key.startsWith("person:") && !phones) phones = await knownPhones();
            if (keys.has(key) || phones?.has(key)) {
                duplicates++;
                continue;
            }
            keys.add(key);
            accepted.push(row);
        }
        const csvHeader = fields.map(name => '"' + name.replace(/"/g, '""') + '"').join(",");
        const body = [csvHeader, ...accepted.map(row => row.raw)].join("\r\n");
        return { accepted, review, duplicates, body };
    }

    const reviewBox = find("#people-import-review");
    function showReview(batch, errors) {
        const rows = [...batch.review];
        for (const [index] of errors) {
            const row = batch.accepted[index - 1];
            if (row) rows.push(row);
        }
        reviewBox.replaceChildren();
        reviewBox.hidden = !rows.length || !scope.isContacts();
        if (!rows.length) return;
        const { el, button } = scope;
        reviewBox.append(el("h3", t("people-import-review-title", "Imports to review")));
        if (!errors.length) reviewBox.append(el("p", t("people-import-review-desc",
            "These rows have no email or phone, so they cannot be matched or de-duplicated. Add them manually.")));
        const list = el("ul");
        for (const row of rows.slice(0, 20)) {
            list.append(el("li", t("people-import-review-row", "Line {line}: {values}", {
                line: row.line, values: row.cells.filter(Boolean).join(" · ").slice(0, 160)
            })));
        }
        reviewBox.append(list, button(t("people-import-review-dismiss", "Dismiss"), () => {
            reviewBox.replaceChildren();
            reviewBox.hidden = true;
        }));
    }

    const input = find("#adv-search-import-input");
    const trigger = find('[data-action="import"]');
    trigger.onclick = () => input.click();
    input.onchange = async () => {
        const file = input.files[0];
        if (!file) return;
        input.value = "";
        trigger.disabled = true;
        try {
            const batch = await prepareImport(await file.text());
            if (!root.isConnected || !scope.isContacts()) return;
            const send = dryRun => api("/api/xrm/contacts/import?dry_run=" + dryRun,
                { method: "POST", body: batch.body, headers: { "Content-Type": "text/csv" } });
            const summary = data => [
                t("people-workspace-import", "New contacts") + " · " + data.imported,
                t("people-workspace-skipped", "Duplicates") + " · " + (data.skipped_duplicates + batch.duplicates),
                t("people-import-review-title", "Imports to review") + " · " + (batch.review.length + data.errors.length)
            ].join(" / ");
            const { data } = batch.accepted.length ? await send(true) :
                { data: { imported: 0, skipped_duplicates: 0, errors: [] } };
            if (!root.isConnected || !scope.isContacts()) return;
            showReview(batch, data.errors);
            if (!data.imported || !window.GBModal?.confirm) {
                notice(summary(data));
                return;
            }
            const ok = await window.GBModal.confirm(summary(data), t("contacts-import-preview", "Preview"));
            if (!ok || !root.isConnected || !scope.isContacts()) return;
            const report = (await send(false)).data;
            showReview(batch, report.errors);
            notice(t("people-import-summary", "Imported {imported}, skipped {duplicates} duplicates, {review} need review.", {
                imported: report.imported, duplicates: report.skipped_duplicates + batch.duplicates,
                review: batch.review.length + report.errors.length
            }));
            if (scope.isContacts()) scope.load(true);
        } catch {
            notice(t("contacts-error-import", "Failed to import contacts"));
        } finally {
            trigger.disabled = false;
        }
    };
})();
