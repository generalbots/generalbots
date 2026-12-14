"use strict";
/* #3296 — boot-budget regression harness for the chat parity surface.

   The chat page used to load sixteen assistant-parity <script> tags; the
   click-driven ones now load from 99_init.js and the shared Related/goal-picker
   modules from boot-budget.js. This harness proves the consolidation did not
   drop a capability:

   1. every parity module still registers the same `P.*` exports (executed
      against a stub DOM, not grepped);
   2. the two merged VM modules both export from the one merged file;
   3. the eager set in partials/chat.html is exactly the list that must exist
      before the first message renders, and nothing is wired twice;
   4. the late lists reference real files, keep 03 before 03b, and mount after
      load;
   5. the CSS kept every class the current JS emits (the dead port rules were
      removed, the dynamic block-state families were not);
   6. no touched file exceeds the 450-line limit.

   Run: node botui/ui/suite/tests/webtest-chat-parity-boot.js */
var assert = require("assert");
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var makeStub = require("./chat-parity-stub-dom").makeStub;

var ROOT = path.resolve(__dirname, "../../../..");
var PARITY = "botui/ui/suite/chat/assistant-parity/";
var CHAT = "botui/ui/suite/partials/chat.html";

function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function lines(rel) { return read(rel).split(/\r?\n/).length; }

/* Every parity file that ships today, with the `P.*` names it must export. */
var EXPORTS = {
  "01_workshop.js": ["workshop"],
  "02_model_dock.js": ["modelDock"],
  "03_drive_actions.js": ["driveActions"],
  "03b_drive_history.js": ["driveHistory"],
  "04_blocks.js": ["blocks"],
  "05_attach_panel.js": ["attachPanel"],
  "06_consent_vm.js": ["consentVm"],
  "06b_vm_bar.js": ["vmWait", "vmAllBar"],
  "07_agent_subscribe.js": ["agentSubscribe", "engineName", "engineNameByLimitKind"],
  "08_agent_gate.js": ["agentRuntimeReady"],
  "09_free_disclosure.js": [],
  "10_status.js": ["engine"],
  "11_send_guard.js": ["sendGuard"],
  "12_author_heading.js": ["authors"],
  "13_usage.js": ["usage"],
  "99_init.js": ["init"]
};

function loadExports(file) {
  var win = makeStub();
  var context = vm.createContext(win);
  var source = read(PARITY + file);
  vm.runInContext(source, context, { filename: PARITY + file });
  var P = context.window.GBChatAssistantParity || {};
  return Object.keys(P).sort();
}

var failures = [];
function check(name, fn) {
  try { fn(); } catch (error) { failures.push(name + ": " + error.message); }
}

check("exports", function () {
  Object.keys(EXPORTS).forEach(function (file) {
    var found = loadExports(file);
    EXPORTS[file].forEach(function (name) {
      assert(found.indexOf(name) !== -1, file + " no longer exports P." + name +
        " (has: " + found.join(", ") + ")");
    });
  });
});

check("merged-vm-file", function () {
  var merged = loadExports("06b_vm_bar.js");
  assert(merged.indexOf("vmWait") !== -1 && merged.indexOf("vmAllBar") !== -1,
    "06b_vm_bar.js must export both bars");
  assert(!fs.existsSync(path.join(ROOT, PARITY + "06b_vm_wait.js")),
    "06b_vm_wait.js should be gone (merged into 06b_vm_bar.js)");
  assert(!fs.existsSync(path.join(ROOT, PARITY + "06c_vm_all_bar.js")),
    "06c_vm_all_bar.js should be gone (merged into 06b_vm_bar.js)");
});

var html = read(CHAT);
var INIT = read(PARITY + "99_init.js");
var BUDGET = read("botui/ui/suite/js/boot-budget.js");

function tags() {
  var out = [];
  var re = /<script\b([^>]*)>/gi, match;
  while ((match = re.exec(html)) !== null) {
    var src = /src\s*=\s*["']([^"']+)["']/i.exec(match[1]);
    if (src) out.push({ src: src[1], defer: /\bdefer\b/i.test(match[1]) });
  }
  return out;
}

