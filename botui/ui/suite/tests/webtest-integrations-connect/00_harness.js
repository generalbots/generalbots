"use strict";

// #3235 — offline harness for the Integrations connect form.
//
// The shipped suite modules are plain IIFEs on `window.GBIntegrationsCatalog`;
// they only touch `document` through the nodes a caller hands them, so a
// minimal node stub is enough to run them in a Node `vm` with no browser, no
// server and no cargo. The catalog payload comes from `catalog-fixture.json`,
// which is captured from the compile-time seed and re-checked against
// `provider_by_id` by
// `botserver/src/apps/integration_catalog/connect_form_fixture.rs`.

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var SUITE_DIR = path.resolve(__dirname, "..", "..");

// `03_details_panel.js` reads `namespace.detailsHelpers` at load time, so the
// two field/form modules must be evaluated first.
var MODULES = [
  "integrations/modules/01_state.js",
  "integrations/modules/02_source_kind.js",
  "integrations/modules/03_details_fields.js",
  "integrations/modules/03b_connect_form.js",
  "integrations/modules/03_details_panel.js",
];

var PASS = 0;
var FAIL = 0;
var RESULTS = [];

function test(name, fn) {
  try {
    fn();
    PASS++;
    RESULTS.push({ name: name, status: "PASS" });
  } catch (error) {
    FAIL++;
    RESULTS.push({ name: name, status: "FAIL", error: error.message });
  }
}

async function testAsync(name, fn) {
  try {
    await fn();
    PASS++;
    RESULTS.push({ name: name, status: "PASS" });
  } catch (error) {
    FAIL++;
    RESULTS.push({ name: name, status: "FAIL", error: error.message });
  }
}

function assert(condition, message) {
  if (!condition) throw new Error(message || "Assertion failed");
}

function assertEqual(actual, expected, message) {
  if (actual !== expected) {
    throw new Error((message || "value") + ": expected " + JSON.stringify(expected) + ", got " + JSON.stringify(actual));
  }
}

function readSuite(relPath) {
  return fs.readFileSync(path.join(SUITE_DIR, relPath), "utf8");
}

function catalog() {
  var raw = fs.readFileSync(path.join(__dirname, "catalog-fixture.json"), "utf8");
  return JSON.parse(raw);
}

function decode(value) {
  return String(value)
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, "\"")
    .replace(/&#39;/g, "'")
    .replace(/&amp;/g, "&");
}

function stripTags(html) {
  return decode(String(html).replace(/<[^>]*>/g, " ")).replace(/\s+/g, " ").trim();
}

function attribute(tag, name) {
  var match = new RegExp("\\b" + name + '="([^"]*)"').exec(tag);
  return match ? decode(match[1]) : null;
}

function hasAttribute(tag, name) {
  return new RegExp("\\s" + name + "(?=[\\s/>=])").test(tag);
}

function inputTags(html) {
  return String(html).match(/<input\b[^>]*>/g) || [];
}

/// One stub node per `<input>`/`<option>` found in the rendered HTML. The
/// modules address fields as `form.elements[field.key]`, exactly as a browser
/// does for a named control.
function elementFromTag(tag) {
  var attributes = {};
  var attributeRe = /([\w:-]+)(?:="([^"]*)")?/g;
  var body = tag.replace(/^<input\b|\/?>$/g, "");
  var match;
  while ((match = attributeRe.exec(body))) {
    attributes[match[1].toLowerCase()] = match[2] === undefined ? "" : decode(match[2]);
  }
  var node = {
    tagName: "INPUT",
    attributes: attributes,
    value: attributes.value === undefined ? "" : attributes.value,
    type: attributes.type || "text",
    name: attributes.name || "",
    hidden: false,
    disabled: false,
    textContent: "",
    hasAttribute: function (name) {
      return Object.prototype.hasOwnProperty.call(attributes, name.toLowerCase());
    },
    getAttribute: function (name) {
      var key = name.toLowerCase();
      return Object.prototype.hasOwnProperty.call(attributes, key) ? attributes[key] : null;
    },
    setAttribute: function (name, value) {
      attributes[name.toLowerCase()] = String(value);
    },
    removeAttribute: function (name) {
      delete attributes[name.toLowerCase()];
    },
    focus: function () {},
  };
  return node;
}

function buildForm(html) {
  var inputs = inputTags(html).map(elementFromTag);
  var elements = {};
  inputs.forEach(function (input) {
    if (input.name) elements[input.name] = input;
  });
  var option = /<option value="([^"]*)"/.exec(html);
  var visibility = elementFromTag('<input name="visibility" value="' + (option ? option[1] : "private") + '">');
  elements.visibility = visibility;
  var progress = elementFromTag('<input name="_progress">');
  var errorLine = elementFromTag('<input name="_error">');
  var successLine = elementFromTag('<input name="_success">');
  progress.hidden = true;
  errorLine.hidden = true;
  successLine.hidden = true;
  errorLine.textContent = "";
  successLine.textContent = "";
  var submit = elementFromTag('<input type="submit">');
  var bySelector = {
    "[data-connect-progress]": progress,
    "[data-connect-error]": errorLine,
    "[data-connect-success]": successLine,
    'button[type="submit"]': submit,
  };
  return {
    elements: elements,
    inputs: inputs,
    progress: progress,
    errorLine: errorLine,
    successLine: successLine,
    submit: submit,
    matches: function (selector) {
      return selector === "[data-connect-form]";
    },
    querySelector: function (selector) {
      return bySelector[selector] || null;
    },
    querySelectorAll: function (selector) {
      if (selector === "input" || selector === "input, textarea, select") return inputs;
      return [];
    },
    checkValidity: function () {
      return true;
    },
    reportValidity: function () {},
    reset: function () {},
  };
}

