#!/usr/bin/env node
"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const source = fs.readFileSync(path.join(__dirname, "../social/social.js"), "utf8");
function section(start, end) {
  const from = source.indexOf(start);
  const to = source.indexOf(end, from);
  assert.ok(from >= 0 && to > from);
  return source.slice(from, to);
}

function element(tag) {
  return {
    tag, children: [], isConnected: true,
    setAttribute() {},
    querySelector: () => null,
    closest: () => host,
    focus() { this.focused = true; },
    addEventListener(type, fn) { this[type] = fn; },
    appendChild(child) { this.children.push(child); },
    append(...children) { this.children.push(...children); },
    replaceChildren(...children) {
      this.html = "";
      this.children = children.flatMap(child => child.tag === "fragment" ? child.children : [child]);
    },
    set innerHTML(value) { this.html = value; this.children = []; },
    get innerHTML() { return this.html || (this.textContent || "").replaceAll("<", "&lt;"); }
  };
}
const content = element("div");
const host = { querySelector: () => content };
const window = { gbT: key => key };
const requests = [];
const fetch = url => new Promise(resolve => requests.push({ url, resolve }));
vm.runInNewContext([
  section("var contentLoadSequence", "function showNewPostModal"),
  section("function contentFor", '        (socialHost || document).querySelectorAll'),
  section("window.showFeed = function", "window.showAnnouncements = function"),
  section("function escapeHtml", "function escapeAttr")
].join("\n"), {
  window, socialHost: host, fetch,
  document: { createElement: element, createDocumentFragment: () => element("fragment") }
});

async function respond(request, body, status = 200) {
  request.resolve({ ok: status === 200, status, json: () => body });
  await new Promise(resolve => setImmediate(resolve));
}
const community = { id: "a&b", name: "A <group>", description: "First" };
async function openCommunity() {
  window.showCommunities();
  const list = requests.shift();
  assert.equal(list.url, "/api/social/communities");
  await respond(list, [{ id: "other", name: "Other" }, community]);
  const button = content.children[1].children[0];
  assert.equal(button.tag, "button");
  assert.equal(button.textContent, community.name);
  button.click();
  const [heading, results] = content.children;
  assert.equal(heading.textContent, community.name);
  assert.equal(heading.focused, true);
  const request = requests.shift();
  assert.equal(request.url, "/api/social/feed?community_id=a%26b");
  return { request, results };
}
const message = node => node.children[0].children[0].textContent;
(async () => {
  const first = await openCommunity();
  assert.equal(message(first.results), "social-feed-loading");
  await respond(first.request, { posts: [{ community_id: community.id, content: "Hello <group>" }] });
  assert.match(first.results.innerHTML, /Hello &lt;group>/);

  for (const [status, posts, expected] of [
    [200, [], "empty"], [403, [], "denied"], [500, [], "failed"],
    [200, [{ community_id: "other", content: "Wrong community" }], "failed"]
  ]) {
    const { request, results } = await openCommunity();
    await respond(request, { posts }, status);
    assert.equal(message(results), "social-feed-" + expected);
  }

  const pending = await openCommunity();
  window.showFeed();
  const all = requests.shift();
  assert.equal(all.url, "/api/social/feed");
  await respond(all, { posts: [{ content: "All posts" }] });
  await respond(pending.request, null, 403);
  assert.match(content.innerHTML, /All posts/);
  assert.equal(message(pending.results), "social-feed-loading");

  window.showCommunities();
  await respond(requests.shift(), [{ name: "Missing ID" }]);
  assert.equal(message(content), "social-communities-failed");
  console.log("issue 4775 community feed navigation: PASS");
})().catch(error => { console.error(error); process.exitCode = 1; });
