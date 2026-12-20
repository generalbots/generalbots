pub const RUN_DOM_HARNESS: &str = r####"
var __elements = {};
var __storage = {};
var sessionStorage = {
  getItem: function (key) {
    return Object.prototype.hasOwnProperty.call(__storage, key) ? __storage[key] : null;
  },
  setItem: function (key, value) { __storage[key] = String(value); },
  removeItem: function (key) { delete __storage[key]; }
};
var localStorage = sessionStorage;
globalThis.setInterval = function () { return 1; };
globalThis.clearInterval = function () {};
globalThis.setTimeout = function () { return 1; };
function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; }
function __esc(value) {
  return String(value == null ? "" : value)
    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}
function FakeClassList(el) { this.el = el; this._set = {}; }
FakeClassList.prototype.add = function (name) { this._set[name] = true; };
FakeClassList.prototype.remove = function (name) { delete this._set[name]; };
FakeClassList.prototype.toggle = function (name, force) {
  var on = force === undefined ? !this._set[name] : !!force;
  if (on) this._set[name] = true; else delete this._set[name];
  return on;
};
FakeClassList.prototype.contains = function (name) { return !!this._set[name]; };
function FakeElement(tag, id) {
  this.tagName = String(tag || "div").toUpperCase();
  this.id = id || "";
  this.dataset = {};
  this.style = {};
  this.classList = new FakeClassList(this);
  this.children = [];
  this.attributes = {};
  this._innerHTML = "";
  this._text = "";
  this.className = "";
  this.scrollHeight = 0;
  this.scrollTop = 0;
  this.clientHeight = 0;
}
Object.defineProperty(FakeElement.prototype, "innerHTML", {
  get: function () { return this._innerHTML; },
  set: function (value) { this._innerHTML = String(value); this.children = []; this.scrollTop = 0; }
});
Object.defineProperty(FakeElement.prototype, "textContent", {
  get: function () { return this._text; },
  set: function (value) { this._text = String(value == null ? "" : value); this._innerHTML = __esc(this._text); }
});
FakeElement.prototype.setAttribute = function (key, value) { this.attributes[key] = String(value); };
FakeElement.prototype.getAttribute = function (key) {
  return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
};
FakeElement.prototype.hasAttribute = function (key) {
  return Object.prototype.hasOwnProperty.call(this.attributes, key);
};
FakeElement.prototype.appendChild = function (child) { this.children.push(child); return child; };
FakeElement.prototype.addEventListener = function () {};
FakeElement.prototype.querySelector = function () { return null; };
FakeElement.prototype.querySelectorAll = function () { return []; };
var document = {
  body: new FakeElement("body"),
  getElementById: function (id) {
    if (!__elements[id]) __elements[id] = new FakeElement("div", id);
    return __elements[id];
  },
  createElement: function (tag) { return new FakeElement(tag); },
  addEventListener: function () {},
  dispatchEvent: function () { return true; }
};
var window = globalThis;
window.document = document;
window.gbT = function (key, fallback) { return fallback; };
window.gbLogError = function () {};
window.gbFormatTime = function () { return ""; };
window.sessionStorage = sessionStorage;
window.localStorage = localStorage;
"####;

pub const FAILED_COMMAND_SCENARIO_JS: &str = r####"
(function () {
  var failures = [];
  function check(condition, label) { if (!condition) failures.push(label); }
  state.runId = null;
  state.run = null;
  state.metrics = null;
  state.events = [{
    event_id: "f-1",
    run_id: "run",
    event_type: "tool_call_failed",
    tool_name: "file/write",
    use_case: "software_development",
    latency_ms: 1,
    tokens_used: 0,
    estimated_cost: 0,
    success: false,
    error: "disk full",
    timestamp: "1970-01-01T00:00:10.000Z",
    metadata: {}
  }];
  state.pipeline = null;
  state.loadedPipeline = false;
  state.pipelineMode = "";
  state.pipelineKey = "";
  state.progress = 0;
  state.phase = "planning";
  state.stageDone = {};
  state.stageStates = {};
  state.stageActive = null;
  state.currentOperation = "";
  state.runWaitCondition = "";
  renderEventLog();
  renderTodoBoard();
  var line = document.getElementById("vibeRunnerLogList").children[0];
  var todo = document.getElementById("vibeTodoList").innerHTML;
  check(!!line && line.innerHTML.indexOf("failed file/write") >= 0 &&
    line.innerHTML.indexOf("disk full") >= 0, "failed command log reports failure and error");
  check(todo.indexOf("vibe-todo-item failed") >= 0 &&
    todo.indexOf("vibe-todo-item done") < 0 &&
    todo.indexOf("\u2713") < 0, "failed task is failed, never done");
  globalThis.__RESULT__ = JSON.stringify({ failures: failures });
})();
"####;