function load(options) {
  var opts = options || {};
  var windowStub = {
    location: { origin: "http://localhost:3000" },
    gbT: function (key, fallback) {
      return fallback;
    },
  };
  var sandbox = {
    window: windowStub,
    console: console,
    JSON: JSON,
    setTimeout: function () {
      return 0;
    },
    clearTimeout: function () {},
    document: {
      querySelector: function () {
        return null;
      },
      querySelectorAll: function () {
        return [];
      },
      addEventListener: function () {},
    },
  };
  var context = vm.createContext(sandbox);
  MODULES.forEach(function (relPath) {
    vm.runInContext(readSuite(relPath), context, { filename: relPath });
  });
  var namespace = windowStub.GBIntegrationsCatalog;
  assert(namespace && typeof namespace.renderDetails === "function", "the integrations modules must load");
  var requests = [];
  var announcements = [];
  var response = { id: "11111111-2222-3333-4444-555555555555" };
  namespace.context = namespace.context || {};
  namespace.context.botId = opts.botId || "99999999-8888-7777-6666-555555555555";
  namespace.context.botName = "Default";
  namespace.context.loaded = true;
  namespace.fetchJson = async function (url, config) {
    requests.push({ url: url, config: config || {} });
    if (config && config.method && config.method !== "GET") {
      return response;
    }
    return {};
  };
  namespace.fetchContext = async function () {
    return namespace.context;
  };
  namespace.announce = function (root, message) {
    announcements.push(message);
  };
  namespace.loadConnected = function () {};
  // Stand-in for `08_provider_source_data.js`, which only maps a provenance
  // token to its badge label; the detail panel needs it to render.
  if (typeof namespace.providerSourceLabel !== "function") {
    namespace.providerSourceLabel = function (source) {
      return source || "unknown";
    };
  }
  if (typeof namespace.providerSourceDescription !== "function") {
    namespace.providerSourceDescription = function (source) {
      return "Source " + (source || "unknown");
    };
  }
  var state = {
    uid: "uid-" + String(opts.botId || "test"),
    providers: [],
    providerMap: new Map(),
    selectedProviderId: "",
    rotateTarget: null,
    connectors: [],
    statusFilter: "all",
  };
  namespace.getState = function () {
    return state;
  };
  return {
    NS: namespace,
    state: state,
    requests: requests,
    announcements: announcements,
    providers: state.providers,
    provider: function (id) {
      return state.providerMap.get(id);
    },
    /// Loads every captured provider through the shipped normalizer, so the
    /// test sees the same object shape the app sees.
    loadCatalog: function () {
      var providers = catalog().providers.map(function (entry) {
        return namespace.normalizeProvider(entry);
      });
      providers.forEach(function (provider) {
        state.providers.push(provider);
        state.providerMap.set(provider.id, provider);
      });
      return providers;
    },
    open: function (providerId) {
      state.selectedProviderId = providerId;
      state.rotateTarget = null;
    },
  };
}

/// The handful of nodes `renderDetails` writes to.
function makeRoot() {
  function node() {
    return {
      innerHTML: "",
      textContent: "",
      hidden: false,
      setAttribute: function () {},
      removeAttribute: function () {},
      addEventListener: function () {},
      querySelector: function () {
        return null;
      },
      querySelectorAll: function () {
        return [];
      },
    };
  }
  var body = node();
  var title = node();
  var layer = node();
  layer.hidden = false;
  var panel = node();
  var bySelector = {
    "[data-detail-body]": body,
    "[data-detail-title]": title,
    "[data-detail-layer]": layer,
    "[data-detail-panel]": panel,
  };
  return {
    body: body,
    title: title,
    querySelector: function (selector) {
      return bySelector[selector] || null;
    },
    querySelectorAll: function () {
      return [];
    },
    addEventListener: function () {},
  };
}

function report() {
  console.log("\n" + "=".repeat(64));
  console.log("INTEGRATIONS CONNECT FORM / OFFLINE RESULTS (#3235)");
  console.log("=".repeat(64));
  RESULTS.forEach(function (result) {
    console.log("[" + result.status + "] " + result.name + (result.error ? " -- " + result.error : ""));
  });
  console.log("=".repeat(64));
  console.log("TOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
  console.log("=".repeat(64));
  process.exitCode = FAIL > 0 ? 1 : 0;
}

module.exports = {
  fs: fs,
  path: path,
  test: test,
  testAsync: testAsync,
  assert: assert,
  assertEqual: assertEqual,
  catalog: catalog,
  decode: decode,
  stripTags: stripTags,
  attribute: attribute,
  hasAttribute: hasAttribute,
  inputTags: inputTags,
  buildForm: buildForm,
  makeRoot: makeRoot,
  load: load,
  report: report,
};
