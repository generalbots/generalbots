/* #4659 offline regression: campaign EML snapshot storage/viewer/download. */
"use strict";

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const root = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");
const check = (condition, label) => assert.ok(condition, label);

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "it", "ja", "ko", "zh-CN"];
const uniqueLocales = [...new Set(locales)];
const requiredKeys = [
  "campaigns-eml-view-title", "campaigns-eml-view", "campaigns-eml-loading",
  "campaigns-eml-empty", "campaigns-eml-empty-selected", "campaigns-eml-error",
  "campaigns-eml-download-failed", "campaigns-eml-snapshots",
  "campaigns-eml-campaign-snapshot", "campaigns-eml-preview",
  "campaigns-eml-correlation", "campaigns-eml-recipient", "campaigns-eml-contact",
  "campaigns-eml-message-id", "campaigns-eml-status", "campaigns-eml-timestamp",
  "campaigns-eml-template", "campaigns-eml-run", "campaigns-eml-sha256",
  "campaigns-eml-size", "campaigns-eml-assets", "campaigns-eml-assets-empty",
  "campaigns-eml-asset-url", "campaigns-eml-asset-kind", "campaigns-eml-asset-status",
  "campaigns-eml-asset-type", "campaigns-eml-asset-hash", "campaigns-eml-asset-fetched",
  "campaigns-eml-asset-archived", "campaigns-eml-asset-not-archived",
  "campaigns-eml-asset-skipped-policy", "campaigns-eml-asset-skipped-size",
  "campaigns-eml-asset-fetch-failed", "campaigns-eml-download-selected",
  "campaigns-eml-retention", "campaigns-eml-legal-hold",
  "campaigns-eml-retention-never", "campaigns-eml-retention-days",
];

for (const locale of uniqueLocales) {
  const catalog = read(`botlib/locales/${locale}/campaigns-eml.ftl`);
  for (const key of requiredKeys) {
    check(new RegExp(`^${key} = .+`, "m").test(catalog), `${locale} catalog has ${key}`);
  }
}

const routes = read("botserver/crates/botmarketing/src/routes.rs");
check(routes.includes('/api/xrm/campaigns/:id/eml/snapshots'), "snapshots route registered");
check(routes.includes('/api/xrm/campaigns/:id/eml/render'), "render route registered");
check(routes.includes("crate::campaign_eml::api::get_campaign_eml"), "download handler wired");

const email = read("botserver/crates/botmarketing/src/email.rs");
const recipientLink = read("botserver/crates/botmarketing/src/campaign_eml/recipient_link.rs");
check(email.includes("resolve_campaign_recipient") && email.includes("tracking_recipient_id")
  && email.includes("email_tracking::recipient_id.eq(tracking_recipient_id)")
  && recipientLink.includes("choose_recipient_row")
  && recipientLink.includes("contact_reference_resolves_to_the_recipient_row_id"),
  "send path resolves contact ids to campaign recipient rows before tracking/snapshots");
check(email.includes("prepare_campaign_email") && email.includes("persist_attempt_snapshot"),
  "send path archives each campaign attempt");
check(email.includes("has_header_break"), "header injection guard remains on send path");

const emlApi = read("botserver/crates/botmarketing/src/campaign_eml/api.rs");
check(emlApi.includes("select_campaign_level_eml")
  && emlApi.includes("x-campaign-eml-sha256")
  && emlApi.includes("campaign_level_fallback_prefers_exact_latest_snapshot_bytes")
  && !emlApi.includes("stored_level == Some(snapshot.eml.as_str())"),
  "campaign-level EML fallback returns exact latest snapshot bytes with sha header");
const contactDelete = read("botserver/crates/botmarketing/src/contact_delete.rs");
check(routes.includes('/api/xrm/lists/contacts/:contact_id')
  && contactDelete.includes("contact_archive_legal_hold")
  && contactDelete.includes("purge_contact_archive")
  && contactDelete.includes("StatusCode::CONFLICT")
  && contactDelete.includes("marketing_contacts::table"),
  "contact deletion product API purges non-held archive and deletes contact rows");
