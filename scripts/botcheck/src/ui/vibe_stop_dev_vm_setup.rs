//! #4464 fixture setup: synthetic DOM, Vibe toolbar/window loader and API stubs.

pub const SOURCE: &str = r###"
"use strict";
var h = require("./shared_ui_harness");
var win = globalThis;

var READ = {
  shell: h.src("vibe/vibe-shell/00_shell_state.js"),
  shared: h.src("vibe/vibe-shell/toolbar/01_shared.js"),
  chat: h.src("vibe/vibe-shell/toolbar/02_chat_info.js"),
  controls: h.src("vibe/vibe-shell/toolbar/03_controls.js"),
  devvm: h.src("vibe/vibe-shell/toolbar/03_dev_vm.js"),
  status: h.src("vibe/vibe-shell/toolbar/04_status.js"),
  build: h.src("vibe/vibe-shell/toolbar/05_build.js"),
  context: h.src("vibe/vibe-run-context.js"),
  windows: h.src("vibe/vibe-windows.js")
};

function makeStorage() {
  var data = {};
  return {
    getItem: function (key) { return Object.prototype.hasOwnProperty.call(data, key) ? data[key] : null; },
    setItem: function (key, value) { data[key] = String(value); },
    removeItem: function (key) { delete data[key]; }
  };
}

function FakeEvent(type, init) {
  this.type = String(type || "");
  this.detail = init && init.detail;
  this.target = null;
  this.defaultPrevented = false;
}

function makeDom() {
  var doc = { _ids: {}, _listeners: {}, readyState: "complete", activeElement: null };
  function El(tag) {
    this.tagName = String(tag || "div").toUpperCase();
    this.ownerDocument = doc;
    this.id = "";
    this.className = "";
    this.attributes = {};
    this.children = [];
    this.parentNode = null;
    this._text = "";
    this._html = "";
    this._listeners = {};
    this.dataset = {};
    this.style = {};
    this.disabled = false;
    this.hidden = false;
    this.value = "";
    this.options = [];
    this.classList = {
      add: function (name) { if (!this.contains(name)) this._owner.className = (this._owner.className + " " + name).trim(); },
      remove: function (name) { this._owner.className = (" " + this._owner.className + " ").replace(" " + name + " ", " ").trim(); },
      toggle: function (name, force) {
        var want = force === undefined ? !this.contains(name) : !!force;
        if (want) this.add(name); else this.remove(name);
        return want;
      },
      contains: function (name) { return (" " + this._owner.className + " ").indexOf(" " + name + " ") >= 0; },
      _owner: this
    };
  }
  Object.defineProperty(El.prototype, "textContent", {
    get: function () { return this._text; },
    set: function (value) {
      this._text = String(value);
      this.children = [];
      if (this.tagName === "SELECT") { this.options = []; this.value = ""; }
    }
  });
  Object.defineProperty(El.prototype, "innerHTML", {
    get: function () { return this._html; },
    set: function (value) {
      this._html = String(value);
      this.children = [];
      if (this.tagName === "SELECT") { this.options = []; this.value = ""; }
    }
  });
  function register(node) {
    if (node.id) doc._ids[node.id] = node;
    (node.children || []).forEach(register);
  }
  El.prototype.setAttribute = function (key, value) {
    this.attributes[key] = String(value);
    if (key === "id") { this.id = String(value); if (this.ownerDocument) this.ownerDocument._ids[this.id] = this; }
    if (key === "class") this.className = String(value);
  };
  El.prototype.getAttribute = function (key) {
    return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
  };
  El.prototype.removeAttribute = function (key) { delete this.attributes[key]; };
  El.prototype.appendChild = function (child) {
    child.parentNode = this;
    this.children.push(child);
    if (this.tagName === "SELECT" && child.tagName === "OPTION") {
      this.options.push(child);
      if (!this.value) this.value = child.value || "";
    }
    register(child);
    return child;
  };
  El.prototype.insertBefore = function (node, ref) {
    var index = this.children.indexOf(ref);
    if (index < 0) return this.appendChild(node);
    node.parentNode = this;
    this.children.splice(index, 0, node);
    register(node);
    return node;
  };
  El.prototype.removeChild = function (child) {
    var index = this.children.indexOf(child);
    if (index >= 0) { this.children.splice(index, 1); child.parentNode = null; }
    return child;
  };
  El.prototype.remove = function () { if (this.parentNode) this.parentNode.removeChild(this); };
  El.prototype.addEventListener = function (type, handler) {
    this._listeners[type] = this._listeners[type] || [];
    this._listeners[type].push(handler);
  };
  El.prototype.dispatchEvent = function (event) {
    event = event || new FakeEvent("event");
    event.target = event.target || this;
    (this._listeners[event.type] || []).slice().forEach(function (handler) { handler(event); });
    return true;
  };
  El.prototype.click = function () { this.dispatchEvent(new FakeEvent("click")); };
  El.prototype.focus = function () { if (this.ownerDocument) this.ownerDocument.activeElement = this; };
  El.prototype.contains = function (node) {
    if (node === this) return true;
    return this.children.some(function (child) { return child.contains && child.contains(node); });
  };
  function matches(node, selector) {
    if (!selector) return false;
    if (selector.charAt(0) === ".") {
      return (" " + node.className + " ").indexOf(" " + selector.slice(1) + " ") >= 0;
    }
    return node.tagName.toLowerCase() === selector.toLowerCase();
  }
  El.prototype.querySelector = function (selector) {
    for (var i = 0; i < this.children.length; i += 1) {
      var child = this.children[i];
      if (matches(child, selector)) return child;
      var nested = child.querySelector ? child.querySelector(selector) : null;
      if (nested) return nested;
    }
    return null;
  };
  El.prototype.querySelectorAll = function (selector) {
    var out = [];
    this.children.forEach(function (child) {
      if (matches(child, selector)) out.push(child);
      if (child.querySelectorAll) out = out.concat(child.querySelectorAll(selector));
    });
    return out;
  };
  doc.createElement = function (tag) { return new El(tag); };
  doc.getElementById = function (id) { return doc._ids[id] || null; };
  doc.addEventListener = function (type, handler) {
    doc._listeners[type] = doc._listeners[type] || [];
    doc._listeners[type].push(handler);
  };
  doc.removeEventListener = function (type, handler) {
    var list = doc._listeners[type] || [];
    var index = list.indexOf(handler);
    if (index >= 0) list.splice(index, 1);
  };
  doc.dispatchEvent = function (event) {
    event = event || new FakeEvent("event");
    event.target = event.target || doc;
    (doc._listeners[event.type] || []).slice().forEach(function (handler) { handler(event); });
    return true;
  };
  doc.querySelector = function (selector) { return doc.body.querySelector(selector); };
  doc.querySelectorAll = function (selector) { return doc.body.querySelectorAll(selector); };
  doc.head = new El("head");
  doc.body = new El("body");
  doc.documentElement = new El("html");
  doc.contains = function (node) { return !!node; };
  return doc;
}

