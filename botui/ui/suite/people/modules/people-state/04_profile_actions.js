// #3388 — identify duplicate XRM contacts without merging employee identities.
(() => {
    "use strict";
    const scope = window.__peopleScope;
    if (!scope) return;
    const { state, t, el, button, api, endpoint, displayName, notice } = scope;

    function identityKey(contact) {
        const email = String(contact.email || "").trim().toLowerCase();
        if (email) return "email:" + email;
        const name = [contact.first_name ?? contact.firstName, contact.last_name ?? contact.lastName]
            .map(part => String(part || "").trim().toLowerCase())
            .filter(Boolean).join(" ");
        const phone = String(contact.phone || contact.mobile || "").replace(/\D/g, "");
        return name && phone ? "person:" + name + "|" + phone : null;
    }

    function filledFields(contact) {
        return [contact.first_name ?? contact.firstName, contact.last_name ?? contact.lastName, contact.email,
            contact.phone, contact.mobile, contact.company, contact.job_title ?? contact.title, contact.notes]
            .filter(value => String(value || "").trim()).length;
    }

    function dedupeContacts(list) {
        const groups = new Map();
        for (const contact of list || []) {
            if (!contact) continue;
            const key = identityKey(contact) || contact;
            if (!groups.has(key)) groups.set(key, []);
            groups.get(key).push(contact);
        }
        const items = [];
        const index = new Map();
        for (const group of groups.values()) {
            const primary = group.reduce((best, row) => filledFields(row) > filledFields(best) ? row : best);
            const duplicateIds = [];
            for (const row of group) {
                index.set(row.id, primary.id);
                if (row.id !== primary.id) duplicateIds.push(row.id);
            }
            items.push({ ...primary, duplicateIds });
        }
        return { items, index };
    }

    function renderDuplicates(contact, details) {
        const key = identityKey(contact);
        if (!key) return;
        const duplicates = (state.directoryAll || []).filter(row => row.id !== contact.id && identityKey(row) === key);
        if (!duplicates.length) return;
        const box = el("section", null, "pp-duplicates");
        box.append(el("p", t("people-duplicate-of", "Possible duplicate of {names}", {
            names: duplicates.map(displayName).join(", ")
        })));
        for (const row of duplicates) {
            const review = button([displayName(row), row.email || row.phone || row.mobile, row.company]
                .filter(Boolean).join(" · "), () => scope.showProfile("contact", row.id), "pp-link");
            const merge = button(t("people-merge-duplicate", "Merge duplicate"), () => mergeRecords(contact, row, merge));
            merge.dataset.action = "merge-duplicate";
            box.append(review, merge);
        }
        details.append(box);
    }

    function mergeFields(keep, duplicate) {
        const patch = {};
        for (const key of ["first_name", "last_name", "email", "phone", "mobile", "company", "job_title"]) {
            if (!keep[key] && duplicate[key]) patch[key] = duplicate[key];
        }
        if (duplicate.notes && !keep.notes?.includes(duplicate.notes)) {
            patch.notes = [keep.notes, duplicate.notes].filter(Boolean).join("\n");
        }
        if (duplicate.tags?.length) {
            patch.tags = [...new Set([...(keep.tags || []), ...duplicate.tags].filter(Boolean))];
        }
        return patch;
    }

    async function mergeRecords(keep, duplicate, trigger) {
        if (keep.id === duplicate.id || !window.GBModal?.confirm || trigger.disabled) return;
        trigger.disabled = true;
        const path = id => endpoint("contact") + "/" + encodeURIComponent(id);
        const label = row => displayName(row) + " [" + String(row.id).slice(0, 8) + "]";
        try {
            const confirmed = await window.GBModal.confirm(t("people-merge-confirm",
                "Merge {name} into {keep}? The duplicate record will be deleted.",
                { name: label(duplicate), keep: label(keep) }), t("people-merge-duplicate", "Merge duplicate"));
            if (!confirmed || !trigger.isConnected || state.selected !== keep.id) return;
            // Directory rows omit notes. Re-read both full contacts and refuse a
            // changed match before updating the survivor or deleting anything.
            const [{ data: current }, { data: other }] = await Promise.all([api(path(keep.id)), api(path(duplicate.id))]);
            if (current.id !== keep.id || other.id !== duplicate.id ||
                current.updated_at !== keep.updated_at || other.updated_at !== duplicate.updated_at ||
                !identityKey(current) || identityKey(current) !== identityKey(other)) {
                notice(t("people-workspace-stale", "This profile changed. Reopen it before saving."));
                return;
            }
            const { data } = await api(path(current.id), {
                method: "PUT", headers: { "If-Match": JSON.stringify(current.updated_at) },
                body: JSON.stringify(mergeFields(current, other))
            });
            if (data?.id !== current.id) throw new Error();
            await api(path(other.id), { method: "DELETE" });
            notice(t("people-merge-done", "Duplicate merged."));
            await scope.load();
            if (state.selected === current.id) await scope.showProfile("contact", current.id);
        } catch (error) {
            notice(t("people-merge-failed", "Could not merge the duplicate ({reason}).", {
                reason: error.status || t("app-service-unavailable", "Service unavailable")
            }));
        } finally {
            trigger.disabled = false;
        }
    }

    Object.assign(scope, { identityKey, dedupeContacts, renderDuplicates });
})();
