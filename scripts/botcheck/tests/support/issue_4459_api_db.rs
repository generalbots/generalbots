pub const API_HARNESS: &str = r####"
globalThis.window = globalThis;
globalThis.document = {
  createElement: function () {
    var el = { _text: "", get innerHTML() { return this._text; }, set textContent(v) { this._text = String(v); } };
    return el;
  }
};
globalThis.sessionStorage = { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} };
"####;

pub const API_SCENARIO: &str = r####"
(function () {
  var failures = [];
  function check(condition, label) { if (!condition) failures.push(label); }
  function response(status, body, jsonFails) {
    return {
      ok: status >= 200 && status < 300,
      status: status,
      json: function () {
        return jsonFails ? Promise.reject(new Error("not json")) : Promise.resolve(body);
      }
    };
  }
  return Promise.resolve().then(function () {
    globalThis.fetch = function () { return Promise.resolve(response(401, { error: "unauthorized" })); };
    return vibeApi("/api/vibe/projects");
  }).then(function (data) {
    check(data.success === false, "401 failure flag");
    check(data.http_status === 401, "401 status kept");
    check(data.auth_required === true, "401 sign-in required");
    var result = vibeProjectsResult(data);
    check(result.state === "auth", "401 auth state");
    check(result.projects === null, "401 has no empty project list");
    globalThis.fetch = function () { return Promise.resolve(response(403, { error: "forbidden" })); };
    return vibeApi("/api/vibe/projects");
  }).then(function (data) {
    check(data.http_status === 403, "403 status kept");
    check(vibeProjectsResult(data).state === "error", "403 is an error state");
    globalThis.fetch = function () { return Promise.resolve(response(503, null, true)); };
    return vibeApi("/api/vibe/projects");
  }).then(function (data) {
    check(data.http_status === 503, "503 status kept");
    check(data.success === false, "503 is a failure");
    check(vibeProjectsResult(data).state === "error", "503 is an error state");
    globalThis.fetch = function () { return Promise.resolve(response(200, null, true)); };
    return vibeApi("/api/vibe/projects");
  }).then(function (data) {
    check(data.success === false && data.malformed === true, "malformed JSON fails");
    check(vibeProjectsResult(data).state === "error", "malformed JSON is an error");
    globalThis.fetch = function () { return Promise.reject(new Error("offline")); };
    return vibeApi("/api/vibe/projects");
  }).then(function (data) {
    check(data.success === false && data.network_error === true, "network failure flagged");
    check(data.http_status === 0, "network failure keeps status 0");
    globalThis.fetch = function () { return Promise.resolve(response(200, { success: true, projects: [] })); };
    return vibeApi("/api/vibe/projects");
  }).then(function (data) {
    check(vibeProjectsResult(data).state === "empty", "successful empty is the first-project state");
    globalThis.fetch = function () { return Promise.resolve(response(200, { success: true, projects: [{ id: "p1" }] })); };
    return vibeApi("/api/vibe/projects");
  }).then(function (data) {
    var one = vibeProjectsResult(data);
    check(one.state === "ok" && one.projects.length === 1, "successful list is ok");
    check(vibeProjectsResult({ success: true }).state === "error", "missing projects array is malformed");
    globalThis.fetch = undefined;
    return vibeApi("/api/vibe/projects");
  }).then(function (data) {
    check(data.success === false && data.network_error === true, "missing transport is a failure");
    globalThis.__RESULT__ = JSON.stringify({ failures: failures });
  }, function (error) {
    failures.push("exception: " + (error && error.message ? error.message : error));
    globalThis.__RESULT__ = JSON.stringify({ failures: failures });
  });
})();
"####;

