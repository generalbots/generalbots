"use strict";
/*
 * #3658 — extract the Assistant rail and panel frame for XRM, People, HR and
 * Settings.
 *
 * The frame is one opt-in contract (css/gb-frame.css + js/gb-frame.js): the
 * Assistant's 6px frame inset/gap, a 1px identity border with panel radius on
 * every surface, a 264px rail that collapses to 48px, and ONE navigation model
 * that becomes a select below 900px of frame width. Adopting it must not
 * replace an app's views, scroll or unsaved state, so the tests drive the
 * shipped adapter over a tiny DOM instead of re-rendering the apps.
 *
 * Offline only: file reads plus the shared harness. No server, browser or
 * network is used; the live visual comparison against /assistant stays in the
 * issue's UAT matrix.
 *
 * Run: node botui/ui/suite/tests/issue_3658_offline.js
 */
var fs = require("fs");
var path = require("path");
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var src = h.src;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

var ROOT = path.resolve(__dirname, "../../../..");
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

function sandboxWithFrame() {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  load("js/gb-frame.js", sandbox);
  return { doc: doc, sandbox: sandbox, frame: sandbox.context.GBFrame };
}

function button(doc, view, label) {
  var el = doc.createElement("button");
  el.setAttribute("data-gb-view", view);
  el.textContent = label || view;
  return el;
}

function demoRoot(doc, width) {
  var root = doc.createElement("div");
  root.setAttribute("data-gb-frame", "demo");
  root.getBoundingClientRect = function () { return { width: width || 1200 }; };
  var header = doc.createElement("header");
  header.className = "demo-header";
  var rail = doc.createElement("nav");
  rail.className = "demo-rail";
  ["one", "two", "three"].forEach(function (view) { rail.appendChild(button(doc, view)); });
  var content = doc.createElement("div");
  content.className = "demo-content";
  root.appendChild(header);
  root.appendChild(rail);
  root.appendChild(content);
  doc.body.appendChild(root);
  return { root: root, header: header, rail: rail, content: content };
}

function classChildren(parent, name) {
  return parent.children.filter(function (child) {
    return (" " + child.className + " ").indexOf(" " + name + " ") >= 0;
  });
}

function byClass(root, selector) {
  return root.querySelector(selector);
}

/* == 1. One contract shared by stylesheet and adapter ==================== */
test("the stylesheet and js/gb-frame.js agree on the Assistant frame metrics", function () {
  var css = src("css/gb-frame.css");
  function px(name) {
    var match = new RegExp("--" + name + ":\\s*(\\d+)px").exec(css);
    assert(match, "--" + name + " is declared in gb-frame.css");
    return Number(match[1]);
  }
  var contract = sandboxWithFrame().frame.contract;
  assert(px("gb-frame-inset") === contract.inset, "frame inset matches the adapter");
  assert(px("gb-frame-rail-width") === contract.railWidth, "expanded rail matches (264px)");
  assert(px("gb-frame-rail-collapsed") === contract.railCollapsed, "collapsed rail matches (48px)");
  assert(px("gb-frame-compact-at") === contract.compactAt, "compact breakpoint matches (900px)");
  assert(contract.inset === 6 && contract.gap === 6, "6px Assistant inset and gap");
  assert(/gap:\s*var\(--gb-frame-gap\)/.test(css), "the frame gap token drives the grid gap");
  assert(/border:\s*1px solid var\(--id-line\)/.test(css), "1px identity border on the surfaces");
  assert(/border-radius:\s*var\(--id-radius-panel\)/.test(css), "panel radius on the surfaces");
});

