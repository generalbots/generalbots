"use strict";
// #3571 — a synthetic two-user collaboration fixture for revocation.
//
// The guard is the real shipped `shared-link-guard.js`; this test only fakes
// the browser timer/event surface and a local grant store. It exercises the
// lifecycle the static sharing audit cannot: an original owner and a delegate,
// a normal edit, a revocation that reaches an idle visible view, reconnect,
// re-grant, and the absence of a public shared viewer for Sheets/Explorer.
//
// Run: node botui/tests/shared_link_revocation_fixture.test.js

const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.join(__dirname, "..");
const REPO = path.join(ROOT, "..");
const GUARD = path.join(ROOT, "ui", "suite", "js", "shared-link-guard.js");
const DOCS_VIEWER = path.join(ROOT, "ui", "suite", "docs", "shared-viewer.js");
const SLIDES_VIEWER = path.join(ROOT, "ui", "suite", "slides", "slides-shared.js");
const DOCS_PAGE = path.join(ROOT, "ui", "suite", "docs", "shared.html");
const SLIDES_PAGE = path.join(ROOT, "ui", "suite", "slides", "shared.html");

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) {
    passed++;
  } else {
    failed++;
    console.error("FAIL " + label + (extra ? "\n  " + extra : ""));
  }
}

function read(file) {
  return fs.readFileSync(file, "utf8");
}

function flush() {
  return new Promise((resolve) => setImmediate(resolve));
}

// A minimal document body the guard clears. The owner's node is a separate
// object, so a delegate's revocation cannot destroy it by reference.
function bodyNode(label) {
  return {
    label: label,
    hidden: false,
    child: { label: label + "-body" },
    get firstChild() {
      return this.child;
    },
    removeChild() {
      this.child = null;
    },
  };
}

function loadGuard(fetchImpl) {
  const listeners = { document: {}, window: {} };
  const timers = { next: 1, intervals: [], cleared: [] };
  const document = {
    visibilityState: "visible",
    hidden: false,
    addEventListener(type, fn) {
      listeners.document[type] = fn;
    },
    removeEventListener(type) {
      delete listeners.document[type];
    },
  };
  const window = {
    fetch: fetchImpl,
    setInterval(fn, ms) {
      const id = timers.next++;
      timers.intervals.push({ id, fn, ms });
      return id;
    },
    clearInterval(id) {
      timers.cleared.push(id);
      timers.intervals = timers.intervals.filter((entry) => entry.id !== id);
    },
    addEventListener(type, fn) {
      listeners.window[type] = fn;
    },
    removeEventListener(type) {
      delete listeners.window[type];
    },
  };
  window.document = document;
  const sandbox = { console: console, window, document };
  vm.runInNewContext(read(GUARD), sandbox, { filename: GUARD });
  check(!!sandbox.window.GBSharedLink, "guard exports GBSharedLink");
  return { guard: sandbox.window.GBSharedLink, listeners, document, window, timers };
}

function tick(timers) {
  timers.intervals.slice().forEach((entry) => entry.fn());
}

function response(status, body) {
  return {
    status: status,
    ok: status >= 200 && status < 300,
    json() {
      return Promise.resolve(body || {});
    },
  };
}

// A local grant/document store. `links` is the only authority: a missing,
// expired or revoked token is indistinguishable and returns 404.
function createGrantStore() {
  const links = new Map();
  const documents = new Map();
  let writes = 0;

  function grant(token, user, resourceId, role, expiresAt) {
    links.set(token, {
      token: token,
      user: user,
      resourceId: resourceId,
      role: role || "editor",
      expiresAt: expiresAt || null,
      revoked: false,
    });
  }

  function revoke(token) {
    const link = links.get(token);
    if (link) link.revoked = true;
  }

  function resolve(token) {
    const link = links.get(token);
    if (!link || link.revoked) return null;
    if (link.expiresAt !== null && Date.now() >= link.expiresAt) return null;
    return link;
  }

  function edit(resourceId, text) {
    writes++;
    const doc = documents.get(resourceId);
    if (!doc) return false;
    doc.content = text;
    return true;
  }

  function fetchFor(token) {
    const link = resolve(token);
    if (!link) return Promise.resolve(response(404, {}));
    const doc = documents.get(link.resourceId);
    if (!doc) return Promise.resolve(response(404, {}));
    return Promise.resolve(
      response(200, {
        id: doc.id,
        title: doc.title,
        content: doc.content,
        role: link.role,
        read_only: true,
      }),
    );
  }

  return {
    links: links,
    documents: documents,
    grant: grant,
    revoke: revoke,
    resolve: resolve,
    edit: edit,
    fetchFor: fetchFor,
    writes: function () {
      return writes;
    },
  };
}