var EAGER = ["02_model_dock.js", "04_blocks.js", "06_consent_vm.js", "06b_vm_bar.js",
  "07_agent_subscribe.js", "09_free_disclosure.js", "10_status.js", "11_send_guard.js",
  "12_author_heading.js", "99_init.js"];
var LATE_INIT = ["01_workshop.js", "03_drive_actions.js", "03b_drive_history.js",
  "05_attach_panel.js", "13_usage.js"];
var LATE_BUDGET = ["chat/chat-drive-upload.js", "links/links.js",
  "goals/modules/10_goal_picker_model.js", "goals/modules/11_goal_picker_dom.js",
  "goals/modules/12_goal_picker_surfaces.js"];

check("eager-tags", function () {
  var all = tags();
  EAGER.forEach(function (file) {
    var hit = all.filter(function (tag) {
      return tag.src.indexOf("assistant-parity/" + file) !== -1;
    });
    assert(hit.length === 1, file + " must appear exactly once in partials/chat.html");
    assert(hit[0].defer, file + " must stay deferred (never parser-blocking)");
  });
  LATE_INIT.concat(LATE_BUDGET).forEach(function (file) {
    var present = all.some(function (tag) {
      return tag.src.indexOf("/" + file) !== -1;
    });
    assert(!present, file + " is loaded late and must not be a static tag");
  });
});

check("late-lists", function () {
  LATE_INIT.forEach(function (file) {
    assert(INIT.indexOf(file) !== -1, "99_init.js must load " + file);
    var name = "chat/assistant-parity/" + file;
    assert(BUDGET.indexOf(name) === -1, file + " must be owned by 99_init, not boot-budget");
    assert(fs.existsSync(path.join(ROOT, PARITY + file)), "missing late parity file " + file);
  });
  LATE_BUDGET.forEach(function (file) {
    assert(BUDGET.indexOf(file) !== -1, "boot-budget.js must load " + file);
    assert(INIT.indexOf(file) === -1, file + " must be owned by boot-budget, not 99_init");
    assert(fs.existsSync(path.join(ROOT, "botui/ui/suite/" + file)), "missing late file " + file);
  });
  assert(INIT.indexOf("03_drive_actions.js") < INIT.indexOf("03b_drive_history.js"),
    "03_drive_actions builds the menu that calls 03b_drive_history; order must hold");
  assert(INIT.indexOf('safe("agentGate")') !== -1, "99_init keeps mounting the agent gate");
  assert(INIT.indexOf("08_agent_gate.js") !== -1, "99_init keeps loading 08_agent_gate.js");
  assert(INIT.indexOf("loadLate(0") !== -1, "99_init mounts the late modules after load");
});

check("late-stylesheets", function () {
  ["/suite/links/links.css?v=1", "/suite/goals/goal-picker.css?v=1"].forEach(function (href) {
    assert(BUDGET.indexOf(href) !== -1, "boot-budget.js must inject " + href);
    assert(html.indexOf('href="' + href + '"') === -1, href + " must not block chat first paint");
  });
});

check("css-contract", function () {
  var CSS = read(PARITY + "assistant-parity.css");
  ["gb-parity-model-dock", "gb-parity-block-body", "gb-parity-block-chip--running",
    "gb-parity-block-chip--failed", "gb-parity-usage-trigger", "gb-parity-attach-panel",
    "gb-parity-vm-btn", "gb-parity-vm-allbar", "gb-parity-send-dock-text"].forEach(function (cls) {
    assert(CSS.indexOf("." + cls) !== -1, "assistant-parity.css must keep ." + cls);
  });
  ["gb-parity-dialog-panel", "gb-parity-guide-step", "gb-parity-compare-grid",
    "gb-parity-action-item", "gb-parity-confirm-panel", "gb-parity-attach-card",
    "gb-parity-block-icon", "gb-parity-gauge-label", "gb-parity-block-summary"].forEach(function (cls) {
    var re = new RegExp("\\." + cls.replace(/[-]/g, "\\-") + "(?![\\w-])");
    assert(!re.test(CSS), "." + cls + " styled nothing (dead port rules were removed)");
  });
  var open = (CSS.match(/\{/g) || []).length;
  var close = (CSS.match(/\}/g) || []).length;
  assert(open === close, "assistant-parity.css braces are unbalanced");
});

