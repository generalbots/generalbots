"use strict";
/* #3915 — a Deploy confirmation names one project and only dispatches when
 * that exact target (project id, branch, environment, revision) is unchanged.
 * Run: node botui/ui/suite/tests/issue_3915_vibe_deploy_snapshot_offline.js */
var h = require("./shared_ui_harness");

var test = h.test;
var assert = h.assert;
var makeDocument = h.makeDocument;
var makeSandbox = h.makeSandbox;
var load = h.load;

function addId(doc, id, tag) {
  var el = doc.createElement(tag || "div");
  el.id = id;
  doc._ids[id] = el;
  return el;
}

function deploySandbox() {
  var doc = makeDocument();
  addId(doc, "vibeShellProjectSelect", "select");
  var group = doc.createElement("div");
  group.className = "vibe-shell-tb-group";
  doc.body.appendChild(group);
  doc.querySelector = function () { return null; };

  var window = {
    currentProject: "Alpha",
    currentProjectId: "alpha",
    gbT: function (key, fallback, params) {
      var text = fallback == null ? key : String(fallback);
      Object.keys(params || {}).forEach(function (name) {
        text = text.split("{" + name + "}").join(String(params[name]));
      });
      return text;
    },
    setTimeout: function (fn) { return 1; },
    setInterval: function () { return 1; }
  };
  var sandbox = makeSandbox(doc);
  sandbox.context.window.currentProject = window.currentProject;
  sandbox.context.window.currentProjectId = window.currentProjectId;
  sandbox.context.gbT = window.gbT;

  var deployed = [];
  var button = {
    dataset: {},
    closest: function (selector) {
      if (selector === ".vibe-shell-tb-group") return group;
      if (selector === ".vibe-shell-tb-deploy") return button;
      return null;
    },
    focus: function () { button._focused = true; },
    click: function () { fire({ type: "click", target: button, prevented: false }); },
  };

  load("vibe/vibe-run-context.js", sandbox);

  function fire(event) {
    event.preventDefault = function () { this.prevented = true; };
    event.stopPropagation = function () {};
    (doc._listeners.click || []).forEach(function (handler) { handler(event); });
    if (!event.prevented) deployed.push(event);
  }

  var main = doc._ids["vibeShellProjectSelect"];
  function setProject(name, id) {
    sandbox.context.currentProject = name;
    sandbox.context.currentProjectId = id;
    main.value = id;
    (main._listeners.change || []).forEach(function (handler) { handler({ target: main }); });
  }
  function clickDeploy() {
    fire({ type: "click", target: button, prevented: false });
    return group.children.filter(function (child) { return child.id === "vibeDeployConfirm"; })[0] || null;
  }
  return { doc: doc, group: group, button: button, deployed: deployed, setProject: setProject, clickDeploy: clickDeploy };
}

function confirmOf(row) {
  return row.children[1];
}

test("Alpha's confirmation cannot deploy Beta", function () {
  var run = deploySandbox();
  var row = run.clickDeploy();
  assert(!!row, "the inline confirmation appears");
  assert(row.children[0].textContent.indexOf("Alpha") !== -1, "the question names Alpha");
  assert(run.deployed.length === 0, "nothing is dispatched while the question is open");

  run.setProject("Beta", "beta");
  confirmOf(row).click();
  assert(run.deployed.length === 0, "confirming Alpha's stale question dispatches nothing");
  assert(!run.button.dataset.vibeDeployConfirmed, "no one-shot flag survives the target change");
  assert(run.button._focused === true, "focus returns to the Deploy button");
});

test("an unchanged target dispatches exactly once", function () {
  var run = deploySandbox();
  var row = run.clickDeploy();
  confirmOf(row).click();
  assert(run.deployed.length === 1, "the unchanged target dispatches one request");
  assert(!run.button.dataset.vibeDeployConfirmed, "the one-shot flag is consumed");
});

test("Alpha to Beta and back still invalidates Alpha's first question", function () {
  var run = deploySandbox();
  var row = run.clickDeploy();
  run.setProject("Beta", "beta");
  run.setProject("Alpha", "alpha");
  confirmOf(row).click();
  assert(run.deployed.length === 0, "returning to the same name does not revive the old question");
});

test("a new question after the switch names Beta and deploys Beta", function () {
  var run = deploySandbox();
  var alphaRow = run.clickDeploy();
  run.setProject("Beta", "beta");
  confirmOf(alphaRow).click();
  var betaRow = run.clickDeploy();
  assert(!!betaRow, "a fresh question is offered for Beta");
  assert(betaRow.children[0].textContent.indexOf("Beta") !== -1, "the new question names Beta");
  confirmOf(betaRow).click();
  assert(run.deployed.length === 1, "only the unchanged Beta target dispatches");
});

h.finish();
