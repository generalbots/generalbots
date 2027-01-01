"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const home = require("../js/cloud-home-first-bot.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

function enrichedPayload(order = "forward") {
  const bots = [
    {
      id: "00000000-0000-0000-0000-000000000001",
      name: "First", slug: "first", org_id: "org-a",
      is_active: true, is_public: false, is_default_for_branch: true,
      created_at: "2026-01-01T00:00:00Z",
      is_first_bot: true, is_current_bot: true, is_newest_bot: false,
      role: "first", sort_order: 0
    },
    {
      id: "00000000-0000-0000-0000-000000000002",
      name: "Second", slug: "second", org_id: "org-a",
      is_active: true, is_public: true, is_default_for_branch: false,
      created_at: "2026-01-02T00:00:00Z",
      is_first_bot: false, is_current_bot: false, is_newest_bot: true,
      role: "new", sort_order: 1
    }
  ];
  return { bots: order === "forward" ? bots : bots.slice().reverse() };
}

test("server-enriched first and second bots keep roles regardless of response order", () => {
  for (const order of ["forward", "reverse"]) {
    const identity = home.identifyBots(enrichedPayload(order));
    assert.equal(identity.lead.slug, "first");
    assert.equal(identity.lead.role, "first");
    assert.equal(identity.newestBot.slug, "second");
    assert.equal(identity.newestBot.role, "new");
    assert.equal(identity.newestBot.is_newest_bot, true);
    assert.deepEqual(identity.bots.map((bot) => bot.org_id), ["org-a", "org-a"]);
  }
});

test("Home renders the current bot lead and the second bot as the New tile", () => {
  const html = home.renderHome({ plan: "free", bots: enrichedPayload("reverse") });
  assert.match(html, /data-chfb-bot-id="00000000-0000-0000-0000-000000000001" data-chfb-role="first"/);
  assert.match(html, /data-chfb-bot-id="00000000-0000-0000-0000-000000000002" data-chfb-role="new"/);
  assert.match(html, /Current bot/);
  assert.match(html, /chfb-badge-new[^>]*>New</);
  assert.match(html, /data-chfb-standard-invitation="true"/);
});

test("selected workspace tiles keep only bots with the selected org_id", () => {
  const bots = { bots: [
    { ...enrichedPayload().bots[0], org_id: "org-a" },
    { ...enrichedPayload().bots[1], org_id: "org-b", is_first_bot: false, is_current_bot: false }
  ] };
  const orgs = { organizations: [{ id: "org-a", plan: "free" }, { id: "org-b", plan: "standard" }] };
  const selected = home.workspaceResult(bots, orgs, "org-b");
  assert.equal(selected.payload.bots.length, 1);
  assert.equal(selected.payload.bots[0].org_id, "org-b");
  assert.equal(selected.plan, "", "multiple organizations do not produce a Free invitation");
  const defaultView = home.workspaceResult(bots, orgs, "default");
  assert.equal(defaultView.plan, "", "ambiguous default organization list is not treated as Free");
  assert.equal(home.planFromOrganizations({ organizations: [{ id: "org-a", plan: "free" }] }), "free");
});

test("catalog list uses shared deterministic order and enrichment with passthrough fields", () => {
  const catalog = read("botserver/crates/botcloud/src/api/catalog.rs");
  const helper = read("botserver/crates/botcloud/src/api/catalog/bot_list.rs");
  assert.match(catalog, /mod bot_list;/);
  assert.match(catalog, /bot_list::query\(/);
  assert.match(catalog, /bot_list::enrich\(/);
  assert.doesNotMatch(catalog, /ORDER BY b\.name/);
  assert.match(helper, /format!\(\"\{listed\}[^\"]*LIST_BOTS_ORDER_SQL/);
  assert.match(helper, /LIST_BOTS_ORDER_SQL/);
  assert.match(helper, /enrich_list_payload/);
  for (const field of ["org_id", "is_public", "creation_id", "provisioning_status"]) {
    assert.match(helper, new RegExp(`"${field}"`), `${field} is preserved through enrichment`);
  }
});
