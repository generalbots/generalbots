/*
 * #4083 — pure model for merging two duplicate profiles. Nothing here writes:
 * the comparison sheet (07b_merge_preview_dialog.js) decides when the reviewed
 * choices are complete and only then sends the update and the removal.
 * A field is a conflict only when both records carry a nonempty, different
 * value; notes can be joined and tags are always unioned.
 */
(function () {
    "use strict";

    const scope = window.__peopleScope;
    if (!scope) return;
    const state = scope.state;

    const FIELDS = ["firstName", "lastName", "email", "phone", "company", "title", "notes"];
    const LABELS = {
        firstName: ["people-first-name", "First Name"],
        lastName: ["people-last-name", "Last Name"],
        email: ["people-email", "Email"],
        phone: ["people-phone", "Phone"],
        company: ["people-company", "Company"],
        title: ["people-title", "Title"],
        notes: ["people-notes", "Notes"],
    };

    function text(value) {
        return String(value == null ? "" : value).trim();
    }

    function present(value) {
        return text(value) !== "";
    }

    function normalized(value) {
        return text(value).replace(/\s+/g, " ").toLowerCase();
    }

    function digits(value) {
        return String(value == null ? "" : value).replace(/\D/g, "");
    }

    function fieldValue(contact, field) {
        if (!contact) return "";
        if (field === "phone") return text(contact.phone || contact.mobile || "");
        return text(contact[field]);
    }

    function equivalent(field, left, right) {
        // The same number typed with spaces, dashes or a country prefix is not
        // a conflict; two different numbers always are.
        if (field === "phone") return digits(left) === digits(right);
        return normalized(left) === normalized(right);
    }

    function tagsOf(contact) {
        const tags = contact && Array.isArray(contact.tags) ? contact.tags : [];
        return tags.map(text).filter(Boolean);
    }

    function unionTags(left, right) {
        const tags = tagsOf(left).concat(tagsOf(right));
        return tags.filter(function (tag, index) { return tags.indexOf(tag) === index; });
    }

    function joinNotes(left, right) {
        const first = text(left);
        const second = text(right);
        if (!first) return second;
        if (!second) return first;
        // Keep an identical note once even when the user asks to join both.
        if (normalized(first) === normalized(second)) return first;
        return first + "\n\n" + second;
    }

    function conflicts(keep, duplicate) {
        return FIELDS.map(function (field) {
            return {
                field: field,
                left: fieldValue(keep, field),
                right: fieldValue(duplicate, field),
            };
        }).filter(function (entry) {
            return present(entry.left) && present(entry.right) &&
                !equivalent(entry.field, entry.left, entry.right);
        });
    }

    function label(contact) {
        if (!contact) return "";
        const name = `${contact.firstName || ""} ${contact.lastName || ""}`.trim();
        return name || contact.email || String(contact.id || "");
    }

    function labelWithId(contact) {
        return `${label(contact)} (${String((contact && contact.id) || "")})`;
    }

    function revisionOf(contact) {
        if (!contact) return "";
        const revision = text(contact.updatedAt || contact.updated_at || contact.version);
        if (revision) return revision;
        return JSON.stringify({
            id: contact.id || "",
            fields: FIELDS.map(function (field) { return fieldValue(contact, field); }),
            tags: tagsOf(contact),
        });
    }

    function choicesComplete(keep, duplicate, choices) {
        return conflicts(keep, duplicate).every(function (entry) {
            return !!(choices && choices[entry.field]);
        });
    }

    function previewValue(field, keep, duplicate, choices) {
        const left = fieldValue(keep, field);
        const right = fieldValue(duplicate, field);
        if (present(left) && present(right) && !equivalent(field, left, right)) {
            const choice = choices && choices[field];
            if (choice === "deleted") return { text: right, pending: false };
            if (choice === "joined" && field === "notes") {
                return { text: joinNotes(left, right), pending: false };
            }
            if (choice === "kept") return { text: left, pending: false };
            return { text: "", pending: true };
        }
        return { text: left || right, pending: false };
    }

    function buildMerged(keep, duplicate, choices) {
        const merged = {};
        FIELDS.forEach(function (field) {
            const value = previewValue(field, keep, duplicate, choices);
            merged[field] = value.pending
                ? fieldValue(keep, field)
                : value.text;
        });
        merged.tags = unionTags(keep, duplicate);
        return merged;
    }

    function defaults(keep) {
        const ids = Array.isArray(keep && keep.duplicateIds) ? keep.duplicateIds : [];
        const pool = (state.directoryAll || [])
            .concat(state.secondaryDirectoryAll || [], state.contacts || []);
        return ids.map(function (id) {
            return pool.find(function (contact) { return contact.id === id; });
        }).filter(Boolean);
    }

    const model = {
        FIELDS: FIELDS,
        LABELS: LABELS,
        text: text,
        present: present,
        fieldValue: fieldValue,
        equivalent: equivalent,
        tagsOf: tagsOf,
        unionTags: unionTags,
        joinNotes: joinNotes,
        conflicts: conflicts,
        label: label,
        labelWithId: labelWithId,
        revisionOf: revisionOf,
        choicesComplete: choicesComplete,
        previewValue: previewValue,
        buildMerged: buildMerged,
        defaults: defaults,
    };

    Object.assign(scope, {
        peopleMerge: model,
        mergeConflicts: conflicts,
        joinNotes: joinNotes,
        unionTags: unionTags,
        buildMerged: buildMerged,
    });
})();