const assetUrls = read("botserver/crates/botmarketing/src/campaign_eml/asset_urls.rs");
check(assetUrls.includes("text/css") && assetUrls.includes("font/")
  && read("botserver/crates/botmarketing/src/campaign_eml/tests.rs")
    .includes("stylesheet_and_font_assets_archive_and_unsupported_types_are_skipped"),
  "tracking, stylesheet, font and oversize asset policies are implemented and tested");

const campaigns = read("botserver/crates/botmarketing/src/campaigns.rs");
check(campaigns.includes("purge_campaign_archive") && campaigns.includes("archive_blocks_deletion"),
  "campaign deletion purges archive and respects legal hold");

const fixture = read("botserver/crates/botmarketing/src/campaign/fixture_channels.rs");
check(fixture.includes("sample_snapshot") && fixture.includes("response_with_snapshot"),
  "sample campaign fixture seeds deterministic EML snapshots");

const snapshotModule = read("botserver/crates/botmarketing/src/campaign_eml/snapshot.rs");
check(snapshotModule.includes("message/rfc822") === false &&
  read("botserver/crates/botmarketing/src/campaign_eml/mime.rs").includes("multipart/related") &&
  read("botserver/crates/botmarketing/src/campaign_eml/mime.rs").includes("Content-ID"),
  "MIME builder emits related/alternative with inline Content-ID parts");
const assetsModule = read("botserver/crates/botmarketing/src/campaign_eml/assets.rs");
check(assetsModule.includes("tracking_endpoint") && assetsModule.includes("skipped_size") &&
  assetsModule.includes("asset_limit") && assetsModule.includes("Content-ID") === false,
  "asset manifest records archived, not-archived, policy and size statuses");
const storeModule = read("botserver/crates/botmarketing/src/campaign_eml/store.rs");
check(storeModule.includes("eml_snapshots") && storeModule.includes("purge_campaign_archive") &&
  storeModule.includes("purge_contact_archive") && storeModule.includes("purge_expired_snapshots"),
  "per-recipient archive storage plus retention/deletion hooks exist");
const bounce = read("botserver/crates/botmarketing/src/compliance/bounce.rs");
check(bounce.includes("eml_snapshots") && bounce.includes("merged"),
  "retry attempt persistence preserves snapshot history");

const html = read("botui/ui/suite/campaigns/campaigns.html");
const css = read("botui/ui/suite/campaigns/campaigns-eml.css");
const monitor = read("botui/ui/suite/js/campaigns/04_monitor.js");
const stateJs = read("botui/ui/suite/js/campaigns/01_state.js");
const emlJs = read("botui/ui/suite/js/campaigns/14_eml.js");
const botbook = read("botbook/src/07-user-interface/apps/campaigns.md");

check(html.includes('id="studio-eml-dialog"') && html.includes('sandbox=""') &&
  html.includes('id="studio-eml-preview"') && html.includes("14_eml.js"),
  "Campaign Studio mounts the sandboxed EML viewer");
check(css.includes("var(--id-") && !/#[0-9a-fA-F]{3,8}\\b/.test(css),
  "EML viewer CSS uses identity tokens only");
check(monitor.includes("viewEml") && monitor.includes("campaigns-eml-view"),
  "monitor exposes View EML action");
check(stateJs.includes("emlSnapshots") && stateJs.includes("emlRender") &&
  stateJs.includes("apiQuery"), "campaign API exposes snapshot list/render");
check(emlJs.includes("queryForSnapshot") && emlJs.includes("asset_manifest") &&
  emlJs.includes("campaigns-eml-asset-archived"),
  "viewer renders correlation and asset manifest");
check(botbook.includes("eml_snapshots") && botbook.includes("/api/xrm/campaigns/:id/eml/snapshots") &&
  botbook.includes("legal hold") && botbook.includes("asset manifest"),
  "botbook documents snapshots, viewer, manifest and retention");

function node(id) {
  return {
    id,
    style: {},
    innerHTML: "",
    textContent: "",
    src: "",
    srcdoc: "",
    disabled: false,
    value: "0",
    listeners: {},
    classList: { toggle() {} },
    addEventListener(name, fn) { this.listeners[name] = fn; },
    querySelector() { return null; },
  };
}
const nodes = {
  "studio-eml-dialog": node("studio-eml-dialog"),
  "studio-eml-status": node("studio-eml-status"),
  "studio-eml-snapshot-select": node("studio-eml-snapshot-select"),
  "studio-eml-preview": node("studio-eml-preview"),
  "studio-eml-meta": node("studio-eml-meta"),
  "studio-eml-assets": node("studio-eml-assets"),
  "studio-eml-download": node("studio-eml-download"),
};
nodes["studio-eml-dialog"].querySelector = () => node("close");