function viewer(store, token, label) {
  const node = bodyNode(label);
  const seen = { rendered: 0, revoked: 0, errors: 0, live: [] };
  const { guard, listeners, document, timers, window } = loadGuard(function () {
    return store.fetchFor(token);
  });
  const unwatch = guard.watch({
    endpoint: "/api/docs/shared/",
    token: token,
    intervalMs: 5000,
    onDocument: function (doc) {
      seen.rendered++;
      seen.live.push(doc.content);
      node.child = { label: label + "-body", text: doc.content };
      node.hidden = false;
    },
    onRevoked: function () {
      seen.revoked++;
      guard.clear(node);
    },
    onError: function () {
      seen.errors++;
    },
  });
  return { node, seen, guard, listeners, document, timers, window, unwatch };
}

async function run() {
  // ---------------------------------------------------------------------------
  // Two users, one document: a delegate edits, then loses access. The original
  // owner keeps a renderable copy and its own live grant.
  // ---------------------------------------------------------------------------
  const store = createGrantStore();
  store.documents.set("doc-1", {
    id: "doc-1",
    title: "Quarterly plan",
    content: "OWNER_BODY",
  });
  store.grant("owner-token", "alice", "doc-1", "owner");
  store.grant("delegate-token", "bob", "doc-1", "editor");

  const owner = viewer(store, "owner-token", "owner-doc");
  const delegate = viewer(store, "delegate-token", "delegate-doc");

  const ownerOk = await owner.guard.check({
    endpoint: "/api/docs/shared/",
    token: "owner-token",
    onDocument: function (doc) {
      owner.node.child = { label: "owner-doc-body", text: doc.content };
    },
  });
  const delegateOk = await delegate.guard.check({
    endpoint: "/api/docs/shared/",
    token: "delegate-token",
    onDocument: function (doc) {
      delegate.node.child = { label: "delegate-doc-body", text: doc.content };
    },
  });
  check(ownerOk === true && delegateOk === true, "both users can open the shared document");
  check(owner.node.firstChild && owner.node.firstChild.text === "OWNER_BODY",
    "the owner renders the original body");
  check(delegate.node.firstChild && delegate.node.firstChild.text === "OWNER_BODY",
    "the delegate renders the shared body");

  // A normal edit through the delegate's editor role.
  check(store.edit("doc-1", "DELEGATE_EDIT") === true, "the delegate completes a normal edit");
  const edited = await delegate.guard.check({
    endpoint: "/api/docs/shared/",
    token: "delegate-token",
    onDocument: function (doc) {
      delegate.node.child = { label: "delegate-doc-body", text: doc.content };
    },
  });
  check(edited === true, "the edited body revalidates");
  check(delegate.node.firstChild.text === "DELEGATE_EDIT", "the edit is visible to the delegate");

  // Revoke only the delegate; the idle visible delegate tab is revalidated by
  // the bounded timer, while the owner's grant is untouched.
  store.revoke("delegate-token");
  const delegateRenderedBefore = delegate.seen.rendered;
  tick(delegate.timers);
  await flush();
  check(delegate.seen.revoked === 1, "the idle delegate view receives the revocation");
  check(delegate.node.hidden === true && delegate.node.firstChild === null,
    "the delegate cached body is cleared");
  check(delegate.seen.rendered === delegateRenderedBefore,
    "no private body is rendered after revocation");
  check(delegate.seen.live.indexOf("DELEGATE_EDIT") === -1 ||
    delegate.seen.live[delegate.seen.live.length - 1] !== "DELEGATE_EDIT",
    "no further live document event is delivered after revocation");

  tick(owner.timers);
  await flush();
  check(owner.seen.revoked === 0, "the owner's grant is not revoked with the delegate's");
  check(owner.node.firstChild && owner.node.firstChild.text === "DELEGATE_EDIT",
    "revoking a delegate never destroys the authorized owner's copy");

  // ---------------------------------------------------------------------------
  // Reconnect: a hidden tab spends no requests; showing the tab checks
  // immediately and clears the stale copy.
  // ---------------------------------------------------------------------------
  const reconnectStore = createGrantStore();
  reconnectStore.documents.set("doc-2", {
    id: "doc-2",
    title: "Reconnect plan",
    content: "RECONNECT_BODY",
  });
  reconnectStore.grant("reconnect-token", "carol", "doc-2", "viewer");
  const reconnect = viewer(reconnectStore, "reconnect-token", "reconnect-doc");
  await reconnect.guard.check({
    endpoint: "/api/docs/shared/",
    token: "reconnect-token",
    onDocument: function (doc) {
      reconnect.node.child = { label: "reconnect-body", text: doc.content };
    },
  });
  reconnectStore.revoke("reconnect-token");

  let checks = 0;
  const counting = loadGuard(() => {
    checks++;
    return reconnectStore.fetchFor("reconnect-token");
  });
  let reconnectRevoked = 0;
  counting.document.visibilityState = "hidden";
  counting.document.hidden = true;
  const unwatch = counting.guard.watch({
    endpoint: "/api/docs/shared/",
    token: "reconnect-token",
    intervalMs: 5000,
    onRevoked: function () {
      reconnectRevoked++;
      counting.guard.clear(reconnect.node);
    },
  });
  check(counting.timers.intervals.length === 0,
    "a hidden tab opens no revalidation interval");
  counting.listeners.document.visibilitychange();
  await flush();
  check(checks === 0, "a hidden tab spends no revalidation requests");

  counting.document.visibilityState = "visible";
  counting.document.hidden = false;
  counting.listeners.document.visibilitychange();
  await flush();
  check(checks === 1 && reconnectRevoked === 1,
    "reconnecting a visible tab revalidates immediately and reports revocation");
  check(reconnect.node.hidden === true && reconnect.node.firstChild === null,
    "reconnect clears the stale body the tab had cached");
  unwatch();

  // ---------------------------------------------------------------------------
  // Re-grant is a separate event: the old token stays dead, a new token renders.
  // ---------------------------------------------------------------------------
  reconnectStore.grant("regrant-token", "carol", "doc-2", "viewer");
  let regranted = null;
  const oldStillDead = await reconnect.guard.check({
    endpoint: "/api/docs/shared/",
    token: "reconnect-token",
  });
  const newLive = await reconnect.guard.check({
    endpoint: "/api/docs/shared/",
    token: "regrant-token",
    fetch: function () {
      return reconnectStore.fetchFor("regrant-token");
    },
    onDocument: function (doc) {
      regranted = doc.content;
    },
  });
  check(oldStillDead === false, "a revoked token stays revoked after a re-grant");
  check(newLive === true && regranted === "RECONNECT_BODY",
    "re-grant uses a new token and renders the document again");

  // ---------------------------------------------------------------------------
  // One regression per shared adapter. Docs and Slides ship an anonymous
  // viewer; Sheets and Explorer do not mint capability viewers, so the public
  // cache surface is bounded to the two guarded pages.
  // ---------------------------------------------------------------------------
  const adapters = [
    { name: "docs", endpoint: "/api/docs/shared/" },
    { name: "slides", endpoint: "/api/slides/shared/" },
    { name: "sheets", endpoint: "/api/sheet/shared/" },
    { name: "explorer", endpoint: "/api/drive/shared/" },
  ];
  for (const adapter of adapters) {
    const adapterStore = createGrantStore();
    adapterStore.documents.set(adapter.name + "-doc", {
      id: adapter.name + "-doc",
      title: adapter.name,
      content: adapter.name.toUpperCase() + "_BODY",
    });
    adapterStore.grant(adapter.name + "-token", "dana", adapter.name + "-doc", "viewer");
    const view = viewer(adapterStore, adapter.name + "-token", adapter.name);
    await view.guard.check({
      endpoint: adapter.endpoint,
      token: adapter.name + "-token",
      onDocument: function (doc) {
        view.node.child = { label: adapter.name + "-body", text: doc.content };
      },
    });
    check(view.node.firstChild !== null, adapter.name + " renders its shared body");
    adapterStore.revoke(adapter.name + "-token");
    tick(view.timers);
    await flush();
    check(view.seen.revoked === 1, adapter.name + " receives the revocation");
    check(view.node.firstChild === null, adapter.name + " clears its cached body");
    view.unwatch();
  }

  // The shipped anonymous viewers are the only two capability surfaces; they
  // both load the guard and clear their cached DOM on a failed revalidation.
  const docs = read(DOCS_VIEWER);
  const slides = read(SLIDES_VIEWER);
  check(docs.indexOf("GBSharedLink.watch") !== -1, "Docs viewer watches the link");
  check(slides.indexOf("GBSharedLink.watch") !== -1, "Slides viewer watches the link");
  check(read(DOCS_PAGE).indexOf("shared-link-guard.js") !== -1,
    "Docs shared page loads the guard");
  check(read(SLIDES_PAGE).indexOf("shared-link-guard.js") !== -1,
    "Slides shared page loads the guard");
  check(/function showError[\s\S]*?article\.innerHTML = ""/.test(docs),
    "Docs error path clears the rendered article");
  check(/function showError[\s\S]*?deck\.innerHTML = ""/.test(slides),
    "Slides error path clears the rendered deck");

  for (const rel of ["ui/suite/sheet/shared.html", "ui/suite/drive/shared.html"]) {
    check(!fs.existsSync(path.join(ROOT, rel)),
      rel + " does not expose an unguarded capability viewer");
  }
  check(!fs.existsSync(path.join(ROOT, "ui", "suite", "sheet", "shared-viewer.js")),
    "Sheets keeps revocation in the authenticated collab/routes path");
  check(!fs.existsSync(path.join(ROOT, "ui", "suite", "drive", "shared-viewer.js")),
    "Explorer keeps revocation in the authenticated collab/routes path");

  console.log(
    "shared_link_revocation_fixture: " +
      (failed === 0 ? "ALL PASS" : failed + " FAILED"),
  );
  process.exit(failed === 0 ? 0 : 1);
}

run().catch(function (error) {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