test("the frame never introduces its own palette or type", function () {
  var css = src("css/gb-frame.css");
  var offenders = css.split("\n").filter(function (line) {
    if (/^\s*(\/\*|\*)/.test(line)) return false;
    var declaration = line.replace(/\/\*.*\*\//g, "");
    return /#[0-9a-fA-F]{3,8}\b/.test(declaration) || /\b(rgb|rgba|hsl|hsla)\(/.test(declaration);
  });
  assert(offenders.length === 0, "hardcoded colours survive: " + offenders.slice(0, 3).join(" | "));

  var fonts = css.split("\n").filter(function (line) {
    return /^\s*font(-family)?:/.test(line) && !/var\(--id-/.test(line);
  });
  assert(fonts.length === 0, "every font declaration uses an identity token");
});

/* == 2. The four apps opt in with the same slots ======================== */
test("XRM, People, HR and Settings share the frame assets and slot names", function () {
  var assets = [/\/suite\/css\/gb-frame\.css/, /\/suite\/js\/gb-frame\.js/, /\/suite\/js\/gb-frame-apps\.js/];
  function optIn(file, id) {
    var html = src(file);
    var pattern = new RegExp('data-gb-frame="' + id + '"');
    assert(pattern.test(html), file + " opts in as " + id);
    assets.forEach(function (asset) {
      assert(asset.test(html), file + " loads " + asset);
    });
  }
  optIn("xrm/xrm.html", "xrm");
  optIn("people/people.html", "people");
  optIn("hr/hr.html", "hr");

  // Settings is a shared boot document; its rail partial carries the assets
  // and the frame finds the root through data-gb-app="settings".
  var sidebar = src("settings/partials/00_sidebar.html");
  assets.forEach(function (asset) {
    assert(asset.test(sidebar), "the Settings rail partial loads " + asset);
  });
  assert(/settings-layout/.test(src("settings/index.html")), "the Settings root keeps settings-layout");
  assert(/data-gb-app="settings"/.test(src("settings/index.html")), "the Settings root identifies the app");

  var apps = src("js/gb-frame-apps.js");
  ["xrm", "people", "hr", "settings"].forEach(function (id) {
    assert(new RegExp(id + ":\\s*\\{").test(apps), "gb-frame-apps.js declares the " + id + " spec");
  });
  assert(/people:\s*\{[\s\S]*?rail:\s*"\.tab-nav"/.test(apps), "People binds its tab strip as the rail");
  assert(/hr:\s*\{[\s\S]*?rail:\s*"\.tab-bar"/.test(apps), "HR binds its tab bar as the rail");
  assert(/settings:\s*\{[\s\S]*?commands:\s*"\.settings-find"/.test(apps),
    "Settings moves the find command into the header");
});

test("each app stops owning a second navigation system", function () {
  assert(!/width:\s*198px/.test(src("xrm/xrm-workspace.css")), "the XRM rail no longer pins 198px");
  assert(/\.xrm-container\.gb-frame > \.xrm-tabs/.test(src("xrm/xrm-workspace.css")),
    "the XRM rail is a frame slot");
  assert(/\.people-container\.gb-frame > \.tab-nav[\s\S]*?flex-direction:\s*column/.test(
    src("people/people-layout-search.css")), "People's strip becomes the vertical rail");
  assert(/\.hr-app\.gb-frame > \.tab-bar[\s\S]*?flex-direction:\s*column/.test(src("hr/hr-frame.css")),
    "HR's tab bar becomes the vertical rail");
  assert(/\.settings-layout\.gb-frame \.mobile-menu-toggle/.test(src("css/gb-frame.css")),
    "the Settings drawer toggle leaves the layout inside the frame");
  assert(/frameActive\(\)/.test(src("settings/settings-nav.js")),
    "settings-nav never opens a second navigation in frame mode");
});

/* == 3. Adopting the frame keeps one model and one state ================ */
test("adopt() labels the existing slots and creates one toggle and one select", function () {
  var env = sandboxWithFrame();
  var doc = env.doc;
  var dom = demoRoot(doc);
  var seen = [];
  var state = env.frame.adopt(dom.root, {
    rail: ".demo-rail", header: ".demo-header", content: ".demo-content",
    persist: "demo", items: dom.rail.children.slice(),
    activate: function (view) { seen.push(view); },
  });

  assert(state, "adopt returns the frame state");
  assert(dom.root.classList.contains("gb-frame"), "the root becomes the frame");
  assert(dom.rail.classList.contains("gb-frame-rail"), "the existing rail keeps its markup");
  assert(dom.header.classList.contains("gb-frame-header"), "the header is the commands slot");
  assert(dom.content.classList.contains("gb-frame-content"), "the content keeps its node");

  var toggle = byClass(dom.root, ".gb-frame-toggle");
  assert(toggle && state.toggle === toggle, "one collapse control is created in the header");
  assert(toggle.getAttribute("aria-expanded") === "true", "expanded is announced");
  assert(toggle.getAttribute("aria-controls") === dom.rail.id, "the toggle names the rail");

  var select = state.select;
  assert(select.classList.contains("gb-frame-nav-select"), "one compact select is created");
  assert(select.children.length === 3, "the select carries every destination");
  assert(select.children[1].value === "two", "the option value is the same view id");
  assert(select.hidden === true, "the select is hidden while the rail is expanded");

  dom.rail.children.forEach(function (item) {
    assert(item.classList.contains("gb-frame-nav-item"), "every destination joins the model");
    assert(item.getAttribute("title"), "collapsed destinations keep a title");
    assert(item.getAttribute("data-gb-glyph") === item.textContent.charAt(0).toUpperCase(),
      "text-only items keep an initial");
  });

  select.value = "two";
  select._listeners.change[0]();
  assert(seen.join(",") === "two", "the select runs the app's one activate()");

  dom.rail.children[0].classList.add("active");
  state.frame.measure();
  assert(select.value === "one", "the rail's active item feeds the same select");
});

test("width switches presentation: rail, then one select, then rail again", function () {
  var env = sandboxWithFrame();
  var dom = demoRoot(env.doc, 1200);
  var state = env.frame.adopt(dom.root, {
    rail: ".demo-rail", header: ".demo-header", content: ".demo-content", persist: "demo",
    items: dom.rail.children.slice(),
  });
  assert(env.frame.isCompactWidth(900), "900px of frame width is compact");
  assert(!env.frame.isCompactWidth(901), "901px keeps the rail");

  state.frame.setCompact(true);
  assert(dom.root.classList.contains("is-compact"), "compact mode is on the frame");
  assert(dom.rail.hidden === true, "the rail leaves the layout");
  assert(state.select.hidden === false && state.select.tabIndex === 0, "the select carries navigation");
  assert(state.toggle.hidden === true, "the collapse control leaves compact mode");

  state.frame.setCompact(false);
  assert(dom.rail.hidden === false && state.select.hidden === true,
    "expanding restores the rail and hides the select");
});

test("collapse announces state, Escape closes and focus returns, state persists", function () {
  var env = sandboxWithFrame();
  var store = {
    data: {},
    getItem: function (key) { return key in this.data ? this.data[key] : null; },
    setItem: function (key, value) { this.data[key] = String(value); },
  };
  env.sandbox.context.localStorage = store;

  var dom = demoRoot(env.doc);
  var state = env.frame.adopt(dom.root, {
    rail: ".demo-rail", header: ".demo-header", content: ".demo-content", persist: "demo",
    items: dom.rail.children.slice(),
  });
  assert(state.frame.collapsed === false, "starts expanded");

  state.frame.setCollapsed(true);
  assert(dom.rail.classList.contains("is-collapsed"), "the rail collapses to the 48px class");
  assert(state.toggle.getAttribute("aria-expanded") === "false", "collapse is announced");
  assert(store.data["gb-frame:demo:rail-collapsed"] === "1", "the choice is persisted");

  state.frame.setCollapsed(false);
  dom.rail.children[0].focus();
  dom.root._listeners.keydown[0]({
    key: "Escape",
    target: dom.rail.children[0],
    preventDefault: function () {},
  });
  assert(state.frame.collapsed === true, "Escape collapses the rail");
  assert(env.doc.activeElement === state.toggle, "focus returns to the toggle");

  var again = demoRoot(env.doc);
  var restored = env.frame.adopt(again.root, {
    rail: ".demo-rail", header: ".demo-header", content: ".demo-content", persist: "demo",
    items: again.rail.children.slice(),
  });
  assert(restored.frame.collapsed === true, "reopening restores the collapsed rail");
});

test("adopt is idempotent and survives a swapped rail without duplicate controls", function () {
  var env = sandboxWithFrame();
  var dom = demoRoot(env.doc);
  var first = env.frame.adopt(dom.root, {
    rail: ".demo-rail", header: ".demo-header", content: ".demo-content", persist: "demo",
    items: dom.rail.children.slice(),
  });
  assert(classChildren(dom.header, "gb-frame-toggle").length === 1, "one toggle after the first adopt");
  assert(classChildren(dom.header, "gb-frame-nav-select").length === 1, "one select after the first adopt");

  var again = env.frame.adopt(dom.root, {
    rail: ".demo-rail", header: ".demo-header", content: ".demo-content", persist: "demo",
    items: dom.rail.children.slice(),
  });
  assert(again === first, "a second adopt returns the same state");
  assert(classChildren(dom.header, "gb-frame-toggle").length === 1, "no duplicate toggle");
  assert(classChildren(dom.header, "gb-frame-nav-select").length === 1, "no duplicate select");

  dom.root.removeChild(dom.rail);
  var rail = env.doc.createElement("nav");
  rail.className = "demo-rail";
  ["alpha", "beta"].forEach(function (view) { rail.appendChild(button(env.doc, view)); });
  dom.root.appendChild(rail);
  var swapped = env.frame.adopt(dom.root, {
    rail: ".demo-rail", header: ".demo-header", content: ".demo-content", persist: "demo",
    items: rail.children.slice(),
  });
  assert(swapped !== first && swapped.rail === rail, "the swapped rail is bound");
  assert(classChildren(dom.header, "gb-frame-toggle").length === 1, "still one toggle");
  assert(swapped.select.children.length === 2, "the select follows the new destinations");
});

test("Settings moves its find command into a real header before the content", function () {
  var env = sandboxWithFrame();
  var doc = env.doc;
  var root = doc.createElement("div");
  root.className = "settings-layout";
  root.setAttribute("data-gb-app", "settings");
  var rail = doc.createElement("aside");
  rail.className = "settings-sidebar";
  var find = doc.createElement("div");
  find.className = "settings-find";
  rail.appendChild(find);
  var content = doc.createElement("main");
  content.className = "settings-main";
  root.appendChild(rail);
  root.appendChild(content);
  doc.body.appendChild(root);

  var profile = doc.createElement("a");
  profile.setAttribute("href", "#profile");
  profile.textContent = "Profile";
  var security = doc.createElement("a");
  security.setAttribute("href", "#security");
  security.textContent = "Security";
  rail.appendChild(profile);
  rail.appendChild(security);

  var state = env.frame.adopt(root, {
    rail: ".settings-sidebar",
    header: ".settings-frame-header",
    headerFallback: true,
    content: ".settings-main",
    commands: ".settings-find",
    items: [profile, security],
    persist: "settings",
  });
  assert(state.header, "a header slot is created when the page has none");
  assert(root.children.indexOf(state.header) < root.children.indexOf(content),
    "the header sits before the content column");
  assert(state.header.contains(find), "the find command belongs to the header");
  assert(state.select.children.length === 2, "both destinations reach the compact select");
  assert(state.select.children[0].value === "profile", "the anchor hash is the view id");

  // The Settings rail is swapped by htmx on its own: the generated header and
  // the moved command must survive that, or the find field disappears.
  root.removeChild(rail);
  var rail2 = doc.createElement("aside");
  rail2.className = "settings-sidebar";
  var appearance = doc.createElement("a");
  appearance.setAttribute("href", "#appearance");
  appearance.textContent = "Appearance";
  rail2.appendChild(appearance);
  root.appendChild(rail2);
  var again = env.frame.adopt(root, {
    rail: ".settings-sidebar",
    header: ".settings-frame-header",
    headerFallback: true,
    content: ".settings-main",
    commands: ".settings-find",
    items: [appearance],
    persist: "settings",
  });
  assert(again.header === state.header, "the generated header survives the rail swap");
  assert(again.header.contains(find), "the find command stays mounted");
  assert(classChildren(root, "gb-frame-header").length === 1, "no duplicate header");
  assert(again.select.children.length === 1, "the select follows the swapped destinations");
});

/* == 4. Registry, i18n and boot hooks ================================== */
test("the app registry exposes exactly the four opt-ins and boots on swaps", function () {
  var doc = makeDocument();
  var sandbox = makeSandbox(doc);
  load("js/gb-frame.js", sandbox);
  var root = doc.createElement("div");
  root.setAttribute("data-gb-frame", "hr");
  root.getBoundingClientRect = function () { return { width: 1200 }; };
  var header = doc.createElement("header");
  header.className = "app-header";
  var rail = doc.createElement("nav");
  rail.className = "tab-bar";
  ["employees", "payroll"].forEach(function (view) {
    var tab = doc.createElement("button");
    tab.className = "tab";
    tab.setAttribute("data-tab", view);
    tab.textContent = view;
    rail.appendChild(tab);
  });
  var content = doc.createElement("div");
  content.className = "hr-frame-content";
  root.appendChild(header);
  root.appendChild(rail);
  root.appendChild(content);
  doc.body.appendChild(root);
  doc.querySelectorAll = function (selector) {
    if (selector === "[data-gb-frame]") return [root];
    if (selector === "[data-gb-app='settings'].gb-app") return [];
    return [];
  };
  load("js/gb-frame-apps.js", sandbox);

  var apps = sandbox.context.GBFrameApps.specs;
  assert(Object.keys(apps).sort().join(",") === "hr,people,settings,xrm", "four app specs");
  Object.keys(apps).forEach(function (id) {
    assert(apps[id].rail && apps[id].persist, id + " declares a rail and a persisted id");
  });
  assert(root.classList.contains("gb-frame"), "auto-init adopts the opted-in root");
  assert(doc._listeners["htmx:afterSwap"], "swapped fragments re-run the adoption");
  doc._listeners["htmx:afterSwap"].forEach(function (handler) { handler(); });
  assert(root.classList.contains("gb-frame"), "re-running the swap hook is safe");
});

test("the compact select has a name in all ten locale catalogs", function () {
  LOCALES.forEach(function (locale) {
    var file = path.join(ROOT, "botlib", "locales", locale, "desktop.ftl");
    var text = fs.readFileSync(file, "utf8");
    assert(/^gb-frame-nav-label = .+$/m.test(text), locale + " carries gb-frame-nav-label");
    assert(/^sidebar-toggle = .+$/m.test(text), locale + " keeps the toggle label the frame reuses");
  });
});

h.finish();
