#!/usr/bin/env node
"use strict";

/*
 * #3487 — offline contract for the suite-wide Send email action.
 *
 * A record action must:
 *   1. hand Mail a recipient + subject + record context;
 *   2. never send by itself (no POST /api/email/send from the shared action);
 *   3. preserve an already-open draft by saving it before replacing it;
 *   4. be permission-gated by `mail.send`;
 *   5. ship its strings in every locale catalog.
 *
 * Run: node botui/ui/suite/tests/issue_3487_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "../../../..");
const SHARED = "botui/ui/suite/js/gb-send-email.js";
const MAIL = "botui/ui/suite/mail/modules/08_record_draft.js";
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function read(file) {
    return fs.readFileSync(path.join(ROOT, file), "utf8");
}

const shared = read(SHARED);
const mail = read(MAIL);

assert(shared.includes('var PERMISSION = "mail.send"'), "shared action names the mail.send permission");
assert(shared.includes("/api/rbac/my-permissions"), "permission is probed through RBAC");
assert(shared.includes("if (!allowed)"), "a denied probe refuses the action");
assert(shared.includes("gb-mail-record-drafts"), "a queued draft is the handoff");
assert(shared.includes("openDeepLink(\"mail\""), "the action opens Mail through its deep link");
assert(shared.includes("mail-record-subject"), "the subject is localized");
assert(shared.includes("mail-record-context"), "the record context is localized");
assert(!shared.includes("/api/email/send"), "the shared action never sends email");
assert(!shared.includes("requestSubmit"), "the shared action never submits a form");

assert(mail.includes('field("compose-to")'), "Mail prefills the recipient");
assert(mail.includes('field("compose-subject")'), "Mail prefills the subject");
assert(mail.includes('field("compose-body")'), "Mail prefills the body");
assert(mail.includes("hasComposerContent"), "Mail detects an existing draft");
assert(mail.includes("saveDraft"), "Mail saves the existing draft before replacing it");
assert(mail.includes("mail-record-draft-ready"), "Mail explains that nothing was sent");
assert(mail.includes("mail-record-draft-waiting"), "a refused save keeps the old draft");
assert(!/requestSubmit|\.submit\(/.test(mail), "Mail never sends the new draft automatically");

const integrations = [
    "botui/ui/suite/people/modules/people-state/02_contacts.js",
    "botui/ui/suite/people/modules/people-state/02b_contact_profile.js",
    "botui/ui/suite/hr/modules/04_candidates.js",
    "botserver/crates/botxrm/src/ui/fragments/record_detail.rs",
    "botserver/crates/bottickets/src/ui/handle_tickets_cards.rs",
    "botserver/crates/botbilling/src/billing_ui/handle_subscription_cancel.rs",
    "botui/ui/suite/xrm/xrm-pipeline-move-panel.js",
];
for (const file of integrations) {
    assert(read(file).includes("data-gb-send-email"), `${file} exposes the shared action`);
}

/* Calendar, Meet, Tasks, Photos and the document Share dialog hand the record
 * to Mail directly. They must still use the one shared action and never post
 * to the mail API themselves. */
const composers = [
    "botui/ui/suite/calendar/modules/09_event_email.js",
    "botui/ui/suite/meet/modules/86_email_link.js",
    "botui/ui/suite/tasks/tasks-email.js",
    "botui/ui/suite/photos/modules/03_email.js",
    "botui/ui/suite/js/collab-share.js",
];
for (const file of composers) {
    const source = read(file);
    assert(source.includes("GBSendEmail.compose"), `${file} hands the record to Mail`);
    assert(!source.includes("/api/email/send"), `${file} never sends the email itself`);
}

for (const locale of LOCALES) {
    const catalog = read(`botlib/locales/${locale}/email.ftl`);
    for (const key of [
        "mail-record-subject",
        "mail-record-context",
        "mail-record-draft-ready",
        "mail-record-draft-waiting",
        "mail-record-draft-denied",
        "mail-record-no-recipient",
    ]) {
        assert(catalog.includes(`${key} =`), `${locale} carries ${key}`);
    }
    const contacts = read(`botlib/locales/${locale}/contacts.ftl`);
    assert(contacts.includes("contacts-action-send-email ="), `${locale} carries the action label`);
}

console.log("issue_3487_offline: all checks passed");
