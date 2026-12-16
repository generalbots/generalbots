#!/usr/bin/env node
"use strict";

/* #3706 — Chat composer has a writing area and four primary actions.
   Offline DOM: parses the shipped form, checks the primary/secondary split and
   runs the shipped late-mount controller against a small document. No
   jsdom/npm dependency, matching the other issue_*_offline.js tests. */

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var dom = require("./issue_3843_stream_selection_dom");

var SUITE = path.resolve(__dirname, "..");
var PASS = 0;
var FAIL = 0;

function read(rel) { return fs.readFileSync(path.join(SUITE, rel), "utf8"); }
function test(name, fn) {
  try {
    fn();
    PASS++;
    console.log("PASS " + name);
  } catch (error) {
    FAIL++;
    console.log("FAIL " + name + " — " + (error && error.message));
  }
}
function assert(condition, message) {
  if (!condition) throw new Error(message || "assertion failed");
}
function all(document, selector) {
  return document.body.querySelectorAll(selector);
}
function one(document, id) {
  var nodes = all(document, "#" + id);
  assert(nodes.length === 1, "#" + id + " must appear once, found " + nodes.length);
  return nodes[0];
}

var html = read("partials/chat.html");
var formMatch = /<form class="input-container chat-composer"[\s\S]*?<\/form>/.exec(html);
assert(formMatch, "shipped composer form is present");

var document = new dom.GDocument();
document.body.innerHTML = formMatch[0];
document.readyState = "complete";
var form = one(document, "chatForm");
var actions = one(document, "composerActions");
var panel = one(document, "chatControlsPanel");
var more = one(document, "composerMoreActions");

function descend(root) {
  var out = [];
  (function walk(node) {
    (node.childNodes || []).forEach(function (child) {
      if (child.nodeType !== 1) return;
      out.push(child);
      walk(child);
    });
  })(root);
  return out;
}
function byId(root, id) {
  return descend(root).filter(function (node) { return node.id === id; })[0] || null;
}
function directChildIds(root) {
  return root.childNodes.filter(function (node) {
    return node.nodeType === 1 && node.id;
  }).map(function (node) { return node.id; });
}

test("one form, one textarea and one submit handler target remain", function () {
  assert(all(document, "form").length === 1, "one form");
  assert(all(document, "textarea").length === 1, "one textarea");
  assert(one(document, "messageInput").getAttribute("name") === "content", "textarea keeps its field name");
  assert(one(document, "sendBtn").getAttribute("type") === "submit", "send stays the form submit");
  assert(form.querySelectorAll("#sendBtn").length === 1, "submit lives inside the form");
});

test("the writing area owns model summary, attachment status and growing text", function () {
  var writing = form.querySelectorAll(".composer-writing")[0];
  assert(writing, "composer-writing exists");
  assert(byId(writing, "modelPicker"), "model summary stays in the writing area");
  assert(byId(writing, "fileChip"), "pending attachment status stays in the writing area");
  assert(byId(writing, "messageInput"), "textarea lives in the writing area");
  assert(one(document, "messageInput").getAttribute("autofocus") !== null, "textarea keeps first useful focus");
});

test("the primary row has four actions, with Save/Stop sharing one slot", function () {
  assert(directChildIds(actions).indexOf("fileBtn") >= 0, "desktop Add");
  assert(directChildIds(actions).indexOf("gbIntakeBtn") >= 0, "phone Add");
  assert(directChildIds(actions).indexOf("chatControlsBtn") >= 0, "response options");
  assert(directChildIds(actions).indexOf("voiceBtn") >= 0, "Voice");
  var slot = actions.querySelectorAll(".composer-send-slot")[0];
  assert(slot, "send slot exists");
  assert(byId(slot, "sendBtn"), "Send is in the slot");
  assert(byId(slot, "stopBtn"), "Stop is in the same slot");
  assert(one(document, "stopBtn").getAttribute("hidden") !== null, "Stop starts hidden");
  assert(byId(actions, "cameraBtn") === null, "camera is not a primary action");
  assert(byId(actions, "ttsToggle") === null, "read aloud is not a primary action");
  assert(byId(actions, "voiceDuplexBtn") === null, "duplex is not a primary action");
});

test("secondary tools live inside the response-options panel", function () {
  assert(byId(more, "cameraBtn"), "camera row");
  assert(byId(more, "ttsToggle"), "read-aloud row");
  assert(byId(more, "voiceDuplexBtn"), "duplex row");
  assert(byId(panel, "cameraFileInput"), "camera input");
  assert(panel.getAttribute("hidden") !== null, "panel starts hidden");
  assert(panel.querySelectorAll(".chat-controls-badge").length === 0, "no unexplained numeric badge");
});

test("accessible names and existing handlers are preserved", function () {
  var expected = {
    fileBtn: "Attach file",
    gbIntakeBtn: "Add attachment",
    chatControlsBtn: "Chat controls",
    voiceBtn: "Voice input — click to speak",
    sendBtn: "Send message",
    stopBtn: "Stop generating",
    cameraBtn: "Take a photo",
    ttsToggle: "Auto-read replies: off",
    voiceDuplexBtn: "Continuous voice — speak and listen hands-free"
  };
  Object.keys(expected).forEach(function (id) {
    assert(one(document, id).getAttribute("aria-label") === expected[id], id + " keeps its name");
  });
  assert(one(document, "chatControlsBtn").getAttribute("aria-haspopup") === "dialog",
    "overflow trigger advertises its panel");
  assert(one(document, "chatControlsBtn").getAttribute("aria-controls") === "chatControlsPanel",
    "overflow trigger points at the panel");
  assert(one(document, "chatControlsBtn").getAttribute("aria-expanded") === "false",
    "overflow trigger starts collapsed");
  assert(one(document, "fileBtn").getAttribute("tabindex") === "0", "label Add stays keyboard reachable");
  assert(one(document, "messageInput").getAttribute("aria-controls") === "mentionResults",
    "mentions keep their input contract");
});

