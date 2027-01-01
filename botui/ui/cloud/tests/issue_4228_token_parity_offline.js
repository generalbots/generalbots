"use strict";
/* #4228 — Cloud and Assistant shells consume one canonical identity contract.
 * Run: node botui/ui/cloud/tests/issue_4228_token_parity_offline.js */
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const repo = path.resolve(__dirname, "../../../..");
const read = file => fs.readFileSync(path.join(repo, file), "utf8");

test("Cloud and Assistant both load the canonical identity token sheet", () => {
  const tokenHref = '/suite/css/identity-tokens.css';
  for (const [surface, html] of [
    ["Cloud", read("botui/ui/cloud/index.html")],
    ["Assistant", read("botui/ui/suite/assistant/assistant.html")]
  ]) {
    assert.match(html, new RegExp(`<link\\b(?=[^>]*href=["']${tokenHref.replaceAll("/", "\\/")}["'])[^>]*>`),
      `${surface} HTML loads the canonical token sheet`);
  }
});

test("both shell styles reference the same canonical base tokens", () => {
  const tokens = read("botui/ui/suite/css/identity-tokens.css");
  const assistant = read("botui/ui/suite/assistant/assistant-canonical.css");
  const cloud = ["01_base.css", "02_nav.css", "03_context.css", "04_responsive.css"]
    .map(file => read(`botui/ui/cloud/css/cloud-shell/${file}`)).join("\n");
  const shared = [
    "paper", "text", "font-sans", "text-base", "line", "accent",
    "radius-control", "space-3", "focus"
  ];

  for (const token of shared) {
    assert.match(tokens, new RegExp(`--id-${token}\\s*:`), `canonical sheet defines --id-${token}`);
    assert.match(assistant, new RegExp(`var\\(--id-${token}(?:\\s*,|\\))`),
      `Assistant consumes --id-${token}`);
    assert.match(cloud, new RegExp(`var\\(--id-${token}(?:\\s*,|\\))`),
      `Cloud consumes --id-${token}`);
  }
});


test("Cloud resolves the shared text size without consuming browser zoom shortcuts", () => {
  const vm = require("node:vm");
  const source = read("botui/ui/suite/identity/textsize.js");
  const cloud = read("botui/ui/cloud/dashboard.html");
  assert.match(cloud, /<script src="\/shared\/identity\/textsize\.js" data-native-zoom>/);

  function checkTextSize(useNativeZoom) {
    const tokens = new Map();
    let onKeydown;
    vm.runInNewContext(source, {
      localStorage: { getItem() { return null; }, setItem() {} },
      document: {
        documentElement: {
          style: { setProperty: (name, value) => tokens.set(name, value) }
        },
        currentScript: { hasAttribute: name => name === "data-native-zoom" && useNativeZoom },
        addEventListener: (name, listener) => { if (name === "keydown") onKeydown = listener; }
      },
      window: {}
    });
    assert.equal(tokens.get("--id-text-base"), "16px");
    let prevented = false;
    onKeydown({ ctrlKey: true, key: "=", preventDefault() { prevented = true; } });
    assert.equal(prevented, !useNativeZoom);
    assert.equal(tokens.get("--id-text-base"), useNativeZoom ? "16px" : "18px");
  }

  checkTextSize(true);
  checkTextSize(false);
});
