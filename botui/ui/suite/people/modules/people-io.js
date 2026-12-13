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
    const input = find("#adv-search-import-input");
    const trigger = find('[data-action="import"]');
    trigger.onclick = () => input.click();
    input.onchange = async () => {
        const file = input.files[0];
        if (!file) return;
        input.value = "";
        trigger.disabled = true;
        try {
            // Keep the former People CSV header aliases. The server parses all
            // record data, including quoted commas and multiline values.
            const aliases = { firstname: "first_name", lastname: "last_name", title: "job_title", jobtitle: "job_title" };
            const body = (await file.text()).replace(/^[^\r\n]*/, line =>
                line.replace(/(^|,)\s*"?([a-z ]+)"?\s*(?=,|$)/gi, (original, separator, header) => {
                    const key = header.toLowerCase().replace(/\s/g, "");
                    return Object.hasOwn(aliases, key) ? separator + aliases[key] : original;
                }));
            const send = dryRun => api("/api/xrm/contacts/import?dry_run=" + dryRun,
                { method: "POST", body, headers: { "Content-Type": "text/csv" } });
            const summary = data => [
                t("people-workspace-import", "New contacts") + " · " + data.imported,
                t("people-workspace-skipped", "Duplicates") + " · " + data.skipped_duplicates,
                t("people-workspace-errors", "Errors") + " · " + data.errors.length
            ].join(" / ");
            const { data } = await send(true);
            if (!data.imported || !window.GBModal?.confirm) {
                notice(summary(data));
                return;
            }
            const ok = await new Promise(resolve => window.GBModal.confirm(summary(data),
                t("contacts-import-preview", "Preview"), () => resolve(true), () => resolve(false)));
            if (!ok || !root.isConnected) return;
            const report = await send(false);
            notice(summary(report.data));
            if (scope.isContacts()) scope.load(true);
        } catch {
            notice(t("contacts-error-import", "Failed to import contacts"));
        } finally {
            trigger.disabled = false;
        }
    };
})();
