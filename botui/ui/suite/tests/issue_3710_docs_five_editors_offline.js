#!/usr/bin/env node
"use strict";

/*
 * #3710 — five simultaneous Docs editors, one document.
 *
 * Offline regression for the shipped conflict guard and the save shape the
 * editor uses: capture a body, read the current revision, merge independent
 * blocks, retry a refused conditional write. The server model accepts a save
 * only from the revision the client based on; the negative control proves the
 * unconditional autosave loses an earlier editor.
 *
 * The live server now implements the same precondition (#3710): a stale
 * `expected_version` is refused with `409 doc_save_version_conflict` carrying
 * `current_version`/`current_content`. This harness drives the shipped client
 * against the deterministic model; the server contract is asserted by
 * `issue_3710_docs_autosave_conditional_offline.js`.
 *
 * Run: node botui/ui/suite/tests/issue_3710_docs_five_editors_offline.js
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const model = require("./issue_3710_docs_conflict_model.js");

const ROOT = path.resolve(__dirname, "../../../..");
const MERGE_ENGINE = "botui/ui/suite/docs/docs-conflict-merge.js";
const GUARD = "botui/ui/suite/docs/docs-conflict-guard.js";
const SENDER = "botui/ui/suite/docs/modules/02a_save_conflict.js";
const SAVE = "botui/ui/suite/docs/modules/02_save.js";
const SAVE_CONFLICT = "botui/ui/suite/docs/modules/02a_save_conflict.js";
const BOOT = "botui/ui/suite/docs/modules/00_boot.js";
const HTML = "botui/ui/suite/docs/docs.html";
const RUST = "botserver/crates/botdocs/src/types_core.rs";

let passed = 0;
let failed = 0;
const notes = [];

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail === undefined ? "" : " — " + detail));
}

function note(message) {
  notes.push(message);
  console.log("NOTE " + message);
}

function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

function loadGuard() {
  const sandbox = { console: { log() {}, error() {}, warn() {}, debug() {} }, Date };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read(MERGE_ENGINE), sandbox, { filename: MERGE_ENGINE });
  vm.runInContext(read(GUARD), sandbox, { filename: GUARD });
  return sandbox.DocsConflictGuard;
}

/* Drives the shipped sender, not a copy of its retry loop. */
function loadSender(guard, server) {
  const sandbox = {
    console: { log() {}, error() {}, warn() {}, debug() {} },
    Date,
    Blob: function (parts) { this.size = parts && parts[0] ? String(parts[0]).length : 0; },
    document: { hidden: false },
    encodeURIComponent,
    docsWriteRequest(url, options) {
      if (String(url).indexOf("/api/docs/load") >= 0) {
        return Promise.resolve({
          ok: true,
          status: 200,
          json: () => Promise.resolve(server.read())
        });
      }
      const body = JSON.parse(options.body);
      const reply = server.save("sender", body.content, body.expected_version);
      return Promise.resolve({
        ok: reply.status === 200,
        status: reply.status,
        json: () => Promise.resolve(reply.body)
      });
    }
  };
  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.DocsConflictGuard = guard;
  vm.createContext(sandbox);
  vm.runInContext(read(SENDER), sandbox, { filename: SENDER });
  return sandbox;
}

