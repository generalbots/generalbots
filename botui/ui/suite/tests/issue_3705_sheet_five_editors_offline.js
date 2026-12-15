#!/usr/bin/env node
"use strict";

/*
 * #3705 — five independent editors, one saved workbook.
 *
 * Deterministic offline regression. It drives the shipped client modules
 * (real `collab.js` WebSocket dispatch + reconnect backoff, `collab-undo.js`
 * per-author undo/offline queue, `04b_collab_version.js` revision cursor and
 * stale-write banner, `05_sheet_api.js` REST writes, `06a_offline_replay.js`
 * merge-on-reconnect) against a model of the server paths in
 * `botsheet/src/collaboration/{merge,version,offline,undo,register}.rs` and
 * `botsheet-core/src/sessions.rs`.
 *
 * Asserts: cold open materializes one shared saved session, scratch stays
 * private, a sixth read-only observer converges but cannot write, accepted
 * revisions are unique and ordered, a stale write is explicitly resolved,
 * per-author undo never reverts a peer, a different-tab edit does not paint
 * the active tab, offline intent survives reconnect, a durable checkpoint
 * survives restart, and the saved workbook keeps its identity/comments/style.
 *
 * Not covered here (live server only): real browser contexts/CDP, the
 * authenticated `/ws/sheet/:id` handshake, Drive object storage and the xlsx
 * save-back identity, the 600 ms debounce + worker handoff, server-side
 * formula/recalc engine, DOM cursor anchoring, real p95 latency, and a
 * process restart on another worker.
 *
 * Run: node botui/ui/suite/tests/issue_3705_sheet_five_editors_offline.js
 */

const {
  fixture, createEnvironment, createClient, normalizeWorkbook, normalizedHash,
} = require("./issue_3705_five_editor_harness.js");

let passed = 0;
let failed = 0;

function check(condition, message, detail) {
  if (condition) {
    passed += 1;
    console.log("PASS " + message);
    return;
  }
  failed += 1;
  console.error("FAIL " + message + (detail === undefined ? "" : " — " + detail));
}

async function settle(rounds) {
  const count = rounds || 40;
  for (let i = 0; i < count; i += 1) await Promise.resolve();
}

function gridHash(client) {
  const rows = Array.from(client.grid.cells.keys()).sort((a, b) => {
    const pa = a.split(",").map(Number);
    const pb = b.split(",").map(Number);
    return pa[0] - pb[0] || pa[1] - pb[1];
  }).map((key) => {
    const item = client.grid.cells.get(key) || {};
    return [key, item.formula || (item.value == null ? "" : String(item.value))];
  });
  return JSON.stringify(rows);
}

function sheetHash(workbook, index) {
  const data = workbook.worksheets[index].data || {};
  const rows = Object.keys(data).sort((a, b) => {
    const pa = a.split(",").map(Number);
    const pb = b.split(",").map(Number);
    return pa[0] - pb[0] || pa[1] - pb[1];
  }).map((key) => {
    const item = data[key] || {};
    return [key, item.formula || (item.value == null ? "" : String(item.value))];
  });
  return JSON.stringify(rows);
}

function gridValue(client, row, col) {
  const item = client.grid.cells.get(row + "," + col) || {};
  return item.formula || (item.value == null ? "" : String(item.value));
}

function serverValue(server, id, ws, row, col) {
  const data = server.dump("checker", id).worksheets[ws].data[row + "," + col] || {};
  return data.formula || (data.value == null ? "" : String(data.value));
}

