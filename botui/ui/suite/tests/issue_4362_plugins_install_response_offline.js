"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const workflow = fs.readFileSync(path.join(__dirname, "../plugins/plugins-workflow.js"), "utf8");
const state = fs.readFileSync(path.join(__dirname, "../plugins/plugins-state.js"), "utf8");

function node(attrs = {}) {
  return {
    getAttribute(key) { return attrs[key] ?? null; },
    setAttribute(key, value) { attrs[key] = value; },
    removeAttribute(key) { delete attrs[key]; },
    appendChild(child) { this.notice = child; },
    querySelector() { return null; }
  };
}

async function submit(status, signing, version) {
  const toggle = node();
  function list(key, value) {
    const root = node({ "data-signing": key, "data-support": "supported" });
    const cards = value ? [node({ "data-plugin-name": "sample", "data-plugin-version": value })] : [];
    root.querySelectorAll = selector => {
      if (selector === ".plugin-card") return cards;
      if (selector === '[hx-post$="/toggle"]') return [toggle];
      return [];
    };
    return root;
  }
  const current = list("configured", "1.0");
  const reply = list(signing, version);
  reply.setAttribute("data-plugin-upload", version ? "installed" : "denied");
  const install = node();
  const nodes = {
    "plugin-list": current, "pluginUploadBtn": node(), "plugin-preview": node(),
    "plugins-status": node(), "plugin-preview-status": node()
  };
  current.replaceWith = root => { nodes["plugin-list"] = root; };
  let requests = 0;
  const context = vm.createContext({
    window: {},
    document: {
      getElementById: id => nodes[id],
      querySelector: selector => selector === "[data-plugin-preview-install]" ? install : null,
      querySelectorAll: () => [],
      createElement: tag => tag === "template"
        ? { content: { querySelector: selector => selector === "#plugin-list" ? reply : null } }
        : node()
    },
    FormData: class { append() {} },
    async fetch() {
      requests++;
      return { status, text: async () => "fixture" };
    }
  });
  vm.runInContext(state, context);
  // Drive the real confirm handler with a previously reviewed, inert manifest.
  vm.runInContext(workflow.slice(0, workflow.indexOf("    function boot()")) + `
    pendingFile = {};
    pendingName = "sample";
    pendingVersion = "2.0";
    installPending();
    installPending();
  })();`, context);
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(requests, 1);
  const visible = nodes["plugin-list"];
  const notice = (nodes["plugin-preview"].hidden ? nodes["plugins-status"] : nodes["plugin-preview-status"]).notice;
  return { current, visible, toggle, install, upload: nodes.pluginUploadBtn, notice };
}

async function main() {
  const denied = await submit(403, "missing", null);
  assert.equal(denied.visible, denied.current, "signing refusal must retain the installed list");
  assert.equal(denied.visible.querySelectorAll(".plugin-card")[0].getAttribute("data-plugin-version"), "1.0");
  assert.equal(denied.visible.getAttribute("data-signing"), "missing");
  assert.equal(denied.upload.disabled, true);
  assert.equal(denied.upload.getAttribute("aria-disabled"), "true");
  assert.equal(denied.install.disabled, true);
  assert.equal(denied.toggle.disabled, true);
  assert.match(denied.notice.textContent, /signing key/);

  for (const [status, version] of [[403, "2.0"], [200, "1.0"]]) {
    const rejected = await submit(status, "configured", version);
    assert.equal(rejected.visible, rejected.current);
    assert.equal(rejected.notice.getAttribute("role"), "alert");
  }
  const confirmed = await submit(200, "configured", "2.0");
  assert.notEqual(confirmed.visible, confirmed.current);
  assert.match(confirmed.notice.textContent, /Activation is a separate step/);
  console.log("issue 4362 plugin install response: PASS");
}

main().catch(error => { console.error(error); process.exitCode = 1; });