async function main() {
  const guard = loadGuard();
  const fixture = model.fixture();

  /* 1. Merge primitives. */
  {
    const local = fixture.replace("beginning", "beginning-A").replace("middle", "middle-D");
    const remote = fixture.replace("middle", "middle-B").replace("<td>D</td>", "<td>D2</td>");
    const merged = guard.merge(fixture, local, remote, "merge-fixture");
    check(merged.html.indexOf("beginning-A") >= 0 && merged.html.indexOf("D2") >= 0,
      "independent beginning and table edits survive one merge");
    check(merged.html.indexOf("middle-D") >= 0 && merged.html.indexOf("middle-B") >= 0,
      "an overlapping paragraph keeps both revisions");
    check(merged.conflicts.length === 1 && merged.conflicts[0].kind === "overlap",
      "the overlap is reported as one conflict");
    check(model.occurrences(merged.html, "middle-D") === 1 &&
      model.occurrences(merged.html, "middle-B") === 1,
      "each overlapping revision appears exactly once");
    const resolved = guard.resolve("merge-fixture", merged.conflicts[0].id, "remote");
    check(resolved.indexOf("middle-B") >= 0 && resolved.indexOf("middle-D") < 0,
      "recovery can choose the remote revision");
  }

  /* 2. Negative control: unconditional autosave overwrites an editor. */
  {
    const server = model.createServer(fixture);
    server.save("A", fixture.replace("beginning", "beginning-A"), null);
    server.save("B", fixture.replace("end", "end-B"), null);
    check(server.state.content.indexOf("beginning-A") < 0 &&
      server.state.content.indexOf("end-B") >= 0,
      "without a version guard the second whole-document save erases the first");
    check(server.metrics.overwrites === 2,
      "both unconditional saves are counted as overwrites");
  }

  /* 2b. The shipped sender retries the 409 and merges the refused body. */
  {
    const server = model.createServer(fixture);
    const alice = model.createClient(guard, server, { id: "alice", name: "Alice" }, fixture);
    alice.edit("beginning", "beginning-A");
    await alice.save();
    const sender = loadSender(guard, server);
    const entry = { baseVersion: 1, baseContent: fixture };
    const local = fixture.replace("middle", "middle-sender");
    const result = await sender.docsSendSave(
      server.state.id, entry, local, "/api/docs/autosave"
    );
    check(result.saved && result.saved.success === true,
      "the shipped sender accepts the recovered save");
    check(result.body.indexOf("beginning-A") >= 0 &&
      result.body.indexOf("middle-sender") >= 0,
      "the refused body is merged, not written over the other editor");
    check(entry.baseVersion === server.state.version - 1 &&
      entry.baseContent.indexOf("beginning-A") >= 0,
      "the retry bases on the revision it merged onto");
  }

  /* 3. Five editors against a conditional server. */
  const server = model.createServer(fixture);
  const identities = [
    { id: "alice-3710", name: "Alice" },
    { id: "bob-3710", name: "Bob" },
    { id: "carol-3710", name: "Carol" },
    { id: "dave-3710", name: "Dave" },
    { id: "erin-3710", name: "Erin" }
  ];
  const clients = identities.map((identity) => model.createClient(guard, server, identity, fixture));
  const A = clients[0];
  const B = clients[1];
  const C = clients[2];
  const D = clients[3];
  const E = clients[4];

  A.edit("beginning", "beginning-A");
  await A.save();
  check(server.state.version === 2 && model.occurrences(server.state.content, "beginning-A") === 1,
    "Alice's beginning edit is revision 2");

  B.edit("middle", "middle-B");
  guard.markRemote(server.state.id);
  await B.save();
  check(server.state.version === 3 && (B.retries >= 1 || B.merged >= 1),
    "Bob's stale base is reconciled onto Alice's revision",
    "retries=" + B.retries + " merges=" + B.merged);
  check(model.occurrences(server.state.content, "beginning-A") === 1,
    "Alice's beginning edit survives Bob's middle edit");

  C.edit("end", "end-C");
  await C.save();
  check(server.state.version === 4 && model.occurrences(server.state.content, "end-C") === 1,
    "Carol's end edit is accepted after two intervening revisions");

  D.edit("middle", "middle-D");
  D.html = D.html.replace("<td>D</td>", "<td>D2</td>");
  await D.save();
  check(model.occurrences(server.state.content, "middle-B") === 1 &&
    model.occurrences(server.state.content, "middle-D") === 1,
    "Dave's overlapping paragraph keeps Bob's and Dave's revisions");
  check(model.occurrences(server.state.content, "<td>D2</td>") === 1,
    "Dave's table cell edit is preserved beside the paragraph conflict");
  check(guard.pending(server.state.id).length >= 1,
    "the overlapping paragraph is listed for recovery");

  /* 4. Erin edits offline; reconnect rebases without dropping the others. */
  E.edit("five", "five-E");
  E.html = E.html.replace("<td>A</td>", "<td>A-E</td>");
  check(E.saves === 0, "Erin makes no save while disconnected");
  await E.reconnect();
  check(server.state.version >= 6, "Erin's reconnect performs one accepted revision");
  check(model.occurrences(server.state.content, "five-E") === 1 &&
    model.occurrences(server.state.content, "<td>A-E</td>") === 1,
    "Erin's offline text and table edits survive reconnect");
  check(model.occurrences(server.state.content, "review: keep this comment") === 1,
    "the anchored comment survives every merge");

  /* 5. One-character edit measured on the current wire shape. */
  A.edit("beginning-A", "beginning-AA");
  const before = server.state.content.length;
  await A.save();
  const after = server.state.content.length;
  note("METRIC oneCharEditWireBytes=" + after +
    " contentDelta=" + (after - before) +
    " accepted=" + server.metrics.accepted +
    " refused=" + server.metrics.refused +
    " clientMerges=" + clients.reduce((sum, client) => sum + client.merged, 0));

  /* 6. Recovery choices. */
  {
    const conflict = guard.pending(server.state.id)[0];
    if (!conflict) {
      check(false, "an unresolved overlap is available for recovery");
    } else {
      const both = guard.resolve(server.state.id, conflict.id, "both");
      const local = guard.resolve(server.state.id, conflict.id, "local");
      check(both.indexOf("middle-B") >= 0 && both.indexOf("middle-D") >= 0,
        "recovery keeps both revisions in one block");
      check(local.indexOf("middle-D") >= 0 && local.indexOf("middle-B") < 0,
        "recovery can keep only this editor's revision");
    }
  }

  /* 7. Every accepted edit appears once. */
  {
    const final = server.state.content;
    const expected = [
      "beginning-AA", "middle-B", "middle-D", "end-C", "five-E",
      "<td>A-E</td>", "<td>B</td>", "<td>C</td>", "<td>D2</td>",
      "one", "two", "three", "six", "review: keep this comment"
    ];
    expected.forEach((text) => {
      check(model.occurrences(final, text) === 1,
        "final document contains exactly one " + text,
        "count=" + model.occurrences(final, text));
    });
    check(model.occurrences(final, 'data-gb-conflict="both"') === 1,
      "the unresolved overlap is explicit in the saved body");
  }

  /* 8. Restart from the confirmed checkpoint. */
  {
    const checkpoint = server.snapshot();
    const restarted = model.createServer("", checkpoint.id);
    restarted.restore(checkpoint);
    const reloaded = clients.map((client) => client.reload());
    check(restarted.state.version === checkpoint.version &&
      restarted.state.content === checkpoint.content,
      "restart preserves the confirmed revision and body");
    check(reloaded.every((client) => client.html === checkpoint.content),
      "all five clients read the same body after restart");
    check(restarted.read().version === server.read().version,
      "the restarted revision matches the last acknowledgement");
  }

  /* 9. Shipped wiring + explicit server gap. */
  {
    const save = read(SAVE);
    const sender = read(SAVE_CONFLICT);
    const boot = read(BOOT);
    const html = read(HTML);
    check(sender.indexOf("docsSendSave") >= 0 &&
      sender.indexOf("expected_version") >= 0 &&
      sender.indexOf("DocsConflictGuard") >= 0,
      "the save queue sends the expected revision and names the guard");
    check(save.indexOf("docs-save-version-warning") >= 0,
      "a version mismatch is reported and keeps the draft");
    check(boot.indexOf("DocsConflictGuard") >= 0,
      "a loaded document establishes the merge base");
    const mergeAt = html.indexOf("docs-conflict-merge.js");
    const guardAt = html.indexOf("docs-conflict-guard.js");
    const senderAt = html.indexOf("02a_save_conflict.js");
    const saveAt = html.indexOf("modules/02_save.js");
    check(mergeAt >= 0 && guardAt > mergeAt && senderAt > guardAt && saveAt > senderAt,
      "the merge engine, guard and conflict sender load before the save module");
    check(read(GUARD).indexOf("DocsConflictMerge") >= 0,
      "the guard uses the pure block merge engine");

    const rust = read(RUST);
    const start = rust.indexOf("pub struct DocsSaveRequest");
    // Stop at the closing brace on its own line: the doc comments mention
    // `{id, content}`, and a bare `indexOf("}")` stopped inside that example.
    const request = rust.slice(start, rust.indexOf("\n}", start));
    const conditional = /base_version|expected_version|If-Match/.test(request);
    if (conditional) {
      note("SERVER GAP CLOSED: DocsSaveRequest carries a version precondition");
    } else {
      note("SERVER GAP OPEN: POST /api/docs/autosave ignores expected_version; " +
        "the live server can still accept a stale whole-document body before the " +
        "client sees previous_version");
    }
    note("SERVER GAP OPEN: no durable block id/revision manifest on the autosave wire; " +
      "a one-character edit still sends the whole article");
  }

  console.log("\n" + "=".repeat(64));
  console.log("DOCS FIVE-EDITOR CONFLICT RESULTS (#3710)");
  console.log("=".repeat(64));
  console.log("PASS " + passed + " | FAIL " + failed + " | NOTES " + notes.length);
  console.log("=".repeat(64));
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error("FAIL harness crashed — " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