async function main() {
  const seed = fixture();
  // The sixth identity is a read-only observer: it sees accepted frames but
  // the shared workbook ACL must refuse every write it attempts.
  seed.acl["observer-3705"] = "viewer";
  const fixtureHash = normalizedHash(seed);
  const env = createEnvironment(seed);
  const savedId = seed.id;
  const ids = [
    { id: "alice-3705", name: "Alice" },
    { id: "bob-3705", name: "Bob" },
    { id: "carol-3705", name: "Carol" },
    { id: "dave-3705", name: "Dave" },
    { id: "erin-3705", name: "Erin" },
    { id: "observer-3705", name: "Olga" },
  ];
  const clients = ids.map((identity) => createClient(env, identity));
  const [A, B, C, D, E, O] = clients;
  const engine = (client) => client.sandbox.GBUndoEngine;

  // 1. Five cold opens against one saved workbook, a sixth read-only
  //    observer, plus private scratch.
  const opens = clients.map(async (client) => {
    const response = env.http(client.id, "/api/sheet/load?id=" + encodeURIComponent(savedId), {});
    const workbook = await response.json();
    client.workbook = workbook;
    client.seed(workbook);
    await client.init(savedId);
  });
  await Promise.all(opens);
  await settle(80);

  check(env.server.metrics.materializations === 1,
    "five cold opens materialize exactly one saved workbook session",
    "materializations=" + env.server.metrics.materializations);
  check(env.server.sessions.size === 1,
    "the session store holds one live session for the saved id",
    "sessions=" + Array.from(env.server.sessions.keys()).join(","));
  check(env.server.metrics.loads === 6, "each editor loaded the workbook once", "loads=" + env.server.metrics.loads);
  check(clients.every((client) => client.docId === savedId), "all editors bind the same saved workbook id");
  check(clients.every((client) => client.sandbox.GBCollab.isConnected()), "all six collaboration sockets are open");
  await settle(20);
  check(A.presence.length === 5, "Alice sees the other five identities", "presence=" + A.presence.length);

  // #3705 — the SSO flow leaves only an HttpOnly `gb-access-token` cookie, so
  // page JavaScript has no token to put in the URL. The client must connect
  // clean and the server must authenticate the upgrade from the cookie.
  const cookieOnly = createClient(env, { id: "cookie-3705", name: "Cookie" }, { cookieSession: true });
  await cookieOnly.init(savedId);
  await settle(40);
  check(cookieOnly.sandbox.GBCollab.isConnected(),
    "a cookie-only session connects to the sheet socket");
  check(cookieOnly.socketUrl().indexOf("token=") === -1,
    "no token is placed in the WS URL when the cookie is the credential",
    cookieOnly.socketUrl());
  check(A.socketUrl().indexOf("token=test-token") !== -1,
    "a legacy readable token is still passed for hosts outside the cookie domain",
    A.socketUrl());
  cookieOnly.sandbox.GBCollab.disconnect();
  await settle(10);

  const scratchA = env.server.scratch(A.id);
  const scratchB = env.server.scratch(B.id);
  check(scratchA.id === "current" && scratchB.id === "current",
    "unsaved scratch workbooks stay named current");
  check(scratchA.name !== scratchB.name,
    "the unsaved scratch namespace is private per user");
  check(env.server.metrics.scratch_sessions === 2,
    "scratch sessions never share the saved session", "scratch=" + env.server.metrics.scratch_sessions);
  check(env.store.workbook.id === savedId, "scratch does not replace the saved workbook identity");
  const denied = await O.write(0, 2, "observer-write");
  await settle(20);
  check(denied.ok === false && denied.error === "forbidden",
    "a viewer cannot write the shared workbook", JSON.stringify(denied));
  check(serverValue(env.server, savedId, 0, 2, 0) === "seed-a",
    "the refused observer write leaves the cell untouched");
  check(gridValue(O, 2, 0) === "seed-a", "the observer keeps the authoritative value");

  // 2. A edits inputs, B changes formulas that depend on them.
  const a1 = await A.write(0, 0, "10");
  const a2 = await A.write(1, 0, "20");
  await settle(20);
  check(a1.ok && a2.ok && a2.seq > a1.seq, "A's two input edits take increasing revisions",
    "seqs=" + a1.seq + "," + (a2.seq || "?"));
  check(serverValue(env.server, savedId, 0, 0, 0) === "10" && serverValue(env.server, savedId, 0, 1, 0) === "20",
    "the workbook holds A's input cells");

  const b1 = await B.write(0, 1, "=A1*2");
  const b2 = await B.write(1, 1, "=A1+A2");
  await settle(20);
  const acceptedSeqs = [a1.seq, a2.seq, b1.seq, b2.seq];
  check(new Set(acceptedSeqs).size === acceptedSeqs.length &&
    acceptedSeqs.every((seq, index) => index === 0 || seq > acceptedSeqs[index - 1]),
    "accepted edits carry unique, strictly increasing operation ids",
    "seqs=" + acceptedSeqs.join(","));
  check(b1.ok && b2.ok, "B's dependent formula writes are accepted");
  const formulaCell = env.server.dump("checker", savedId).worksheets[0].data["0,1"];
  const formulaCell2 = env.server.dump("checker", savedId).worksheets[0].data["1,1"];
  check(formulaCell.formula === "=A1*2" && formulaCell.value === "20",
    "B1 keeps the formula and evaluates 10*2=20", JSON.stringify(formulaCell));
  check(formulaCell2.formula === "=A1+A2" && formulaCell2.value === "30",
    "B2 recalculates when A's inputs change", JSON.stringify(formulaCell2));
  check(gridValue(A, 0, 1) === "=A1*2", "A receives B's formula through the live edit frame",
    gridValue(A, 0, 1));

  // 3. C pastes a range through the same per-cell revision path.
  await C.paste(2, 0, ["p1", "p2", "p3"]);
  await settle(30);
  check(["p1", "p2", "p3"].every((value, index) => serverValue(env.server, savedId, 0, 2, index) === value),
    "C's three-cell paste is persisted in order");
  check(["p1", "p2", "p3"].every((value, index) => gridValue(A, 2, index) === value),
    "the paste reaches every peer");
  check(engine(C).undoDepth(C.id) >= 1, "C's paste is one per-author undo group");

  // 4. D drives the row-shift anchor primitive (the sheet still has no insert
  //    row UI; #3210 follow-up). The anchor survives insert+delete.
  const anchor = engine(D).createAnchor(0, 3, 1);
  engine(D).insertRows(0, 0, 1);
  const shifted = engine(D).resolveAnchor(anchor);
  engine(D).deleteRows(0, 0, 1);
  const restored = engine(D).resolveAnchor(anchor);
  check(shifted && shifted.row === 4, "D's row insert shifts the stable anchor", JSON.stringify(shifted));
  check(restored && restored.row === 3, "undoing the row shift returns the anchor", JSON.stringify(restored));

  // 5. E edits a different worksheet; it must not repaint another tab.
  const currentForE = await E.reload();
  E.switchTab(1, currentForE);
  const tabEdit = await E.write(0, 0, "summary-tab-edit");
  await settle(30);
  check(tabEdit.ok && serverValue(env.server, savedId, 1, 0, 0) === "summary-tab-edit",
    "E's edit lands on worksheet 1");
  check(gridValue(A, 0, 0) === "10",
    "a worksheet-1 frame does not overwrite the active worksheet-0 cell",
    "Alice A1=" + gridValue(A, 0, 0));
  check(gridValue(A, 0, 1) === "=A1*2",
    "a worksheet-1 frame does not overwrite another tab's formula",
    "Alice B1=" + gridValue(A, 0, 1));

  // 6. Per-author undo: only the caller's own step is reverted.
  await A.write(4, 0, "A-undo");
  await B.write(4, 1, "B-undo");
  await settle(20);
  const ackA = await A.undo();
  await settle(30);
  check(ackA.msg_type === "undo_ack", "A's undo is acknowledged by the server", ackA.msg_type);
  check(gridValue(A, 0, 0) === "10" && gridValue(A, 4, 0) === "",
    "A's own edit is reverted", gridValue(A, 4, 0));
  check(gridValue(B, 4, 1) === "B-undo", "B's edit survives A's undo", gridValue(B, 4, 1));
  const ackB = await B.undo();
  await settle(30);
  check(ackB.msg_type === "undo_ack" && gridValue(B, 4, 1) === "", "B's own undo reverts B's edit");

  await A.write(4, 2, "A-guard");
  await B.write(4, 2, "B-wins");
  await settle(20);
  const guard = await A.undo();
  await settle(20);
  check(guard.msg_type === "undo_refused" && guard.reason === "overwritten",
    "A cannot undo a cell B now owns", guard.msg_type + "/" + guard.reason);
  check(serverValue(env.server, savedId, 0, 4, 2) === "B-wins",
    "the refused undo leaves B's value intact");

  // 7. Two stale writes: explicit take-theirs and keep-mine outcomes.
  const staleBase = B.sandbox.SheetVersion.cursor(savedId);
  await A.write(3, 0, "A-first");
  await settle(20);
  B.sandbox.SheetVersion.reset(savedId, staleBase);
  const staleOne = await B.write(3, 0, "B-loses");
  check(staleOne.stale === true && staleOne.conflict &&
    staleOne.conflict.current_actor === A.id && staleOne.conflict.current_value === "A-first",
    "a write under an old cursor is rejected with the authoritative value",
    JSON.stringify(staleOne.conflict));
  check(B.clickConflict("Take theirs"), "the conflict banner offers Take theirs");
  const took = await B.pendingConflict;
  await settle(20);
  check(took.kind === "take" && serverValue(env.server, savedId, 0, 3, 0) === "A-first",
    "Take theirs keeps the server value and does not overwrite it");
  check(gridValue(B, 3, 0) === "A-first", "B's grid shows the value it took");

  const keepBase = B.sandbox.SheetVersion.cursor(savedId);
  await A.write(3, 1, "A-second");
  await settle(20);
  B.sandbox.SheetVersion.reset(savedId, keepBase);
  const staleTwo = await B.write(3, 1, "B-second");
  check(staleTwo.stale === true, "the second conflicting write is rejected too");
  check(B.clickConflict("Keep mine"), "the conflict banner offers Keep mine");
  const kept = await B.pendingConflict;
  await settle(30);
  check(kept.kind === "keep" && kept.result && kept.result.ok !== false,
    "Keep mine rebases the edit on the conflict revision and saves it", JSON.stringify(kept));
  check(serverValue(env.server, savedId, 0, 3, 1) === "B-second",
    "the rebased write is the explicit winner");
  check(Number(kept.result.seq) > Number(staleTwo.conflict.current_seq),
    "the rebased revision is newer than the rejected base",
    kept.result.seq + " > " + staleTwo.conflict.current_seq);
  check(gridValue(A, 3, 1) === "B-second", "A sees the resolved winner");

  // 8. E disconnects; edits continue; E reconnects with pending intent.
  env.hub.block(E.id, true);
  env.hub.drop(E.id, 1006, "deterministic disconnect");
  await settle(30);
  check(!E.sandbox.GBCollab.isConnected(), "E is disconnected");
  E.offlineEdit(0, 1, "offline-intent");
  const currentForC = await C.reload();
  C.switchTab(1, currentForC);
  await C.write(0, 1, "peer-online");
  await settle(30);
  check(serverValue(env.server, savedId, 1, 0, 1) === "peer-online",
    "the peer edit lands while E is away");
  check(gridValue(A, 0, 1) === "=A1*2",
    "the worksheet-1 peer edit still does not paint Alice's worksheet 0",
    gridValue(A, 0, 1));
  check(engine(E).queueSize() === 1, "E buffers exactly one pending edit per cell",
    "queue=" + engine(E).queueSize());

  await E.advance(29000);
  await settle(20);
  check(!E.sandbox.GBCollab.isConnected(), "E stays offline through the reconnect backoff window");
  env.hub.block(E.id, false);
  await E.advance(2000);
  await settle(100);
  check(E.sandbox.GBCollab.isConnected(), "E reconnects after the blocked backoff");
  check(engine(E).queueSize() === 0, "E's offline queue is flushed", "queue=" + engine(E).queueSize());
  check(serverValue(env.server, savedId, 1, 0, 1) === "offline-intent",
    "the offline intent wins the reconnect merge");
  check(gridValue(E, 0, 1) === "offline-intent", "E sees its replayed value");
  check(gridValue(C, 0, 1) === "offline-intent", "the connected peer converges on the replay winner",
    gridValue(C, 0, 1));
  check(env.server.metrics.replays === 1, "the reconnect used one batched offline_replay frame");

  // 9. Durable save, identity, restart/handoff, independent reader.
  // A client snapshot taken before a peer edit is stale; the save is a session
  // flush, so it must never replace the later revision with that snapshot.
  const staleSnapshot = await A.reload();
  const currentForC2 = await C.reload();
  C.switchTab(0, currentForC2);
  await C.write(7, 0, "newer-than-snapshot");
  await settle(20);
  const saveReply = env.server.save(A.id, savedId, "Five editors");
  check(serverValue(env.server, savedId, 0, 7, 0) === "newer-than-snapshot",
    "a delayed save keeps the peer revision and does not replay a stale snapshot");
  check(normalizedHash(env.server.dump("checker", savedId)) !== normalizedHash(staleSnapshot),
    "the durable workbook is newer than the snapshot captured before the peer edit");
  check(saveReply.id === savedId, "save returns the same saved workbook id", saveReply.id);
  check(env.store.workbook.id === savedId, "the durable workbook keeps its identity");
  check(!env.server.sessions.has("current"), "no private scratch session was ever saved");

  const durableBeforeRestart = normalizedHash(env.store.workbook);
  const durableVersion = env.store.oplog.version;
  const scenarioMetrics = Object.assign({}, env.server.metrics);
  check(env.server.metrics.saves >= 1, "at least one durable checkpoint was written", "saves=" + env.server.metrics.saves);

  env.restart();
  await settle(20);
  await Promise.all(clients.map((client) => client.advance(6000)));
  await settle(120);
  check(clients.every((client) => client.sandbox.GBCollab.isConnected()),
    "all six clients reconnect after the service restart");
  check(env.server.metrics.materializations === 1,
    "the restarted service materializes the saved workbook once",
    "materializations=" + env.server.metrics.materializations);
  check(env.store.oplog.version >= durableVersion,
    "the restarted service resumes the durable revision counter",
    env.store.oplog.version + " >= " + durableVersion);
  check(normalizedHash(env.store.workbook) === durableBeforeRestart,
    "restart does not rewrite or lose the durable workbook");
  check(normalizedHash(env.server.dump("independent-reader", savedId)) === durableBeforeRestart,
    "an independent reader sees the same normalized workbook identity");
  const readerWorkbook = env.server.dump("independent-reader", savedId);
  check(readerWorkbook.comments.length === 1 && readerWorkbook.comments[0].text === "seed comment",
    "the durable workbook keeps its comment thread", JSON.stringify(readerWorkbook.comments));
  const styledCell = readerWorkbook.worksheets[0].data["0,0"] || {};
  check(styledCell.style && styledCell.style.bold === true,
    "the durable workbook keeps cell formatting", JSON.stringify(styledCell));

  for (const client of clients) {
    const workbook = await client.reload();
    client.switchTab(0, workbook);
    check(gridHash(client) === sheetHash(workbook, 0),
      client.id + " converges on worksheet 0 after restart");
    client.switchTab(1, workbook);
    check(gridHash(client) === sheetHash(workbook, 1),
      client.id + " converges on worksheet 1 after restart");
  }

  // 10. Record the ack/durability boundary separately (not a lost edit: the
  //     client saw an ack, but no durable checkpoint had been written yet).
  const workbookForA = await A.reload();
  A.switchTab(0, workbookForA);
  const afterCheckpoint = await A.write(9, 0, "acked-before-durable");
  await settle(20);
  check(afterCheckpoint.ok && serverValue(env.server, savedId, 0, 9, 0) === "acked-before-durable",
    "an acknowledged edit is visible in the live session");
  const storeBeforeCrash = normalizedHash(env.store.workbook);
  env.restart();
  const afterCrash = env.server.dump("independent-reader", savedId);
  check(normalizedHash(afterCrash) === storeBeforeCrash,
    "a restart before the debounce loses only the un-checkpointed ack, not the durable workbook");
  check((afterCrash.worksheets[0].data["9,0"] || {}).value !== "acked-before-durable",
    "the un-checkpointed ack is explicitly reported as not durable");

  env.server.updateCell(A.id, savedId, 0, 9, 1, "dirty-close", null);
  const closeBefore = normalizedHash(env.store.workbook);
  const closed = env.server.closeDuringSave(savedId);
  check(closed.skipped === true && normalizedHash(env.store.workbook) === closeBefore,
    "closing during a dirty save does not write the workbook back (#3052)");

  console.log("");
  console.log("METRIC fixture=" + fixtureHash.slice(0, 12) +
    " materializations=" + scenarioMetrics.materializations +
    " scratch=" + scenarioMetrics.scratch_sessions +
    " accepted=" + scenarioMetrics.accepted +
    " stale=" + scenarioMetrics.stale +
    " replays=" + scenarioMetrics.replays +
    " undos=" + scenarioMetrics.undo +
    " saves=" + scenarioMetrics.saves +
    " durable=" + durableBeforeRestart.slice(0, 12));
  console.log("LIVE-SERVER-REQUIRED browser contexts/CDP, authenticated /ws/sheet/:id, " +
    "Drive .json+xlsx save-back identity, 600 ms debounce/worker handoff, Rust recalc, " +
    "DOM cursor anchoring, p95 latency, and a real process restart on another worker");
  console.log("GAP row insert/undo has no sheet UI; the harness drives the anchor primitive only");
  console.log("TOTAL: " + (passed + failed) + " | PASS: " + passed + " | FAIL: " + failed);
  process.exitCode = failed > 0 ? 1 : 0;
}

main().catch((error) => {
  console.error("FAIL harness — " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