function settle(rounds) {
  var chain = Promise.resolve();
  for (var i = 0; i < (rounds || 40); i += 1) {
    chain = chain.then(function () { return Promise.resolve(); });
  }
  return chain;
}

function textOf(node) {
  if (!node) return "";
  var text = node.textContent || "";
  (node.children || []).forEach(function (child) { text += textOf(child); });
  return text;
}

function deferred() {
  var resolve;
  var promise = new Promise(function (done) { resolve = done; });
  return { promise: promise, resolve: resolve };
}

function createVibe(config) {
  config = config || {};
  var doc = makeDom();
  var requests = [];
  var logs = [];
  var closedWindows = [];

  win.window = win;
  win.document = doc;
  win.console = console;
  win.location = { search: "", href: "http://localhost/suite/desktop.html" };
  win.history = { state: null, replaceState: function () {} };
  win.Event = FakeEvent;
  win.CustomEvent = FakeEvent;
  win.localStorage = makeStorage();
  win.sessionStorage = makeStorage();
  win.setTimeout = function () { return 1; };
  win.clearTimeout = function () {};
  win.setInterval = function () { return 1; };
  win.clearInterval = function () {};
  win.requestAnimationFrame = function () { return 1; };
  win.gbT = function (key, fallback, params) {
    var text = fallback == null ? key : String(fallback);
    Object.keys(params || {}).forEach(function (name) {
      var pattern = new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g");
      text = text.replace(pattern, String(params[name] == null ? "" : params[name]));
    });
    return text;
  };
  win.gbLogError = function (error) { logs.push(String(error && error.message ? error.message : error)); };
  win.vibeProjectsT = win.gbT;
  win.vibeProjectsResult = function (data) {
    if (!data || typeof data !== "object" || data.success === false) {
      return { state: "error", projects: null, error: "error", status: 0 };
    }
    if (!Array.isArray(data.projects)) return { state: "error", projects: null, error: "malformed", status: 0 };
    return { state: data.projects.length ? "ok" : "empty", projects: data.projects, error: "", status: 0 };
  };
  win.vibeAuthFetch = function () {
    return Promise.resolve({ ok: true, status: 200, json: function () { return Promise.resolve({ success: true }); } });
  };
  win.applyProjectSelection = function (project) {
    var id = String(project.project_id != null ? project.project_id : project.id);
    var previous = String(win.currentProjectId || "");
    win.currentProjectId = id;
    win.currentProject = String(project.name || id);
    win.currentProjectKind = String(project.project_type || "").toLowerCase();
    doc.dispatchEvent(new FakeEvent("gb:vibe-project", { detail: { id: id, project: win.currentProject, previousId: previous } }));
  };
  win.vibeApi = function (path, options) {
    var method = String((options && options.method) || "GET").toUpperCase();
    requests.push({ path: String(path), method: method });
    var vmsMatch = /^\/api\/vibe\/projects\/([^/]+)\/vms$/.exec(path);
    if (vmsMatch && method === "GET") {
      var pid = decodeURIComponent(vmsMatch[1]);
      if (typeof config.vms === "function") return Promise.resolve(config.vms(pid));
      return Promise.resolve({ success: true, vms: [] });
    }
    var stopMatch = /^\/api\/vibe\/vms\/([^/]+)\/stop$/.exec(path);
    if (stopMatch && method === "POST") {
      var vmId = decodeURIComponent(stopMatch[1]);
      if (typeof config.stop === "function") return Promise.resolve(config.stop(vmId));
      return Promise.resolve({ success: true, vm: { id: vmId, status: "stopped" } });
    }
    if (path === "/api/vibe/projects") {
      return Promise.resolve({ success: true, projects: config.projects || [] });
    }
    if (/\/branches$/.test(path)) return Promise.resolve({ success: true, branches: ["main"] });
    return Promise.resolve({ success: true });
  };

  delete win.VibeShell;
  delete win.VibeWindows;
  delete win.VibeRunContext;
  win.currentProjectId = config.currentId || "A";
  win.currentProject = config.currentName || "Alpha";
  win.currentProjectKind = "apps";
  win.vibeEnvironment = "development";
  win.currentEnvironment = "development";
  win.currentProjectBotId = "";
  win.currentProjectBotIdProject = "";
  win.currentProjectKindProjectId = "";
  win.currentProjectFramework = "";

  var bar = doc.createElement("div");
  bar.id = "vibeShellToolbar";
  bar.className = "vibe-shell-toolbar vibe-shell-tb-grid";
  var runGroup = doc.createElement("div");
  runGroup.className = "vibe-shell-tb-group vibe-shell-tb-run-group";
  bar.appendChild(runGroup);
  var selectWrap = doc.createElement("label");
  selectWrap.className = "vibe-shell-tb-field";
  var main = doc.createElement("select");
  main.id = "vibeShellProjectSelect";
  main.className = "vibe-shell-project-select";
  main.options = [
    { value: "A", textContent: "Alpha", selected: true },
    { value: "B", textContent: "Beta", selected: false }
  ];
  main.value = win.currentProjectId;
  selectWrap.appendChild(main);
  doc.body.appendChild(selectWrap);
  doc.body.appendChild(bar);

  new Function([
    READ.shell, READ.shared, READ.chat, READ.controls, READ.devvm, READ.status, READ.build,
    "window.__vibeTest = { onProjectChange: onProjectChange, setKnownProjects: function (list) { knownProjects = list.slice(); }, stopDevVm: stopDevVm, noteDevVmStarted: noteDevVmStarted };"
  ].join("\n;\n"))();

  win.__vibeTest.setKnownProjects([
    { project_id: "A", name: "Alpha", project_type: "apps", environment: "development" },
    { project_id: "B", name: "Beta", project_type: "website", environment: "production" }
  ]);
  main.addEventListener("change", win.__vibeTest.onProjectChange);

  if (config.withRunContext) {
    new Function(READ.context)();
  }
  if (config.withWindows) {
    win.WindowManager = {
      openWindows: [],
      getWindow: function () { return null; },
      close: function (id) { closedWindows.push(id); },
      focus: function () {},
      focusWindow: function () {}
    };
    new Function(READ.windows)();
  }

  function switchMain(id) {
    main.value = id;
    main.dispatchEvent(new FakeEvent("change"));
  }
  function switchQuick(id) {
    var quick = doc.getElementById("vibeRunQuickProject");
    if (!quick) throw new Error("quick project selector missing");
    quick.value = id;
    quick.dispatchEvent(new FakeEvent("change"));
  }
  function closeVibe() {
    doc.dispatchEvent(new FakeEvent("gb-window-close", { detail: { id: "vibe" } }));
  }
  function stopPosts() {
    return requests.filter(function (r) {
      return r.method === "POST" && /^\/api\/vibe\/vms\/[^/]+\/stop$/.test(r.path);
    });
  }
  function statusText() {
    return textOf(doc.getElementById("vibeProjectsStatus"));
  }
  return {
    doc: doc, requests: requests, logs: logs, closedWindows: closedWindows,
    main: main, switchMain: switchMain, switchQuick: switchQuick, closeVibe: closeVibe,
    stopPosts: stopPosts, statusText: statusText
  };
}

function assertZeroPosts(run, label) {
  h.assert(run.stopPosts().length === 0, label + ": expected zero stop POSTs, got " + JSON.stringify(run.stopPosts()));
}

function assertOnlyDevPost(run, vmId, label) {
  var posts = run.stopPosts();
  h.assert(posts.length === 1, label + ": expected one stop POST, got " + JSON.stringify(posts));
  h.assert(posts[0].path === "/api/vibe/vms/" + vmId + "/stop", label + ": stopped wrong VM " + posts[0].path);
  var nonDev = posts.filter(function (r) { return /prod|staging|test/.test(r.path); });
  h.assert(nonDev.length === 0, label + ": non-development POST " + JSON.stringify(nonDev));
}

"###;
