"use strict";

/* #4109 fixture: the documented /api/hr/reviews contract as a deterministic
 * in-memory stub. Exposes makeHr(ROOT) for the offline regression. */
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const FIXTURE_ROOT = path.resolve(__dirname, "../../../../..");
const { createDocument } = require(path.join(FIXTURE_ROOT, "botui/tests/lib/mini_dom.js"));

let ROOT_DIR = "";
function read(ROOT, rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function loadModule(sandbox, rel) {
  vm.runInContext(read(ROOT_DIR, "botui/ui/suite/" + rel), sandbox, { filename: rel });
}

function flush(rounds) {
  let chain = Promise.resolve();
  for (let i = 0; i < (rounds || 8); i += 1) {
    chain = chain.then(() => new Promise((resolve) => setImmediate(resolve)));
  }
  return chain;
}
function gbT(key, fallback, params) {
  let text = String(fallback === undefined ? key : fallback);
  if (params) {
    text = text.replace(/\{(\w+)\}/g, (whole, name) =>
      Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : whole);
  }
  return text;
}
function response(status, body) {
  return {
    ok: status >= 200 && status < 300,
    status: status,
    headers: { get: () => "application/json" },
    json: async () => body,
    text: async () => JSON.stringify(body),
  };
}
function storage() {
  const map = new Map();
  return {
    getItem: (key) => (map.has(key) ? map.get(key) : null),
    setItem: (key, value) => map.set(key, String(value)),
    removeItem: (key) => map.delete(key),
  };
}


function makeHr(ROOT) {
  ROOT_DIR = ROOT;
  const doc = createDocument();
  doc.body.innerHTML = read(ROOT, "botui/ui/suite/hr/hr.html");
  doc.readyState = "loading";
  doc.cookie = "";

  const employees = [
    { id: "e1", name: "Alex Kim", email: "ana@example.com" },
    { id: "e2", name: "Alex Kim", email: "bia@example.com" },
    { id: "e3", name: "Casey Reviewer", email: "casey@example.com", inRoster: false },
  ];
  const state = {
    cycle: { id: "c1", name: "H2 2026", start_date: "2026-07-01", end_date: "2026-12-31", status: "active" },
    participants: {},
    followups: {},
    evidence: { e1: [{ id: "ev1", body: "Closed the Q3 launch", occurred_at: "2026-09-30", visibility: "shared" }] },
    posts: [],
  };
  let actor = "ana@example.com";
  let failSaves = false;
  const findEmp = (id) => employees.find((employee) => employee.id === id);
  function participant(id) {
    if (!state.participants[id]) {
      state.participants[id] = {
        id: "p-" + id, stage: "self_assessment", self_draft: "", self_shared: "",
        feedback_draft: "", feedback_shared: "", version: 0,
        reviewer_id: "e3", acknowledged_at: null, agreement: "none",
        revision_requested_at: null,
      };
    }
    return state.participants[id];
  }
  function stageOf(employee) {
    const row = state.participants[employee.id];
    return row ? row.stage : "self_assessment";
  }
  function roleOf(employee) {
    const row = state.participants[employee.id];
    const reviewer = row && findEmp(row.reviewer_id);
    if (actor === employee.email) return "employee";
    if (reviewer && actor === reviewer.email) return "reviewer";
    return "hr";
  }
  function detail(employee) {
    const row = participant(employee.id);
    const role = roleOf(employee);
    const reviewer = findEmp(row.reviewer_id);
    const isEmployee = role === "employee";
    const isReviewer = role === "reviewer";
    const stage = row.stage;
    return {
      id: row.id, cycle_id: "c1", employee_id: employee.id,
      employee_name: employee.name, employee_email: employee.email,
      reviewer_id: row.reviewer_id, reviewer_name: reviewer ? reviewer.name : null,
      reviewer_email: reviewer ? reviewer.email : null,
      stage: stage,
      next_actor: stage === "completed" ? null : (stage === "manager_review" ? "reviewer" : "employee"),
      version: row.version, agreement: row.agreement,
      acknowledged_at: row.acknowledged_at, revision_requested_at: row.revision_requested_at,
      self_shared_at: row.self_shared ? "2026-12-01T10:00:00Z" : null,
      feedback_shared_at: row.feedback_shared ? "2026-12-02T10:00:00Z" : null,
      private: {
        self_draft: isEmployee ? row.self_draft : "",
        feedback_draft: isReviewer ? row.feedback_draft : "",
        visibility: "owner_and_reviewer",
      },
      shared: { self: row.self_shared, feedback: row.feedback_shared },
      evidence: (state.evidence[employee.id] || []).filter((item) => item.visibility === "shared" || role === "reviewer"),
      followups: (state.followups[employee.id] || []).map((item) => Object.assign({}, item)),
      viewer: {
        email: actor, role: role,
        can_edit_self: isEmployee, can_edit_feedback: isReviewer,
        can_acknowledge: isEmployee && stage === "completed", can_finalize: isReviewer,
        can_assign_reviewer: isReviewer || role === "hr",
        can_add_followup: isEmployee || isReviewer,
      },
    };
  }
  function rosterItem(employee) {
    const item = detail(employee);
    item.open_followups = (state.followups[employee.id] || []).filter((row) => row.status === "open").length;
    return item;
  }
  function save(employee, body) {
    if (failSaves) return response(503, { error: "down" });
    const row = participant(employee.id);
    if ((body.version || 0) !== row.version) return response(409, { code: "stale" });
    const role = roleOf(employee);
    if ((body.section === "self" && role !== "employee") ||
        (body.section === "feedback" && role !== "reviewer")) return response(403, {});
    state.posts.push({ type: "save", employeeId: employee.id, body: body });
    if (body.section === "self") {
      row.self_draft = body.text;
      if (body.share) {
        row.self_shared = body.text;
        if (row.stage === "self_assessment" || row.stage === "revision_requested") row.stage = "manager_review";
      }
    } else {
      row.feedback_draft = body.text;
      if (body.share) row.feedback_shared = body.text;
    }
    row.version += 1;
    return response(200, { item: detail(employee) });
  }
  function action(employee, body) {
    const row = participant(employee.id);
    const gated = ["acknowledge", "agree", "disagree", "request_revision", "finalize", "assign_reviewer"];
    if (gated.indexOf(body.action) !== -1 && body.version !== row.version) {
      return response(409, { code: "stale" });
    }
    state.posts.push({ type: "action", employeeId: employee.id, body: body });
    if (body.action === "acknowledge") row.acknowledged_at = "2026-12-15T11:00:00Z";
    if (body.action === "agree" || body.action === "disagree") row.agreement = body.agreement;
    if (body.action === "request_revision") {
      row.stage = "revision_requested";
      row.revision_requested_at = "2026-12-10T09:00:00Z";
    }
    if (body.action === "finalize") row.stage = "completed";
    if (body.action === "assign_reviewer") row.reviewer_id = body.reviewer_id;
    if (gated.indexOf(body.action) !== -1) row.version += 1;
    if (body.action === "add_followup") {
      const list = state.followups[employee.id] = state.followups[employee.id] || [];
      list.push({ id: "f" + (list.length + 1), title: body.title, owner_email: body.owner_email, due_date: body.due_date, status: "open" });
    }
    if (body.action === "complete_followup" || body.action === "reopen_followup") {
      const found = (state.followups[employee.id] || []).find((row2) => row2.id === body.followup_id);
      if (found) found.status = body.action === "complete_followup" ? "done" : "open";
    }
    return response(200, { item: detail(employee) });
  }
  function hrFetch(url, options) {
    const opts = options || {};
    const method = String(opts.method || "GET").toUpperCase();
    const pathname = String(url).split("?")[0];
    if (pathname === "/api/hr/reviews" && method === "GET") {
      return Promise.resolve(response(200, {
        cycle: state.cycle,
        viewer: { email: actor },
        items: employees.filter((employee) => employee.inRoster !== false).map(rosterItem),
      }));
    }
    const match = /^\/api\/hr\/reviews\/([^/]+)(\/actions)?$/.exec(pathname);
    if (match) {
      const employee = findEmp(decodeURIComponent(match[1]));
      if (!employee) return Promise.resolve(response(404, {}));
      const body = opts.body ? JSON.parse(opts.body) : {};
      if (match[2]) return Promise.resolve(action(employee, body));
      if (method === "GET") return Promise.resolve(response(200, { item: detail(employee) }));
      return Promise.resolve(save(employee, body));
    }
    return Promise.resolve(response(404, { error: "not found" }));
  }

  const listeners = {};
  const win = {
    __gbHr: {}, gbT: gbT,
    GBAppLifecycle: { begin() {} },
    location: { href: "" },
    getGBAccessToken: () => null,
    localStorage: storage(),
    addEventListener: (type, listener) => { (listeners[type] = listeners[type] || []).push(listener); },
    fetch: hrFetch,
  };
  win.window = win;
  const sandbox = {
    window: win, document: doc, console: console,
    fetch: hrFetch, localStorage: win.localStorage,
    GBAppLifecycle: win.GBAppLifecycle, gbT: gbT,
    gbFormatDateTime: (value) => {
      const date = new Date(value);
      return Number.isFinite(date.getTime()) ? date.toISOString().slice(0, 16).replace("T", " ") : "invalid";
    },
    setTimeout: () => 0, clearTimeout: () => {},
    URL: { createObjectURL: () => "", revokeObjectURL() {} },
    Blob: function Blob() {},
  };
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  loadModule(sandbox, "hr/modules/01_state_utils.js");
  loadModule(sandbox, "hr/modules/08_review_progress.js");
  loadModule(sandbox, "hr/modules/08b_review_progress_render.js");
  loadModule(sandbox, "hr/modules/08c_review_progress_actions.js");

  const performanceTab = () => doc.querySelector('.tab[data-tab="performance"]');
  const rosterCard = (id) => doc.querySelector('[data-review-key][data-employee-id="' + id + '"]');
  async function reload(email) {
    if (email) actor = email;
    performanceTab().click();
    await flush(10);
  }
  async function open(id) {
    const card = rosterCard(id);
    if (card) card.click();
    await flush(12);
  }
  return {
    app: win.__gbHr, doc: doc, state: state, employees: employees,
    api: {
      setActor: (email) => { actor = email; },
      failSaves: (value) => { failSaves = value; },
      bump: (id) => { participant(id).version += 1; },
      clearCycle: () => { state.cycle = null; },
      restoreCycle: () => { state.cycle = { id: "c1", name: "H2 2026", start_date: "2026-07-01", end_date: "2026-12-31", status: "active" }; },
      reload, open, participant,
      lastPost: () => state.posts[state.posts.length - 1],
    },
  };
}


module.exports = { makeHr: makeHr, flush: flush };
