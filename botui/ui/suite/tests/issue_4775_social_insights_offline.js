"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const read = file => fs.readFileSync(path.join(__dirname, "../social", file), "utf8");
const social = read("social.js");
const announcements = social.slice(social.indexOf("window.showAnnouncements ="),
  social.indexOf("        function escapeAttr"));
const analytics = read("social-analytics.js");

async function render(tab, status, body, stale = false) {
  const nodes = {};
  const view = {
    isConnected: true,
    querySelector(selector) {
      return nodes[selector] ||= { removeAttribute() {}, setAttribute() {} };
    }
  };
  const content = {
    isConnected: true,
    contains: node => node === view,
    querySelector: selector => selector.startsWith("[data-analytics-view=") ? view : null,
    replaceChildren(state) { this.message = state.message; }
  };
  const document = {
    querySelector: () => content,
    createElement: () => ({
      setAttribute() {},
      appendChild(child) { this.message = child.textContent; },
      get innerHTML() { return this.textContent.replaceAll("<", "&lt;"); }
    })
  };
  const window = { gbT: key => key, addEventListener() {} };
  let parsed = false;
  const fetch = async () => ({
    status, ok: status === 200,
    json() { parsed = true; return body; }
  });
  vm.runInNewContext(tab === "Analytics" ? analytics : announcements, {
    document, window, fetch, contentFor: () => content,
    beginContentLoad: () => 1, ownsContentLoad: () => content.isConnected
  });
  window["show" + tab]();
  if (stale) content.isConnected = false;
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(parsed, status === 200);
  return {
    message: tab === "Analytics" ? nodes["#analytics-status"].textContent : content.message,
    html: content.innerHTML, nodes
  };
}

(async () => {
  for (const tab of ["Analytics", "Announcements"]) {
    const key = "social-" + tab.toLowerCase();
    for (const status of [401, 403]) {
      assert.equal((await render(tab, status)).message, "error-permission-denied");
      assert.equal((await render(tab, status, null, true)).message, key + "-loading");
    }
    assert.equal((await render(tab, 500)).message, key + "-failed");
    assert.equal((await render(tab, 200, {})).message, key + "-failed");
  }
  for (const row of [null, {}, { content: 42 }]) {
    assert.equal((await render("Announcements", 200, [row])).message, "social-announcements-failed");
  }
  assert.equal((await render("Announcements", 200, [])).message, "social-announcements-empty");
  const { html } = await render("Announcements", 200, [{ content: "<notice>" }]);
  assert.match(html, /social-announcements/);
  assert.match(html, /&lt;notice>/);
  assert.doesNotMatch(html, /User|<notice>/);
  const result = await render("Analytics", 200, {
    total_posts: 3, total_comments: 0, total_reactions: 0, engagement_rate: null,
    reach: null, followers: null, best_times: null, engagement_history: []
  });
  assert.equal(result.nodes["#analytics-posts"].textContent, "3");
  assert.equal(result.message, "");
  console.log("Social analytics and announcements response handling: PASS");
})().catch(error => { console.error(error); process.exitCode = 1; });
