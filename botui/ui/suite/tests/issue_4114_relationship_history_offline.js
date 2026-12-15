#!/usr/bin/env node
"use strict";

/*
 * #4114 — People relationship history, offline regression.
 *
 * The two People history modules run in a VM with a stub shell. The fixtures
 * model the issue scenario: a past North role, a current South role, an
 * appointment, a support case, an open follow-up at North, a namesake, a
 * duplicate row and a cross-source mirror. No network, no browser, no server.
 *
 * Run: node botui/ui/suite/tests/issue_4114_relationship_history_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const SUITE = path.resolve(ROOT, "botui/ui/suite");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const MODULES = [
    "../people/modules/people-state/06_relationship_history.js",
    "../people/modules/people-state/06b_relationship_history_view.js",
];
const CONTACT = {
    id: "c-alex",
    firstName: "Alex",
    lastName: "Rivera",
    email: "alex@example.com",
    company: "South",
    duplicateIds: ["c-alex-old"],
    customFields: {
        memberships: [
            { id: "m-north", person_id: "c-alex", organization_name: "North", role: "Analyst", valid_from: "2020-01-01", valid_to: "2022-06-30" },
            { id: "m-south", person_id: "c-alex", organization_name: "South", role: "Manager", valid_from: "2022-06-01" },
            { id: "m-east", person_id: "c-alex", organization_name: "East", role: "Advisor", valid_from: "2024-01-01", valid_to: "2024-12-31" },
            { id: "m-namesake", person_id: "c-namesake", organization_name: "Rival", role: "Spy", valid_from: "2020-01-01" },
            { id: "m-hr", person_id: "c-alex", organization_name: "North", role: "HR private", restricted: true },
        ],
    },
};

function fixtures() {
    return {
        xrm: [
            { id: "a1", contact_id: "c-alex", created_at: "2021-03-01T10:00:00Z", activity_type: "meeting", subject: "Kickoff", organization_name: "North", role: "Analyst", status: "completed", source_url: "/#xrm/contacts/c-alex" },
            { id: "a1", contact_id: "c-alex", created_at: "2021-03-01T10:00:00Z", activity_type: "meeting", subject: "Kickoff", organization_name: "North", role: "Analyst", status: "completed" },
            { id: "a2", contact_id: "c-alex", created_at: "2026-12-10T10:00:00Z", activity_type: "follow_up", subject: "Renewal follow-up", due_date: "2027-01-15T10:00:00Z", organization_name: "North", role: "Analyst", status: "pending" },
            { id: "m1", contact_id: "c-alex", created_at: "2023-05-01T10:00:00Z", mirror_key: "mirror-1", activity_type: "meeting", subject: "Planning", organization_name: "North", status: "completed", source_url: "/#xrm/contacts/c-alex" },
            { id: "a5", contact_id: "c-alex", created_at: "2022-06-15T10:00:00Z", subject: "Handover", status: "completed" },
            { id: "a4", contact_id: "c-alex", created_at: "2021-05-01T10:00:00Z", subject: "Annual review", status: "completed", custom_fields: { salary: 99999 } },
            { id: "a3", contact_id: "c-alex", subject: "Undated note", status: "completed" },
            { id: "n1", contact_id: "c-namesake", created_at: "2023-06-01T10:00:00Z", subject: "Namesake secret", email: "alex@example.com" },
            { id: "u1", contact_email: "alex@example.com", created_at: "2023-07-01T10:00:00Z", subject: "Mailbox only" },
        ],
        tickets: [
            { id: "t1", requester_id: "c-alex", ticket_number: "T-1", subject: "Login fails", created_at: "2022-09-01T10:00:00Z", status: "resolved" },
            { id: "t2", requester_id: "c-alex", ticket_number: "T-2", subject: "Data export", created_at: "2025-02-01T10:00:00Z", due_date: "2027-02-15T10:00:00Z", status: "open" },
            { id: "t9", requester_email: "alex@example.com", requester_name: "Alex Rivera", subject: "Namesake case", created_at: "2024-01-01T10:00:00Z", status: "open" },
        ],
        calendar: [
            {
                event_contact: { contact_id: "c-alex", role: "attendee", response_status: "accepted" },
                event: { id: "e1", title: "Quarterly review", start_time: "2024-02-10T10:00:00Z", end_time: "2024-02-10T11:00:00Z" },
            },
            {
                event_contact: { contact_id: "c-namesake", role: "attendee", response_status: "accepted" },
                event: { id: "e9", title: "Namesake meeting", start_time: "2024-02-11T10:00:00Z" },
            },
        ],
        marketing: [
            { id: "touch-1", sequence: 1, contact_id: "c-alex", occurred_at: "2023-05-01T10:00:00Z", kind: "open", mirror_key: "mirror-1", organization_name: "South", status: "opened" },
        ],
    };
}

function memoryStorage() {
    const data = new Map();
    return {
        getItem: (key) => (data.has(key) ? data.get(key) : null),
        setItem: (key, value) => data.set(key, String(value)),
        removeItem: (key) => data.delete(key),
        clear: () => data.clear(),
    };
}

function load() {
    const sandbox = {
        console,
        Date,
        Map,
        Set,
        JSON,
        Number,
        String,
        Object,
        Array,
        Math,
        isNaN,
        isFinite,
        encodeURIComponent,
        sessionStorage: memoryStorage(),
        document: {
            querySelector: () => null,
            addEventListener: () => {},
        },
    };
    sandbox.window = sandbox;
    sandbox.__peopleScope = {
        state: { contacts: [], currentContact: null },
        escapeHtml: (value) => String(value || "")
            .replace(/&/g, "&amp;").replace(/</g, "&lt;")
            .replace(/>/g, "&gt;").replace(/"/g, "&quot;"),
    };
    vm.createContext(sandbox);
    MODULES.forEach((file) => {
        vm.runInContext(fs.readFileSync(path.resolve(__dirname, file), "utf8"), sandbox, { filename: file });
    });
    return sandbox;
}

let checks = 0;
function check(name, fn) {
    try {
        fn();
        checks += 1;
        console.log("[PASS] " + name);
    } catch (error) {
        console.log("[FAIL] " + name + " :: " + error.message);
        process.exitCode = 1;
    }
}

const env = load();
const engine = env.GBPeopleHistory;
const view = env.GBPeopleHistoryView;
assert.ok(engine && view, "both People history modules load");
const records = fixtures();
const history = engine.buildHistory({ contact: CONTACT, records: records });
const key = (origin, id) => origin + "/" + id;
const entry = (origin, id) => history.entries.find((item) => item.key === key(origin, id));

check("chronology is dated, then undated, with role as of each date", function () {
    assert.strictEqual(history.entries.length, 9, "nine authoritative events");
    const dates = history.entries.map((item) => item.at).filter((at) => at !== null);
    assert.deepStrictEqual(dates, dates.slice().sort((a, b) => a - b), "dated entries ascend");
    assert.strictEqual(history.entries[history.entries.length - 1].key, key("xrm", "a3"), "undated entry is last");
    assert.strictEqual(entry("xrm", "a1").organizationName, "North");
    assert.strictEqual(entry("xrm", "a1").roleName, "Analyst");
    assert.strictEqual(entry("tickets", "t1").organizationName, "South");
    assert.strictEqual(entry("tickets", "t1").roleName, "Manager");
    assert.ok(!entry("xrm", "a1").organizationName.includes("South"), "current employer never relabels North");
});

check("role changes, concurrent roles and missing values have explicit labels", function () {
    const handover = entry("xrm", "a5");
    assert.strictEqual(handover.relationCode, "concurrent");
    assert.ok(handover.roleName.includes("Analyst") && handover.roleName.includes("Manager"));
    const undated = entry("xrm", "a3");
    assert.strictEqual(undated.at, null);
    assert.ok(view.roleLine(undated).includes("undated"));
    assert.ok(view.roleLine(undated).includes("Role not applied"));
    const noRole = { at: Date.parse("2021-01-01"), roleName: "", organizationName: "", relationCode: "none" };
    assert.ok(view.roleLine(noRole).includes("No role recorded"));
    assert.ok(view.roleLine(noRole).includes("Organization not recorded"));
});

check("namesakes and unlinked mailboxes contribute no events", function () {
    assert.ok(!history.entries.some((item) => /Namesake/.test(item.subject)), "namesake is excluded");
    assert.strictEqual(history.unlinked, 4, "two namesakes and two mailbox-only rows stay out");
});

check("duplicate mirrors are counted once and disagreements pick the authority", function () {
    assert.strictEqual(history.collapsed, 2, "one duplicate row and one mirror collapsed");
    const planning = entry("xrm", "m1");
    assert.ok(planning, "xrm record is authoritative");
    assert.strictEqual(history.entries.filter((item) => item.subject === "Planning").length, 1);
    assert.strictEqual(planning.conflict, true, "South mirror disagrees with North authority");
    assert.strictEqual(planning.mirrors.length, 1);
    assert.strictEqual(history.entries.filter((item) => item.subject === "Kickoff").length, 1);
});

check("latest confirmed interaction and next open commitment are explicit", function () {
    assert.ok(history.latest, "a confirmed interaction exists");
    assert.strictEqual(history.latest.subject, "Quarterly review");
    assert.ok(history.next, "an open commitment exists");
    assert.strictEqual(history.next.subject, "Renewal follow-up");
    assert.strictEqual(history.next.organizationName, "North");
    assert.strictEqual(history.next.sourceUrl, "/#xrm/contacts/c-alex?activity=a2");
    const summary = view.summaryFor(history);
    assert.ok(summary.latest.includes("Quarterly review"));
    assert.ok(summary.next.includes("Renewal follow-up"));
});

check("filters combine organization, source and outstanding commitments", function () {
    const north = engine.filterEntries(history.entries, { organization: "North" });
    assert.strictEqual(north.map((item) => item.subject).sort().join("|"),
        ["Annual review", "Kickoff", "Planning", "Renewal follow-up"].sort().join("|"));
    const tickets = engine.filterEntries(history.entries, { source: "tickets" });
    assert.strictEqual(tickets.map((item) => item.subject).sort().join("|"), ["Data export", "Login fails"].sort().join("|"));
    const open = engine.filterEntries(history.entries, { outstanding: true });
    assert.strictEqual(open.map((item) => item.subject).sort().join("|"), ["Data export", "Renewal follow-up"].sort().join("|"));
    const both = engine.filterEntries(history.entries, { organization: "North", outstanding: true });
    assert.strictEqual(both.map((item) => item.subject).join("|"), "Renewal follow-up");
});

check("render keeps keyboard controls, paging and selected filters", function () {
    const initial = view.render(history, view.defaultView());
    assert.ok(initial.includes("Relationship history"));
    assert.ok(initial.includes("<ol class=\"people-history-list\">"));
    assert.ok(initial.includes("data-history-more"), "nine entries page at six");
    assert.ok(initial.includes("Analyst at North"));
    assert.ok(initial.includes("data-history-latest=\"1\""), "the latest confirmed interaction is highlighted");
    assert.ok(initial.includes("aria-live=\"polite\""));
    assert.ok(initial.includes("type=\"button\""));
    const filtered = view.render(history, {
        filters: { organization: "North", source: "all", outstanding: true },
        shown: 6, expandedId: null, scrollTop: 0,
    });
    assert.ok(filtered.includes("value=\"North\" selected"), "the organization filter is preserved");
    assert.ok(filtered.includes("data-history-filter=\"outstanding\" checked"));
    assert.ok(!filtered.includes("data-history-more"), "one match needs no paging");
    assert.ok(!/Namesake|salary|99999|custom_fields/.test(initial), "restricted and namesake data never render");
});

check("inspect shows the source link and returning keeps the timeline position", function () {
    const expanded = view.render(history, {
        filters: { organization: "all", source: "all", outstanding: false },
        shown: 20, expandedId: key("xrm", "m1"), scrollTop: 120,
    });
    assert.ok(expanded.includes("aria-expanded=\"true\""));
    assert.ok(expanded.includes("Open source record"));
    assert.ok(expanded.includes("href=\"/#xrm/contacts/c-alex\""));
    assert.ok(expanded.includes("people-history-mirror"));
    assert.ok(expanded.includes("data-history-return"));
    env.sessionStorage.clear();
    env.__peopleScope.state.historyViews = {};
    view.writeView(CONTACT.id, {
        filters: { organization: "North", source: "tickets", outstanding: true },
        shown: 12, expandedId: key("tickets", "t2"), scrollTop: 240,
    });
    env.__peopleScope.state.historyViews = {};
    const restored = view.readView(CONTACT.id);
    assert.strictEqual(JSON.stringify(restored.filters),
        JSON.stringify({ organization: "North", source: "tickets", outstanding: true }));
    assert.strictEqual(restored.shown, 12);
    assert.strictEqual(restored.expandedId, key("tickets", "t2"));
    assert.strictEqual(restored.scrollTop, 240);
});

check("a failed source renders partial history and a retry", function () {
    const partial = engine.buildHistory({ contact: CONTACT, records: records, errors: { tickets: "HTTP 503" } });
    assert.strictEqual(partial.coverage.partial, true);
    assert.strictEqual(JSON.stringify(partial.coverage.failed), JSON.stringify(["tickets"]));
    const html = view.render(partial, view.defaultView());
    assert.ok(html.includes("Partial history"));
    assert.ok(html.includes("Support cases"));
    assert.ok(html.includes("data-history-retry"));
    assert.ok(html.includes("Retry"));
    assert.ok(html.includes("Login fails"), "other sources still render");
    assert.ok(view.sourceUrls(CONTACT).calendar.includes(encodeURIComponent(CONTACT.id)));
});

check("source links are restricted to local or http(s) targets", function () {
    const unsafe = engine.normalizeRecord({
        id: "x1", contact_id: "c-alex", subject: "Unsafe", source_url: "javascript:alert(1)",
    }, "xrm");
    assert.strictEqual(unsafe.sourceUrl, "/#xrm/contacts/c-alex?activity=x1");
    const relative = engine.normalizeRecord({
        id: "x3", contact_id: "c-alex", source_url: "//evil.test/record",
    }, "xrm");
    assert.strictEqual(relative.sourceUrl, "/#xrm/contacts/c-alex?activity=x3");
    const https = engine.normalizeRecord({
        id: "x2", contact_id: "c-alex", source_url: "https://example.test/record",
    }, "xrm");
    assert.strictEqual(https.sourceUrl, "https://example.test/record");
});

check("every catalog carries every new key", function () {
    const ttl = fs.readFileSync(path.resolve(ROOT, "botlib/locales/en/contacts.ftl"), "utf8");
    assert.ok(ttl.includes("people-history-title"));
    LOCALES.forEach((locale) => {
        const file = path.resolve(ROOT, "botlib/locales/" + locale + "/contacts.ftl");
        const source = fs.readFileSync(file, "utf8");
        view.HISTORY_KEYS.forEach((name) => {
            const match = source.match(new RegExp("^" + name + "\\s*=\\s*(.+)$", "m"));
            assert.ok(match && match[1].trim().length > 0, locale + " is missing " + name);
        });
    });
    const pt = fs.readFileSync(path.resolve(ROOT, "botlib/locales/pt-BR/contacts.ftl"), "utf8");
    assert.ok(pt.includes("Histórico de relacionamento"));
    assert.ok(pt.includes("Compromisso aberto"));
});

check("history CSS keeps 44 px targets, focus and narrow layouts", function () {
    const css = fs.readFileSync(path.resolve(SUITE, "people/people-history.css"), "utf8")
        .replace(/\/\*[\s\S]*?\*\//g, "");
    assert.ok(css.includes("min-height: 44px"));
    assert.ok(css.includes(":focus-visible"));
    assert.ok(css.includes("@media (max-width: 550px)"));
    assert.ok(css.includes("@media (max-width: 390px)"));
    assert.ok(css.includes("overflow-wrap: anywhere"));
    assert.ok(css.includes("overflow-x: hidden"));
    assert.ok(!/#[0-9a-fA-F]{3,8}\b/.test(css), "colors come from identity tokens only");
});

console.log("\n" + checks + " checks passed");
