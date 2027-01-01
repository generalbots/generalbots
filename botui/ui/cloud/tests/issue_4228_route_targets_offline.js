"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const read = file => fs.readFileSync(path.join(__dirname, "..", file), "utf8");

test("machine and printing quotes use the configured contact destination", () => {
  const js = read("js/cloud.js");
  const destination = js.match(/contactUrl: '([^']+)'/)[1];
  assert.equal(new URL(destination).protocol, "https:");
  assert.match(js, /link\.href = CLOUD_CONFIG\.contactUrl/);
  for (const file of ["machines.html", "print3d.html"]) {
    const html = read(file);
    assert.doesNotMatch(html, /href="https:\/\/\//);
    const links = Array.from(html.matchAll(/data-cloud-contact href="([^"]+)"/g));
    assert.ok(links.length > 0);
    assert.ok(links.every(match => match[1] === destination));
  }
});

test("short navigation links retain full targets and an unavailable yearly control stays hidden", () => {
  const css = read("css/cloud-shell/03_context.css");
  const breadcrumb = css.split(".cloud-breadcrumb a {")[1].split("}")[0];
  assert.match(breadcrumb, /min-height: 44px/);
  assert.match(breadcrumb, /min-width: 44px/);
  const control = read("plans.html").match(/<label id="period-control"[^>]*>/)[0];
  assert.match(control, /hidden/);
  assert.doesNotMatch(control, /display:/);
  assert.match(css, /#period-control:not\(\[hidden\]\)/);
});

test("small-screen cards shrink independently of their tables and provider actions wrap", () => {
  const css = read("css/cloud-shell/04_responsive.css");
  assert.match(css, /:is\(\.domains-grid, \.bindings-grid, \.appstores-grid\)\s*\{\s*grid-template-columns: minmax\(0, 1fr\)/);
  assert.match(css, /\.provider-header,[^{}]+\{\s*flex-wrap: wrap/);
  for (const page of ["llm.html", "appstores.html", "marketplace.html"]) {
    assert.doesNotMatch(read(page), /<h1\b/, "the shared shell provides the page title");
  }
});

test("authentication theme radios keep a 44px target on both axes", () => {
  const rule = read("css/cloud-auth-providers.css").split(".cloud-theme-toggle button {")[1].split("}")[0];
  assert.match(rule, /min-width: 44px/);
  assert.match(rule, /min-height: 44px/);
});

test("the shell owns the Authentication page heading above the provider sections", () => {
  const html = read("admin.html");
  assert.doesNotMatch(html, /<h1\b/);
  assert.match(html, /<h2 id="auth-admin-title"/);
  assert.match(html, /<h3 id="auth-list-title"/);
  assert.match(html, /<h3 id="auth-detail-title" tabindex="-1"/);
  assert.match(read("js/cloud-auth-providers-render.js"), /<h4 id="provider-title-/);
});

test("SaaS Providers labels its section with the single top-bar heading", () => {
  const html = read("saas-providers.html");
  assert.equal(html.match(/<h1\b/g)?.length, 1);
  assert.match(html, /<h1 id="seller-title" class="mgmt-page-title"/);
  assert.match(html, /<section class="seller-admin" aria-labelledby="seller-title"/);
});

test("the Cloud language picker shows native names for every supported catalog", () => {
  const locales = JSON.parse(read("js/i18n-lite.js").match(/FALLBACK_LOCALES = (\[[^\]]+\])/)[1]);
  const window = { i18n: { getAvailableLocales: () => locales }, addEventListener() {} };
  const element = () => ({
    children: [], setAttribute() {}, getAttribute() {}, addEventListener() {},
    appendChild(node) { this.children.push(node); }
  });
  const document = { readyState: "loading", addEventListener() {}, createElement: element };
  require("node:vm").runInNewContext(read("js/i18n-switcher.js"), { window, document });
  const slot = element();
  window.GBLocaleSwitcher.mount(slot);
  const names = Object.fromEntries(slot.children[0].children.map(o => [o.value, o.textContent]));
  assert.equal(names.it, "Italiano");
  assert.equal(names.ru, "Русский");
  for (const locale of locales) assert.ok(names[locale] && names[locale] !== locale, locale);
});

test("Store uses a named native dialog and clears its login frame on dismissal", () => {
  const html = read("store.html");
  assert.match(html, /<dialog[^>]+id="signup-modal" aria-labelledby="signup-modal-title">/);
  assert.match(html, /<button[^>]+class="mgmt-modal-close"[^>]+autofocus/);
  const events = {};
  const switcher = {};
  const title = { setAttribute(k, v) { this[k] = v; } };
  const frame = { setAttribute: title.setAttribute };
  let opens = 0, focused = false;
  const dialog = {
    addEventListener(k, fn) { events[k] = fn; },
    showModal() { this.open = true; opens++; },
    close() { this.open = false; events.close(); },
    querySelector(selector) {
      return selector === ".store-auth-switch" ? switcher : { focus() { focused = true; } };
    }
  };
  const nodes = { "signup-modal": dialog, "signup-modal-title": title, "signup-iframe": frame };
  const context = {
    document: { getElementById: id => nodes[id] },
    window: { location: { origin: "http://localhost:4000" }, GB_LOGIN_URL: "http://localhost:5000",
      addEventListener() {}, gbT: key => key }
  };
  require("node:vm").runInNewContext(read("js/store/04_signup.js"), context);
  context.openEmbeddedSignup();
  assert.equal(title.textContent, "cloud-store-create-account");
  assert.equal(frame.title, title.textContent);
  assert.equal(switcher.hidden, false);
  context.switchEmbeddedAuth("login");
  assert.equal(opens, 1);
  assert.ok(focused && switcher.hidden);
  assert.equal(frame.title, "cloud-checkout-signin");
  assert.equal(new URL(frame.src).pathname, "/login");
  context.closeEmbeddedSignup();
  assert.equal(frame.src, "about:blank");
  assert.equal(dialog.open, false);
});
