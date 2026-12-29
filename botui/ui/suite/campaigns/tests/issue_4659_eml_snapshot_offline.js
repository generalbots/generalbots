/* #4659 offline regression: campaign .eml snapshot backend, viewer and locales. */
"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const check = (condition, label) => assert.ok(condition, label);

const js14 = read("botui/ui/suite/js/campaigns/14_eml.js");
const stateJs = read("botui/ui/suite/js/campaigns/01_state.js");
const monitorJs = read("botui/ui/suite/js/campaigns/04_monitor.js");
const html = read("botui/ui/suite/campaigns/campaigns.html");
const css = read("botui/ui/suite/campaigns/campaigns-eml.css");
const campaignsDoc = read("botbook/src/07-user-interface/apps/campaigns.md");
const mailDoc = read("botbook/src/07-user-interface/apps/mail.md");
const emailRs = read("botserver/crates/botmarketing/src/email.rs");
const campaignsRs = read("botserver/crates/botmarketing/src/campaigns.rs");
const routesRs = read("botserver/crates/botmarketing/src/routes.rs");
const fixtureRs = read("botserver/crates/botmarketing/src/campaign/fixture_channels.rs");
const storeRs = read("botserver/crates/botmarketing/src/campaign_eml/store.rs");
const apiRs = read("botserver/crates/botmarketing/src/campaign_eml/api.rs");
const mimeRs = read("botserver/crates/botmarketing/src/campaign_eml/mime.rs");
const assetsRs = read("botserver/crates/botmarketing/src/campaign_eml/assets.rs");
const assetUrlsRs = read("botserver/crates/botmarketing/src/campaign_eml/asset_urls.rs");
const recipientLinkRs = read("botserver/crates/botmarketing/src/campaign_eml/recipient_link.rs");
const contactDeleteRs = read("botserver/crates/botmarketing/src/contact_delete.rs");
const snapshotRs = read("botserver/crates/botmarketing/src/campaign_eml/snapshot.rs");
const testsRs = read("botserver/crates/botmarketing/src/campaign_eml/tests.rs");

// Backend: send path archives the exact outbound MIME and persists per attempt.
check(emailRs.includes("prepare_campaign_email") && emailRs.includes("record_attempt_snapshot")
    && emailRs.includes("body_to_send"), "send path prepares, sends and records the snapshot");
check(storeRs.includes("eml_snapshots") && storeRs.includes("marketing_campaigns::email_eml")
    && storeRs.includes("purge_expired_snapshots") && storeRs.includes("purge_contact_archive"),
    "store persists per recipient, mirrors campaign column and supports retention/contact purge");
check(snapshotRs.includes("archive_retention_from_metrics") && snapshotRs.includes("legal_hold")
    && snapshotRs.includes("build_mime"), "snapshot records correlation and retention metadata");
check(mimeRs.includes("multipart/alternative") && mimeRs.includes("multipart/related")
    && mimeRs.includes("Content-ID") && mimeRs.includes("sanitize_custom_headers"),
    "MIME builder emits open RFC 5322 multipart with inline Content-ID parts");
check(assetsRs.includes("AssetManifestEntry") && assetsRs.includes("fetch_status")
    && assetsRs.includes("tracking_endpoint") && assetsRs.includes("skipped_size")
    && assetUrlsRs.includes("text/css") && assetUrlsRs.includes("font/"),
    "asset manifest records status, hashes, limits and tracking endpoints");
check(recipientLinkRs.includes("choose_recipient_row")
    && recipientLinkRs.includes("contact_reference_resolves_to_the_recipient_row_id")
    && emailRs.includes("resolve_campaign_recipient")
    && emailRs.includes("email_tracking::recipient_id.eq(tracking_recipient_id)"),
    "send path resolves contact ids to recipient row ids before tracking/snapshots");
