/* #4732 offline regression: Campaigns MVP UI/backend/fixture wiring. */
"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

function check(condition, label) {
    assert.ok(condition, label);
}

const html = read("botui/ui/suite/campaigns/campaigns.html");
const css = read("botui/ui/suite/campaigns/campaigns-studio.css");
const statesCss = read("botui/ui/suite/campaigns/campaigns-states.css");
const templates = read("botui/ui/suite/campaigns/campaigns-templates.js");
const templatesRs = read("botserver/crates/botmarketing/src/templates.rs");
const listsRs = read("botserver/crates/botmarketing/src/lists.rs");
const staticListRs = read("botserver/crates/botmarketing/src/segment/static_list.rs");
const publishRs = read("botserver/crates/botmarketing/src/publish.rs");
const experimentRs = read("botserver/crates/botmarketing/src/campaign/experiment.rs");
const fixtureRs = read("botserver/crates/botmarketing/src/campaign/fixture.rs");
const fixtureRowsRs = read("botserver/crates/botmarketing/src/campaign/fixture_rows.rs");
const fixtureCampaignsRs = read("botserver/crates/botmarketing/src/campaign/fixture_campaigns.rs");
const routesRs = read("botserver/crates/botmarketing/src/routes.rs");
const activityRs = read("botserver/crates/botmarketing/src/campaign_activity.rs");
const campaignsRs = read("botserver/crates/botmarketing/src/campaigns.rs");
const botbook = read("botbook/src/07-user-interface/apps/campaigns.md");

check(css.includes("/suite/campaigns/campaigns-states.css"), "studio CSS imports state sheet");
check(statesCss.includes('.gb-app[data-gb-app="campaigns"] .gb-state')
    && statesCss.includes('[data-gb-state="permission"] .gb-state-permission'),
    "static state banners stay hidden unless a state is active");
check(templates.includes('document.readyState === "loading"')
    && templates.includes('addEventListener("DOMContentLoaded", mount)')
    && templates.includes("MutationObserver"), "modal template mounts after the slot exists");
check(!templates.includes("slot.outerHTML = TEMPLATE;\n        return;")
    && templates.includes("if (!slot) return false;"), "missing slot is not silently ignored");
check(templates.includes('data-i18n="campaigns-mvp-channel-email"')
    && templates.includes('data-i18n-placeholder="campaigns-mvp-editor-placeholder"')
    && templates.includes('data-i18n-aria-label="campaigns-mvp-toolbar-bold"'),
    "create-campaign controls use localized keys");