var css = read("chat/chat-composer-actions.css");
test("primary targets are 44px and the row is a non-scrolling grid", function () {
  assert(/grid-template-columns:\s*auto auto minmax\(0, 1fr\) auto auto/.test(css),
    "four actions plus one flexible spacer");
  assert(/min-inline-size:\s*44px/.test(css) && /min-block-size:\s*44px/.test(css),
    "44px primary target floor");
  assert(/inline-size:\s*44px/.test(css) && /block-size:\s*44px/.test(css),
    "square primary targets");
  assert(/box-shadow:\s*var\(--id-focus\)/.test(css), "focus uses the identity focus token");
  assert(/@media \(max-width: 768px\)/.test(css), "narrow layout has its own rule");
  assert(/\.composer-actions > #fileBtn/.test(css) && /display:\s*none/.test(css),
    "phone replaces the local-file Add with the intake Add");
  assert(/\.composer-actions > #gbIntakeBtn[\s\S]*?display:\s*none/.test(css),
    "the phone Add is hidden on desktop before the narrow rule");
  assert(/\.composer-actions > #voiceBtn/.test(css), "phone keeps Voice in the primary row");
  assert(/chatControlsPanel #composerMoreActions \.composer-more-item/.test(css),
    "compact shell keeps overflow rows reachable");
  assert(/composerActions #fileBtn[\s\S]*?display:\s*none/.test(css),
    "compact shell also hides the desktop Add so only one Add participates");
  assert(/\.has-agent::after/.test(css), "enabled Agent is shown as a quiet status dot");
});

var controlsSource = read("chat/modules/46_chat_controls.js");
test("the options controller reuses the shipped panel and is keyboard complete", function () {
  assert(/document\.getElementById\("chatControlsPanel"\)/.test(controlsSource),
    "controller adopts the existing panel");
  assert(/aria-expanded/.test(controlsSource), "controller updates aria-expanded");
  assert(/e\.key === "Escape"/.test(controlsSource), "Escape closes the panel");
  assert(/\.focus\(\{ preventScroll: true \}\)/.test(controlsSource), "focus moves into the panel and back");
  assert(!/panel\.addEventListener\("click"/.test(controlsSource),
    "panel clicks still reach camera/voice/usage delegated handlers");
  assert(/panel\.contains\(e\.target\)/.test(controlsSource), "outside clicks close the panel");
});

test("late mounts move into owned slots without cloning", function () {
  var late = [
    ["driveAttachBtn", "button", "file-btn"],
    ["gbChatHelpBtn", "button", "chat-tool-toggle"],
    ["gbParityComposerMeta", "div", ""]
  ];
  late.forEach(function (item) {
    var node = document.createElement(item[1]);
    node.id = item[0];
    if (item[2]) node.className = item[2];
    document.body.appendChild(node);
  });
  var legacyStop = document.createElement("button");
  legacyStop.id = "gbChatStopBtn";
  document.body.appendChild(legacyStop);
  var menu = document.createElement("div");
  menu.id = "chatConversationMenu";
  menu.className = "gb-chat-conversation-menu";
  var remove = document.createElement("button");
  remove.setAttribute("data-action", "delete");
  menu.appendChild(remove);
  document.body.appendChild(menu);

  var drive = one(document, "driveAttachBtn");
  var help = one(document, "gbChatHelpBtn");
  var meta = one(document, "gbParityComposerMeta");
  var source = fs.readFileSync(path.join(SUITE, "chat/chat-composer-actions.js"), "utf8");
  var context = vm.createContext({
    window: {
      addEventListener: function () {},
      document: document
    },
    document: document,
    MutationObserver: function () {
      this.observe = function () {};
      this.disconnect = function () {};
    }
  });
  vm.runInContext(source, context, { filename: "chat/chat-composer-actions.js" });

  assert(drive.parentNode === more, "Drive joins the overflow actions");
  assert(/\bcomposer-more-item\b/.test(String(drive.className)), "Drive becomes a labelled overflow row");
  assert(meta.parentNode === panel, "usage/Fast joins the overflow panel");
  assert(/\bcomposer-more-meta\b/.test(String(meta.className)), "usage/Fast keeps its own row");
  assert(help.parentNode === menu, "Help moves to the conversation menu");
  assert(menu.childNodes[0] === help && menu.childNodes[1] === remove,
    "Help sits before the destructive item");
  assert(one(document, "gbChatStopBtn").hidden === true, "the legacy duplicate Stop is retired");
  assert(one(document, "gbChatStopBtn").style.display === "none", "the duplicate stays out of the grid");
  assert(one(document, "driveAttachBtn") === drive && one(document, "gbChatHelpBtn") === help,
    "the same live nodes move, no duplicate ids");
  context.window.GBComposerActions.sync();
  assert(all(document, "#driveAttachBtn").length === 1, "sync is idempotent");
});

console.log("\n" + "=".repeat(68));
console.log("CHAT COMPOSER #3706 — OFFLINE RESULT");
console.log("=".repeat(68));
console.log("TOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
console.log("=".repeat(68));
process.exitCode = FAIL > 0 ? 1 : 0;