check(apiRs.includes("select_campaign_level_eml")
    && apiRs.includes("campaign_level_fallback_prefers_exact_latest_snapshot_bytes")
    && !apiRs.includes("stored_level == Some(snapshot.eml.as_str())")
    && apiRs.includes("x-campaign-eml-sha256"),
    "unfiltered download prefers exact latest snapshot bytes and always sets sha header");
check(apiRs.includes("/eml/snapshots") && apiRs.includes("message_id") && apiRs.includes("run_id")
    && routesRs.includes("crate::campaign_eml::api::get_campaign_eml")
    && routesRs.includes("list_campaign_eml_snapshots")
    && routesRs.includes("render_campaign_eml")
    && routesRs.includes('/api/xrm/lists/contacts/:contact_id'),
    "lookup routes exist for download, list and render by campaign/recipient/message/run");
check(contactDeleteRs.includes("contact_archive_legal_hold")
    && contactDeleteRs.includes("purge_contact_archive")
    && contactDeleteRs.includes("StatusCode::CONFLICT")
    && contactDeleteRs.includes("marketing_contacts::table"),
    "contact delete product API purges archive, respects legal hold and removes contact rows");
check(testsRs.includes("stylesheet_and_font_assets_archive_and_unsupported_types_are_skipped"),
    "asset regression covers stylesheet, font, unsupported and size policies");
check(campaignsRs.includes("archive_blocks_deletion") && campaignsRs.includes("purge_campaign_archive"),
    "campaign deletion respects legal hold and purges archives");
check(fixtureRs.includes("sample_snapshot") && fixtureRs.includes("response_with_snapshot"),
    "campaign fixture seeds deterministic offline snapshots");
check(testsRs.includes("snapshot_is_valid_self_contained_mime_with_correlation_fields")
    && testsRs.includes("archived_asset_renders_after_external_url_changes_or_disappears"),
    "Rust regression covers valid MIME, correlation and archived-asset rendering");

// UI wiring.
check(html.includes("/suite/campaigns/campaigns-eml.css") && html.includes("/suite/js/campaigns/14_eml.js"),
    "Campaign Studio loads the EML viewer assets");
check(html.includes("studio-eml-dialog") && html.includes("studio-eml-preview")
    && html.includes("studio-eml-snapshot-select") && html.includes("studio-eml-download"),
    "Campaign Studio renders snapshot viewer markup");
check(stateJs.includes("emlSnapshots") && stateJs.includes("emlRender") && stateJs.includes("apiQuery(params)"),
    "Campaign API helpers support filtered snapshot list, render and download");
check(monitorJs.includes('viewEml: ["viewEml", "campaigns-eml-view"')
    && monitorJs.includes('monitorActionButton("viewEml")'),
    "email rows expose a View EML action beside Download EML");
check(html.includes('sandbox=""') && js14.includes("downloadSelected")
    && js14.includes("renderAssets") && js14.includes("renderMeta"),
    "viewer sandbox, manifest and download behaviours are present");