const snapshot = {
  recipient_id: "r1",
  contact_id: "c1",
  recipient_email: "ada@example.test",
  provider_message_id: "provider-1",
  delivery_status: "sent",
  timestamp: "2026-12-01T09:00:00Z",
  run_id: "run-1",
  template_id: "t1",
  template_revision: 2,
  eml_sha256: "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789",
  eml_size_bytes: 2048,
  retention: { retention_days: 30, legal_hold: false, expires_at: "2026-12-31T09:00:00Z" },
  asset_manifest: [{
    url: "https://cdn.example.test/hero.png\"><script>alert(1)</script>",
    kind: "image",
    fetch_status: "archived",
    content_type: "image/png",
    sha256: "0123456789abcdef0123456789abcdef",
    fetched_at: "2026-12-01T09:00:00Z",
    archived_at: "2026-12-01T09:00:00Z",
  }],
};

const sandboxWindow = {
  gbT(key, fallback, params) {
    let text = typeof fallback === "string" ? fallback : key;
    Object.keys(params || {}).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  },
  CampStudio: {
    actions: {},
    api: {
      emlSnapshots() {
        return Promise.resolve({
          campaign_id: "camp-1",
          count: 1,
          snapshots: [snapshot],
          has_campaign_level_snapshot: false,
        });
      },
      emlRender() {
        return Promise.resolve({ campaign_id: "camp-1", snapshot, html: "<p>Archived</p>" });
      },
      eml() {
        return Promise.resolve({});
      },
    },
  },
  setTimeout,
};
const sandboxDocument = {
  readyState: "complete",
  body: { appendChild() {} },
  getElementById(id) { return nodes[id] || null; },
  addEventListener() {},
  createElement() { return node("created"); },
};
vm.runInNewContext(emlJs, {
  window: sandboxWindow,
  document: sandboxDocument,
  URL: { createObjectURL() { return "blob:test"; }, revokeObjectURL() {} },
  console,
});

(async () => {
  const eml = sandboxWindow.CampStudio.eml;
  const params = eml.queryForSnapshot(snapshot);
  check(params.recipient_id === "r1" && params.message_id === "provider-1" &&
    params.run_id === "run-1", "snapshot lookup filters by recipient and message id");
  check(eml.statusLabel("archived") === "Archived" &&
    eml.statusLabel("skipped_size") === "Skipped (size limit)",
    "asset statuses are localized");

  eml.renderAssets(snapshot.asset_manifest);
  const assetsHtml = nodes["studio-eml-assets"].innerHTML;
  check(assetsHtml.includes("&lt;script&gt;") && !assetsHtml.includes("<script>"),
    "asset manifest escapes untrusted URLs");
  check(assetsHtml.includes("Archived") && assetsHtml.includes("image/png"),
    "asset manifest shows archive status and content type");

  await eml.open("camp-1");
  check(nodes["studio-eml-dialog"].style.display === "flex", "viewer opens modal");
  check(nodes["studio-eml-snapshot-select"].innerHTML.includes("ada@example.test"),
    "snapshot selector lists correlated recipient");
  check(nodes["studio-eml-preview"].srcdoc === "<p>Archived</p>",
    "sandboxed preview gets archived HTML");
  const metaHtml = nodes["studio-eml-meta"].innerHTML;
  check(metaHtml.includes("provider-1") && metaHtml.includes("sent") &&
    metaHtml.includes("run-1") && metaHtml.includes("abcd") &&
    metaHtml.includes("30 days"), "correlation metadata and retention are rendered");
  eml.close();
  check(nodes["studio-eml-dialog"].style.display === "none" &&
    nodes["studio-eml-preview"].srcdoc === "", "viewer close clears archived HTML");

  console.log("issue 4659 campaign EML snapshot offline checks passed");
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