pub const DB_HARNESS: &str = r####"
globalThis.window = globalThis;
globalThis.setTimeout = function () { return 0; };
globalThis.clearTimeout = function () {};
globalThis.sessionStorage = { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} };
globalThis.localStorage = { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} };
function El(tag) {
  this.tagName = String(tag || "div").toUpperCase();
  this.dataset = {};
  this.style = {};
  this.children = [];
  this.value = "";
  this.innerHTML = "";
  this.textContent = "";
  this.disabled = false;
  this.className = "";
  this.listeners = {};
  this.classList = { add: function () {}, remove: function () {}, toggle: function () {}, contains: function () { return false; } };
}
El.prototype.addEventListener = function (type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); };
El.prototype.appendChild = function (child) { this.children.push(child); return child; };
El.prototype.click = function () { (this.listeners.click || []).forEach(function (fn) { fn({ target: this }); }); };
globalThis.document = {
  body: new El("body"),
  getElementById: function () { return null; },
  createElement: function (tag) { return new El(tag); },
  addEventListener: function () {},
  querySelector: function () { return null; },
  querySelectorAll: function () { return []; }
};
globalThis.VibeDialogs = {
  __db: null,
  esc: function (value) { return String(value == null ? "" : value); },
  el: function (tag, cls, text) { var node = new El(tag); if (cls) node.className = cls; if (text != null) node.textContent = text; return node; },
  api: function (path, options) {
    globalThis.__dbRequests.push({ path: path, options: options || {} });
    return Promise.resolve({ success: true });
  }
};
globalThis.__dbRequests = [];
"####;

pub const DB_SCENARIO: &str = r####"
(function () {
  var M = window.VibeDialogs.__db;
  var failures = [];
  function check(condition, label) { if (!condition) failures.push(label); }
  function setup() {
    globalThis.__dbRequests.length = 0;
    M.state = M.defaultState();
    M.state.env = "production";
    M.state.mode = "table";
    M.state.table = { name: "pears", row_count: 1 };
    M.state.page = 1;
    M.state.ready = true;
    M.state.cols = ["id", "name"];
    M.state.rows = [{ id: 1, name: "Pear" }];
    M.state.total = 1;
    M.state.pk = "id";
    M.projectId = function () { return "project-1"; };
  }
  function cell(dataset, value) {
    var input = new El("input");
    input.dataset = dataset;
    input.value = value || "Apricot";
    return input;
  }
  function writes() {
    return globalThis.__dbRequests.filter(function (request) { return request.options.method === "PUT"; });
  }

  setup();
  M.saveCell(cell({ table: "pears", env: "production", project: "project-1", col: "name", pk: "1", orig: "Pear" }, "Apricot"));
  var put = writes();
  check(put.length === 1 && put[0].path.indexOf("/table/pears/row/1") !== -1, "unscoped hand-built cell targets the ready table");
  check(put.length === 1 && put[0].options.headers && put[0].options.headers["X-Vibe-Project"] === "project-1", "project header is kept");

  setup();
  M.saveCell(cell({ table: "pears", env: "production", project: "project-1", col: "name", pk: "1", orig: "Pear", page: "2", mode: "table" }, "Apricot"));
  check(writes().length === 0, "stale page rejects the write");
  check(M.state.drafts[M.draftKey("pears", "production", "project-1", "1", "name")] === "Apricot", "stale page keeps a draft");

  setup();
  M.saveCell(cell({ table: "pears", env: "production", project: "project-1", col: "name", pk: "1", orig: "Pear", page: "2abc", mode: "table" }, "Apricot"));
  check(writes().length === 0, "malformed page rejects the write");
  check(M.state.drafts[M.draftKey("pears", "production", "project-1", "1", "name")] === undefined, "malformed page is not drafted");

  setup();
  M.saveCell(cell({ table: "pears", env: "production", project: "project-1", col: "name", pk: "1", orig: "Pear", page: "1", mode: "query" }, "Apricot"));
  check(writes().length === 0, "query mode rejects the write");

  setup();
  M.saveCell(cell({ table: "pears", env: "production", project: "other-project", col: "name", pk: "1", orig: "Pear", page: "1", mode: "table" }, "Apricot"));
  check(writes().length === 0, "stale project rejects the write");

  setup();
  M.saveCell(cell({ table: "apples", env: "production", project: "project-1", col: "name", pk: "1", orig: "Pear", page: "1", mode: "table" }, "Apricot"));
  check(writes().length === 0, "stale table rejects the write");

  setup();
  M.saveCell(cell({ table: "pears", env: "production", project: "project-1", col: "name", pk: "1", orig: "Pear", page: "1", mode: "table" }, "Apricot"));
  check(writes().length === 1, "current page, mode, project and table writes once");
  globalThis.__RESULT__ = JSON.stringify({ failures: failures });
})();
"####;