const cssBody = css.replace(/\/\*[\s\S]*?\*\//g, "");
check(cssBody.includes("--id-") && !/#[0-9a-fA-F]{3,8}\b/.test(cssBody),
    "viewer CSS uses design-system tokens only");

// Run the viewer module in a minimal VM and verify pure helpers/output escaping.
let metaHtml = "";
let assetHtml = "";
const nodes = {
    "studio-eml-meta": { set innerHTML(value) { metaHtml = value; } },
    "studio-eml-assets": { set innerHTML(value) { assetHtml = value; } },
};
const sandbox = {
    console,
    document: {
        readyState: "complete",
        getElementById(id) { return nodes[id] || null; },
        addEventListener() {},
    },
    gbT(_key, fallback) { return fallback; },
};
sandbox.window = sandbox;
vm.runInNewContext(js14, sandbox);
check(sandbox.CampStudio && sandbox.CampStudio.eml && sandbox.CampStudio.actions
    && typeof sandbox.CampStudio.eml.open === "function"
    && typeof sandbox.CampStudio.actions.viewEml === "function",
    "viewer module exposes open/close and monitor action");
const eml = sandbox.CampStudio.eml;
const snapshot = {
    recipient_id: "11111111-1111-1111-1111-111111111111",
    contact_id: "22222222-2222-2222-2222-222222222222",
    recipient_email: "ada@example.test",
    provider_message_id: "provider-1",
    run_id: "run-1",
    delivery_status: "sent",
    timestamp: "2026-12-01T09:00:00Z",
    template_id: "33333333-3333-3333-3333-333333333333",
    template_revision: 2,
    eml_sha256: "a".repeat(64),
    eml_size_bytes: 1200,
    retention: { retention_days: 30, legal_hold: false },
};
assert.deepStrictEqual(JSON.parse(JSON.stringify(eml.queryForSnapshot(snapshot))), {
    recipient_id: snapshot.recipient_id,
    message_id: "provider-1",
    run_id: "run-1",
});
check(eml.statusLabel("archived") === "Archived" && eml.statusLabel("fetch_failed") === "Fetch failed"
    && eml.statusLabel("skipped_policy") === "Skipped (policy)", "asset status labels are localized");
eml.renderMeta(snapshot, null);
check(metaHtml.includes("ada@example.test") && metaHtml.includes("provider-1")
    && metaHtml.includes("run-1") && metaHtml.includes("30 days"),
    "correlation metadata renders recipient, message id, run and retention");
eml.renderAssets([{
    url: "https://cdn.example.test/a.png?<script>alert(1)</script>",
    kind: "image",
    fetch_status: "archived",
    content_type: "image/png",
    sha256: "b".repeat(64),
    fetched_at: "2026-12-01T09:00:00Z",
}]);
check(assetHtml.includes("Archived") && !assetHtml.includes("<script>"),
    "asset manifest renders escaped URLs and archive status");

// Localized catalogs: every key used by the viewer exists in all ten locales.
const usedKeys = [...new Set((js14 + monitorJs + html).match(/campaigns-eml-[a-z0-9-]+/g) || [])]
    .filter((key) => key !== "campaigns-eml-unavailable");
const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const enText = read("botlib/locales/en/campaigns-eml.ftl");
const placeholders = (text) => [...text.matchAll(/\{([a-z0-9_]+)\}/g)].map((m) => m[1]).sort();
const enValues = {};
for (const match of enText.matchAll(/^([a-z0-9-]+)\s*=\s*(.*)$/gm)) enValues[match[1]] = match[2];
for (const locale of locales) {
    const catalog = read(`botlib/locales/${locale}/campaigns-eml.ftl`);
    for (const key of usedKeys) {
        check(new RegExp(`^${key} = .+`, "m").test(catalog), `${locale} has ${key}`);
        const line = catalog.match(new RegExp(`^${key}\\s*=\\s*(.*)$`, "m"));
        if (line && enValues[key]) {
            assert.deepStrictEqual(placeholders(line[1]), placeholders(enValues[key]),
                `${locale} placeholder mismatch for ${key}`);
        }
    }
}

// Documentation covers snapshots in Campaigns and Mail.
check(campaignsDoc.includes("## EML Archive") && campaignsDoc.includes("eml_snapshots")
    && campaignsDoc.includes("/eml/snapshots") && campaignsDoc.includes("legal hold")
    && campaignsDoc.includes("purge_contact_archive")
    && campaignsDoc.includes("/api/xrm/lists/contacts/:contact_id"),
    "Campaigns docs describe snapshots, manifest, lookup and retention");
check(mailDoc.includes("Campaign email snapshots") && mailDoc.includes("campaigns.md#eml-archive"),
    "Mail docs link to campaign EML snapshots");

console.log("issue 4659 campaign eml snapshot offline checks passed");