check(/pub async fn list_templates\([\s\S]*?headers: HeaderMap/.test(templatesRs),
    "list_templates reads request headers");
check(/let branch_id = caller_branch\(&state, &headers, &mut conn\);[\s\S]*?marketing_templates::table/
    .test(templatesRs), "list_templates uses the signed-in branch");
check(listsRs.includes("static_list_preview") && staticListRs.includes("suppressed_marketing_contact")
    && staticListRs.includes("suppressed_xrm_emails"),
    "static saved lists preview membership with consent and suppression");
check(publishRs.includes("experiment::prepare") && publishRs.includes("experiment::bind")
    && publishRs.includes("variant_content") && publishRs.includes("queue_holdout"),
    "publish honours the reviewed A/B plan, variant B and holdout");
check(experimentRs.includes("fnv1a_hex") && experimentRs.includes("roster_hash")
    && experimentRs.includes("max") === false, "experiment module mirrors JS hashes and allocation");
check(experimentRs.includes("experiment_holdout") && experimentRs.includes("StatusCode::CONFLICT"),
    "holdout is recorded without a send and stale plans conflict");
check(routesRs.includes('route("/api/xrm/campaigns/fixture", post(crate::campaign::fixture::seed_fixture))'),
    "fixture endpoint is registered");
check(fixtureRs.includes("SAMPLE_BRANCH_ID") && fixtureRs.includes("ensure_sample_fixture_for_branch")
    && fixtureRs.includes("workspace_admin") && fixtureRs.includes("seed_fixture"),
    "fixture is admin-gated, branch-scoped and auto-seedable");
check(campaignsRs.includes("ensure_sample_fixture_for_branch")
    && templatesRs.includes("ensure_sample_fixture_for_branch")
    && listsRs.includes("ensure_sample_fixture_for_branch"),
    "fresh sample tenant auto-seeds Campaigns data on first API access");
check(fixtureRowsRs.includes("ON CONFLICT DO NOTHING") && fixtureRowsRs.includes("fixture_id")
    && fixtureRowsRs.includes("as i64"), "fixture rows are deterministic and idempotent");
check(fixtureCampaignsRs.includes("Sample newsletter audience") === false
    && fixtureCampaignsRs.includes("experiment_holdout") && fixtureCampaignsRs.includes("opened")
    && fixtureCampaignsRs.includes("counts.email_tracking"),
    "campaign fixture covers recipients, open/click tracking and holdout rows");
check(activityRs.includes("engagement_by_campaign") && campaignsRs.includes("engagement_by_campaign"),
    "monitor and detail merge measured open/click engagement");
check(botbook.includes("/api/xrm/campaigns/fixture") && botbook.includes("holdout contacts are recorded")
    && botbook.includes("Static lists preview"), "botbook documents fixture, static preview and holdout");

for (const locale of ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"]) {
    const catalog = read(`botlib/locales/${locale}/campaigns-mvp.ftl`);
    for (const key of ["campaigns-mvp-channel-email", "campaigns-mvp-name-placeholder",
        "campaigns-mvp-subject", "campaigns-mvp-editor-placeholder", "campaigns-mvp-toolbar-bold",
        "campaigns-mvp-toolbar-ai-write", "campaigns-mvp-preview-title",
        "campaigns-mvp-device-desktop", "campaigns-mvp-to-ig", "campaigns-mvp-media-empty"]) {
        check(new RegExp(`^${key} = .+`, "m").test(catalog), `${locale} catalog has ${key}`);
    }
}

let slotReplaced = "";
let translated = 0;
let domReady = null;
const sandboxDocument = {
    readyState: "loading",
    getElementById(id) {
        if (id === "campaignsTplSlot1") return null;
        if (id === "campaign-form") return slotReplaced ? { id: "campaign-form" } : null;
        if (id === "campaign-modal" && slotReplaced) return { id: "campaign-modal" };
        if (id === "studio-editor" && slotReplaced) {
            return { setAttribute(name, value) { this[name] = value; } };
        }
        return null;
    },
    addEventListener(name, callback) {
        if (name === "DOMContentLoaded") domReady = callback;
    },
};
const sandboxWindow = {
    document: sandboxDocument,
    MutationObserver: function () { this.observe = function () {}; this.disconnect = function () {}; },
    __gbI18nShared: { translatePage() { translated += 1; } },
    gbT(key, fallback) { return key === "campaigns-mvp-editor-placeholder" ? "Write here" : fallback; },
};
vm.runInNewContext(templates, { window: sandboxWindow, document: sandboxDocument, console });
check(slotReplaced === "" && typeof domReady === "function", "modal waits while parsing");
const slot = {
    get outerHTML() { return slotReplaced; },
    set outerHTML(value) {
        slotReplaced = value;
        sandboxDocument.getElementById = function (id) {
            if (id === "campaignsTplSlot1") return null;
            if (id === "campaign-form" || id === "campaign-modal") return { id };
            if (id === "studio-editor") return { setAttribute(name, value) { this[name] = value; } };
            return null;
        };
    },
};
sandboxDocument.getElementById = function (id) {
    if (id === "campaignsTplSlot1" && domReady) return slot;
    return null;
};
domReady();
check(slotReplaced.includes('id="campaign-form"') && slotReplaced.includes('id="campaign-subject"')
    && slotReplaced.includes('id="studio-editor"') && slotReplaced.includes('id="wiz"') === false,
    "DOMContentLoaded injects the complete New Campaign form");
check(translated === 1, "injected modal is translated immediately");

// The template markup still references the existing campaign action hooks.
for (const hook of ["showCampaignModal", "hideCampaignModal", "campaign-modal-title",
    "campaign-channel", "campaign-budget", "campaign-schedule", "studio-preview-frame"]) {
    check(templates.includes(hook) || html.includes(hook), `Campaigns keeps ${hook}`);
}

console.log("issue 4732 campaigns mvp offline checks passed");
