"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const home = require("../js/cloud-home-first-bot.js");

function fixture() {
  const root = {
    nodeType: 1, attrs: {}, innerHTML: "",
    setAttribute(key, value) { this.attrs[key] = value; },
    addEventListener() {},
  };
  const pending = [];
  const controller = home.mount(root, {
    fetch(url) {
      return new Promise(resolve => pending.push({ url, resolve }));
    },
  });
  return { root, controller, pending };
}
function respond(requests, bot, plan, status = 200) {
  assert.equal(requests.length, 2);
  requests.forEach(({ url, resolve }) => {
    const payload = url.endsWith("/bots")
      ? { bots: [{ id: bot, slug: bot, name: bot, is_active: true }] }
      : { organizations: [{ plan }] };
    resolve({ ok: status === 200, status, json: async () => payload });
  });
}
const tick = () => new Promise(setImmediate);
for (const status of [200, 401]) {
  test("a delayed " + status + " cannot replace the refreshed workspace", async () => {
    const { root, controller, pending } = fixture();
    await tick();
    const old = pending.splice(0);
    const current = controller.reload();
    await tick();
    respond(pending.splice(0), "current-bot", "standard");
    await current;
    const currentHtml = root.innerHTML;
    assert.match(currentHtml, /current-bot/);
    respond(old, "old-bot", "free", status);
    await tick();
    assert.equal(root.innerHTML, currentHtml);
    assert.equal(controller.getIdentity().lead.id, "current-bot");
    const retry = controller.reload();
    assert.equal(controller.getIdentity(), null);
    assert.doesNotMatch(root.innerHTML, /current-bot/);
    await tick();
    respond(pending.splice(0), "unavailable", "free", 503);
    await retry;
    assert.equal(root.attrs["data-chfb-state"], "error");
    assert.equal(controller.getIdentity(), null);
  });
}

test("local Cloud opens its paired Suite while hosted Cloud keeps the configured domain", () => {
  const vm = require("node:vm");
  const source = require("node:fs").readFileSync(require.resolve("../js/cloud-home-first-bot.js"), "utf8");
  const window = { location: { hostname: "localhost" } };
  vm.runInNewContext(source, { window });
  const options = { chatBase: "http://localhost:3000", platformDomain: "bots.example" };
  const url = () => window.CloudHomeFirstBot.buildChatUrl({ slug: "zephyr" }, options);
  assert.equal(url(), "http://localhost:3000/zephyr");
  window.location.hostname = "cloud.example";
  assert.equal(url(), "https://zephyr.bots.example");
  window.location.hostname = "localhost";
  options.chatBase = "https://localhost.example";
  assert.equal(url(), "https://zephyr.bots.example");
});
