/*
 * #4114 — relationship-history data engine.
 *
 * Explicit identities only: an event joins the timeline when it carries the
 * profile id (or an id explicitly bound to it), never because a name or e-mail
 * looks similar. Roles and organizations come from the event's own stamp or a
 * date-effective membership; the current employer never relabels an old event.
 * The view half lives in 06b_relationship_history_view.js.
 */
(function () {
    "use strict";

    const scope = window.__peopleScope;
    if (!scope) return;
    const SOURCE_ORDER = ["xrm", "tickets", "calendar", "marketing"];
    const OUTSTANDING = ["open", "pending", "scheduled", "in_progress", "waiting", "new", "planned"];
    const CONFIRMED = ["completed", "done", "resolved", "closed", "accepted", "attended",
        "sent", "delivered", "opened", "clicked"];

    function text(value) {
        if (value === null || value === undefined) return "";
        return String(value).trim();
    }

    function pick(object, names) {
        if (!object || typeof object !== "object") return "";
        for (const name of names) {
            const value = text(object[name]);
            if (value) return value;
        }
        return "";
    }

    function time(value) {
        if (value === null || value === undefined || value === "") return null;
        if (typeof value === "number" && isFinite(value)) return value < 1e12 ? value * 1000 : value;
        const parsed = new Date(value).getTime();
        return isNaN(parsed) ? null : parsed;
    }

    function identitySet(contact) {
        const ids = new Set();
        if (!contact) return ids;
        [contact.id].concat(contact.duplicateIds || [], contact.identity_ids || [], contact.identityIds || [])
            .forEach(function (id) { const value = text(id); if (value) ids.add(value); });
        const sources = contact.source_identities || contact.sourceIdentities || [];
        (Array.isArray(sources) ? sources : []).forEach(function (item) {
            [item && item.id, item && item.contact_id, item && item.contactId]
                .forEach(function (id) { const value = text(id); if (value) ids.add(value); });
        });
        return ids;
    }

    function membershipList(contact) {
        if (!contact) return [];
        const fields = contact.customFields || contact.custom_fields || {};
        const lists = [
            contact.memberships, contact.relationship_history, contact.relationshipHistory,
            fields.memberships, fields.relationship_history, fields.relationshipHistory,
            fields.roles, fields.role_history,
        ];
        for (const list of lists) if (Array.isArray(list)) return list;
        return [];
    }

    function contactMemberships(contact) {
        const owner = text(contact && contact.id);
        return membershipList(contact).map(function (raw) {
            if (!raw || typeof raw !== "object" || raw.restricted === true || raw.is_restricted === true) return null;
            const visibility = text(raw.visibility).toLowerCase();
            if (visibility === "hr" || visibility === "private") return null;
            const id = pick(raw, ["id", "membership_id", "membershipId"]) ||
                ("membership:" + owner + ":" + pick(raw, ["role", "title"]));
            return {
                id: id,
                personId: pick(raw, ["person_id", "personId", "contact_id", "contactId"]),
                organizationId: pick(raw, ["organization_id", "organizationId", "account_id", "accountId"]),
                organizationName: pick(raw, ["organization_name", "organizationName", "account_name", "accountName", "company"]),
                role: pick(raw, ["role", "title", "job_title", "jobTitle"]),
                validFrom: time(pick(raw, ["valid_from", "validFrom", "from", "start"])),
                validTo: time(pick(raw, ["valid_to", "validTo", "to", "end"])),
            };
        }).filter(Boolean);
    }

    function covers(membership, at) {
        if (at === null) return true;
        if (membership.validFrom !== null && membership.validFrom > at) return false;
        if (membership.validTo !== null && membership.validTo < at) return false;
        return true;
    }

    function unwrap(raw, source) {
        if (!raw || typeof raw !== "object") return raw;
        if (raw.event_contact && raw.event) {
            return Object.assign({}, raw.event, {
                contact_id: raw.event_contact.contact_id,
                role: raw.event_contact.role,
                response_status: raw.event_contact.response_status,
            });
        }
        if (source === "calendar" && raw.event && !raw.start_time) {
            return Object.assign({}, raw.event, { contact_id: pick(raw, ["contact_id", "contactId"]) });
        }
        return raw;
    }

    function personIds(raw) {
        const ids = [];
        function add(value) { const id = text(value); if (id && ids.indexOf(id) < 0) ids.push(id); }
        function list(value) { return Array.isArray(value) ? value : []; }
        [raw.contact_id, raw.contactId, raw.person_id, raw.personId, raw.requester_id, raw.requesterId].forEach(add);
        list(raw.person_ids || raw.personIds).forEach(add);
        list(raw.attendees).forEach(function (a) { if (a) add(a.contact_id || a.contactId || a.person_id); });
        list(raw.recipients).forEach(function (a) { if (a) add(a.contact_id || a.contactId); });
        return ids;
    }

    function safeUrl(value) {
        const url = text(value);
        return /^(https?:\/\/|\/(?!\/)|#)/i.test(url) ? url : "";
    }

    function defaultSourceUrl(origin, originId, ids) {
        const person = ids.length ? encodeURIComponent(ids[0]) : "";
        if (origin === "tickets") return "/#tickets?ticket=" + encodeURIComponent(originId);
        if (origin === "calendar") return "/#calendar?event=" + encodeURIComponent(originId);
        if (person) return "/#xrm/contacts/" + person + "?activity=" + encodeURIComponent(originId);
        return "";
    }

    function normalizeRecord(rawSource, source) {
        const raw = unwrap(rawSource, source);
        if (!raw || typeof raw !== "object") return null;
        const origin = pick(raw, ["origin", "source_system", "sourceSystem"]) || source;
        let originId = pick(raw, ["origin_id", "originId", "external_id", "externalId", "id"]);
        if (source === "marketing") originId = (originId || "") + "#" + (raw.sequence === undefined ? "0" : text(raw.sequence));
        if (!originId) return null;
        const ids = personIds(raw);
        const at = time(pick(raw, ["at", "occurred_at", "occurredAt", "created_at", "createdAt",
            "start_time", "startTime"]));
        let dueAt = time(pick(raw, ["due_at", "dueAt", "due_date", "dueDate", "end_time", "endTime"]));
        if (dueAt === null && source === "calendar") dueAt = at;
        const status = pick(raw, ["status", "response_status", "responseStatus", "state"]).toLowerCase();
        const kind = pick(raw, ["kind", "activity_type", "activityType", "record_type", "recordType", "type"]) || source;
        const fields = raw.custom_fields || raw.customFields || {};
        const future = at !== null && at > Date.now();
        let outstanding = raw.outstanding === true || OUTSTANDING.indexOf(status) >= 0 ||
            (source === "calendar" && future && ["cancelled", "declined"].indexOf(status) < 0);
        let confirmed = raw.confirmed === true || (!outstanding && CONFIRMED.indexOf(status) >= 0);
        if (raw.completed_at || raw.completedAt) {
            confirmed = true;
            outstanding = false;
        } else if (raw.due_date || raw.dueDate) {
            outstanding = true;
        }
        return {
            key: origin + "/" + originId,
            origin: origin,
            originId: originId,
            kind: kind,
            at: at,
            dueAt: dueAt,
            status: status,
            outstanding: outstanding,
            confirmed: confirmed,
            subject: pick(raw, ["subject", "title", "name", "ticket_number", "ticketNumber"]),
            description: pick(raw, ["description", "body", "summary", "notes"]),
            organizationId: pick(raw, ["organization_id", "organizationId", "account_id", "accountId"]),
            organizationName: pick(raw, ["organization_name", "organizationName", "account_name", "accountName"]) ||
                pick(fields, ["organization_name", "organizationName", "account_name", "accountName"]),
            role: pick(raw, ["role", "job_title", "jobTitle"]) || pick(fields, ["role", "job_title", "jobTitle"]),
            relationId: pick(raw, ["relation_id", "relationId", "membership_id", "membershipId"]) ||
                pick(fields, ["relation_id", "relationId", "membership_id", "membershipId"]),
            mirrorKey: pick(raw, ["mirror_key", "mirrorKey", "canonical_id", "canonicalId"]),
            sourceUrl: safeUrl(pick(raw, ["source_url", "sourceUrl", "url"])) ||
                defaultSourceUrl(origin, originId, ids),
            personIds: ids,
        };
    }

    function belongsTo(event, ids) {
        return event.personIds.some(function (id) { return ids.has(id); });
    }

    function sourceRank(origin) {
        const at = SOURCE_ORDER.indexOf(origin);
        return at < 0 ? SOURCE_ORDER.length : at;
    }

    function sameShape(left, right) {
        return [left.at, left.status, left.organizationName, left.role].join("|") ===
            [right.at, right.status, right.organizationName, right.role].join("|");
    }

    function dedupeEvents(events) {
        const byKey = new Map();
        let collapsed = 0;
        events.forEach(function (event) {
            const existing = byKey.get(event.key);
            if (!existing) { byKey.set(event.key, event); return; }
            const keep = sourceRank(event.origin) < sourceRank(existing.origin) ? event : existing;
            const drop = keep === event ? existing : event;
            keep.mirrors = (keep.mirrors || []).concat(drop.mirrors || [], [drop.key]);
            if (!sameShape(keep, drop)) keep.conflict = true;
            keep.outstanding = keep.outstanding || drop.outstanding;
            keep.confirmed = keep.confirmed || drop.confirmed;
            byKey.set(event.key, keep);
            collapsed += 1;
        });
        const byMirror = new Map();
        const singles = [];
        byKey.forEach(function (event) {
            if (!event.mirrorKey) { singles.push(event); return; }
            const group = byMirror.get(event.mirrorKey) || [];
            group.push(event);
            byMirror.set(event.mirrorKey, group);
        });
        let conflicts = 0;
        byMirror.forEach(function (group) {
            group.sort(function (a, b) { return sourceRank(a.origin) - sourceRank(b.origin); });
            const keep = group[0];
            const rest = group.slice(1);
            collapsed += rest.length;
            if (rest.some(function (event) { return !sameShape(keep, event); })) {
                keep.conflict = true;
                conflicts += 1;
            }
            keep.mirrors = (keep.mirrors || []).concat(rest.map(function (event) { return event.key; }));
            keep.crossSource = true;
            keep.mirrorCount = new Set(group.map(function (event) { return event.origin; })).size;
            keep.outstanding = group.some(function (event) { return event.outstanding; });
            keep.confirmed = group.some(function (event) { return event.confirmed; });
            singles.push(keep);
        });
        return { items: singles, collapsed: collapsed, conflicts: conflicts };
    }

    function resolveRelation(event, memberships, ids) {
        const relevant = memberships.filter(function (membership) {
            return !membership.personId || ids.has(membership.personId);
        });
        if (event.relationId) {
            const relation = relevant.find(function (membership) { return membership.id === event.relationId; });
            return relation && covers(relation, event.at)
                ? { code: "ok", membership: relation }
                : { code: "out-of-range", membership: null };
        }
        if (event.at === null) return { code: "undated", membership: null };
        const active = relevant.filter(function (membership) { return covers(membership, event.at); });
        if (active.length > 1) return { code: "concurrent", memberships: active };
        if (active.length === 1) return { code: "ok", membership: active[0] };
        return { code: "none", membership: null };
    }

    function describeEntry(entry) {
        const relation = entry.relation || { code: "none" };
        let role = entry.role || "";
        let organizationName = entry.organizationName || "";
        if (relation.code === "concurrent") {
            role = (relation.memberships || []).map(function (m) { return m.role; }).filter(Boolean).join(" + ");
            organizationName = (relation.memberships || []).map(function (m) {
                return m.organizationName;
            }).filter(Boolean).join(" + ");
            entry.relationCode = "concurrent";
        } else {
            const membership = relation.membership || {};
            role = role || membership.role || "";
            organizationName = organizationName || membership.organizationName || "";
            entry.relationCode = relation.code;
        }
        entry.roleName = role;
        entry.organizationName = organizationName;
        return entry;
    }

    function buildHistory(input) {
        const contact = (input && input.contact) || {};
        const ids = identitySet(contact);
        const memberships = (input && input.memberships) || contactMemberships(contact);
        const records = (input && input.records) || {};
        const errors = (input && input.errors) || {};
        const sources = [];
        const rawEvents = [];
        let unlinked = 0;
        SOURCE_ORDER.forEach(function (source) {
            const list = Array.isArray(records[source]) ? records[source] : [];
            sources.push({
                id: source, count: list.length,
                status: errors[source] ? "error" : "ok",
                error: errors[source] ? text(errors[source]) : "",
            });
            list.forEach(function (raw) {
                const event = normalizeRecord(raw, source);
                if (!event) return;
                if (!belongsTo(event, ids)) { unlinked += 1; return; }
                rawEvents.push(event);
            });
        });
        const deduped = dedupeEvents(rawEvents);
        const entries = deduped.items.map(function (event) {
            event.relation = resolveRelation(event, memberships, ids);
            return describeEntry(event);
        });
        entries.sort(function (a, b) {
            if (a.at === null && b.at === null) return String(a.key).localeCompare(String(b.key));
            if (a.at === null) return 1;
            if (b.at === null) return -1;
            return a.at - b.at;
        });
        const dated = entries.filter(function (entry) { return entry.at !== null; });
        const confirmed = dated.filter(function (entry) { return entry.confirmed; });
        const latest = confirmed.length ? confirmed[confirmed.length - 1] : null;
        const open = entries.filter(function (entry) { return entry.outstanding; });
        open.sort(function (a, b) {
            const left = a.dueAt === null ? a.at : a.dueAt;
            const right = b.dueAt === null ? b.at : b.dueAt;
            if (left === null && right === null) return 0;
            if (left === null) return 1;
            if (right === null) return -1;
            return left - right;
        });
        const organizations = [];
        entries.forEach(function (entry) {
            const value = entry.organizationId || entry.organizationName;
            if (value && organizations.indexOf(value) < 0) organizations.push(value);
        });
        const failed = sources.filter(function (source) { return source.status === "error"; });
        return {
            contactId: text(contact.id),
            entries: entries,
            latest: latest,
            next: open[0] || null,
            organizations: organizations,
            sources: sources,
            memberships: memberships,
            collapsed: deduped.collapsed,
            conflicts: deduped.conflicts,
            unlinked: unlinked,
            coverage: { partial: failed.length > 0, failed: failed.map(function (source) { return source.id; }) },
        };
    }

    function filterEntries(entries, filters) {
        const active = filters || {};
        return (entries || []).filter(function (entry) {
            const org = entry.organizationId || entry.organizationName || "";
            if (active.organization && active.organization !== "all") {
                if (active.organization === "__none__" ? org !== "" : org !== active.organization) return false;
            }
            if (active.source && active.source !== "all" && entry.origin !== active.source) return false;
            if (active.outstanding && !entry.outstanding) return false;
            return true;
        });
    }

    window.GBPeopleHistory = {
        SOURCE_ORDER: SOURCE_ORDER,
        identitySet: identitySet,
        contactMemberships: contactMemberships,
        normalizeRecord: normalizeRecord,
        dedupeEvents: dedupeEvents,
        resolveRelation: resolveRelation,
        buildHistory: buildHistory,
        filterEntries: filterEntries,
    };
    scope.buildRelationshipHistory = buildHistory;
})();