check("workshop-label-fit", function () {
  var JS = read(PARITY + "01_workshop.js");
  var CSS = read(PARITY + "assistant-parity.css");

  /* The toolbar action must always expose an accessible name and a tooltip. */
  assert(/button\.setAttribute\("aria-label", label\)/.test(JS),
    "workshop button must keep an aria-label so icon-only mode is still named");
  assert(/button\.title = label/.test(JS),
    "workshop button must keep a title tooltip");

  /* Wide header: the button grows with the label, so the 44px square is a
     minimum, never a fixed width next to a nowrap span. */
  var base = /#chat-app \.gb-parity-workshop-btn\s*\{([^}]*)\}/.exec(CSS);
  assert(base, "assistant-parity.css must style .gb-parity-workshop-btn");
  assert(/min-width\s*:/.test(base[1]),
    "workshop button must keep a 44px min-width hit target");
  assert(!/(^|[;{])\s*width\s*:/.test(base[1]),
    "workshop button must not pin a fixed width while its label is visible");

  /* Any stylesheet that keeps a nowrap label must not fix the button width. */
  var injected = /'(\.gb-parity-workshop-btn\{[\s\S]*?\.gb-parity-workshop-lbl\{display:none\}\})'/.exec(JS);
  assert(injected, "01_workshop.js must keep the injected workshop styles");
  [CSS, injected[1]].forEach(function (styles, index) {
    var hasNowrap = /\.gb-parity-workshop-lbl[^{]*\{[^}]*white-space\s*:\s*nowrap/.test(styles);
    if (!hasNowrap) return;
    var block = /(?:#chat-app\s+)?\.gb-parity-workshop-btn\s*\{([^}]*)\}/.exec(styles);
    assert(block, (index ? "injected" : "static") +
      " workshop stylesheet must style the button next to the nowrap label");
    assert(!/(^|[;{])\s*width\s*:/.test(block[1]),
      (index ? "injected" : "static") +
      " workshop button pins width while the label is nowrap — the label would clip");
  });

  /* Narrow header: icon-only, label hidden, but the 44px square survives. */
  var narrow = /@media \(max-width: 1100px\) \{([\s\S]*?)\n\}/.exec(CSS);
  assert(narrow, "assistant-parity.css must keep the 1100px workshop breakpoint");
  assert(/\.gb-parity-workshop-lbl\s*\{\s*display:\s*none/.test(narrow[1]),
    "narrow header must hide the workshop label");
  assert(/width:\s*calc\(var\(--id-space-10\) \+ var\(--id-space-1\)\)/.test(narrow[1]),
    "narrow header must keep the 44px square target");
  assert(/@media \(max-width:1100px\)/.test(injected[1]),
    "injected workshop styles must keep the same narrow breakpoint");
});

check("line-limit", function () {
  Object.keys(EXPORTS).forEach(function (file) {
    assert(lines(PARITY + file) <= 450, file + " is " + lines(PARITY + file) + " lines (limit 450)");
  });
  assert(lines("botui/ui/suite/tests/chat-parity-stub-dom.js") <= 450, "stub DOM stays small");
  assert(lines("botui/ui/suite/js/boot-budget.js") <= 450, "boot-budget.js stays under the limit");
});

if (failures.length) {
  failures.forEach(function (message) { console.error("FAIL " + message); });
  console.error("webtest-chat-parity-boot: " + failures.length + " failure(s)");
  process.exit(1);
}
console.log("webtest-chat-parity-boot: " + (Object.keys(EXPORTS).length + 7) +
  " checks passed (exports, merge, tags, late lists, stylesheets, CSS contract, workshop label, size)");
