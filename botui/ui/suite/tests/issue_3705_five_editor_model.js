"use strict";

function clone(value) {
  return JSON.parse(JSON.stringify(value));
}
function keyOf(ws, row, col) {
  return ws + ":" + row + ":" + col;
}

function coordOf(key) {
  const parts = String(key).split(":").map(Number);
  return { ws: parts[0] || 0, row: parts[1] || 0, col: parts[2] || 0 };
}

function rank(op) {
  return [Number(op.clock) || 0, String(op.actor) || "", String(op.id) || ""];
}

function dominates(a, b) {
  const left = rank(a);
  const right = rank(b);
  for (let i = 0; i < left.length; i += 1) {
    if (left[i] > right[i]) return true;
    if (left[i] < right[i]) return false;
  }
  return false;
}

function createCellState() {
  const winners = new Map();
  return {
    winners,
    apply(op) {
      const current = winners.get(op.cell);
      if (current && !dominates(op, current)) return false;
      winners.set(op.cell, op);
      return true;
    },
    op(cell) { return winners.get(cell) || null; },
    value(cell) {
      const winner = winners.get(cell);
      return winner ? winner.value : undefined;
    },
    maxClock() {
      let max = 0;
      winners.forEach((op) => { max = Math.max(max, op.clock); });
      return max;
    },
    size() { return winners.size; },
  };
}

function colIndex(name) {
  let n = 0;
  for (let i = 0; i < name.length; i += 1) n = n * 26 + (name.charCodeAt(i) - 64);
  return n - 1;
}

function evalFormula(text, worksheet) {
  let expression = String(text || "").slice(1);
  let bad = false;
  expression = expression.replace(/\b([A-Z]+)(\d+)\b/g, (_, col, row) => {
    const data = worksheet.data[(Number(row) - 1) + "," + colIndex(col)];
    const raw = data && data.value != null ? String(data.value) : "";
    if (raw === "" || raw.startsWith("#")) { bad = true; return "0"; }
    const number = Number(raw);
    if (!isFinite(number)) { bad = true; return "0"; }
    return String(number);
  });
  if (bad || !/^[0-9+\-*/(). ]+$/.test(expression)) return "#VALUE!";
  try {
    const value = Function("return (" + expression + ");")();
    return typeof value === "number" && isFinite(value) ? String(value) : "#VALUE!";
  } catch (_) {
    return "#VALUE!";
  }
}

function recalc(workbook) {
  workbook.worksheets.forEach((worksheet) => {
    Object.keys(worksheet.data).sort().forEach((key) => {
      const data = worksheet.data[key];
      if (data && data.formula) data.value = evalFormula(data.formula, worksheet);
    });
  });
}

function createStore(seed) {
  return {
    workbook: clone(seed),
    oplog: { version: 0, ops: [] },
    writes: 0,
  };
}

function createServer(store) {
  const metrics = {
    materializations: 0,
    scratch_sessions: 0,
    loads: 0,
    saves: 0,
    accepted: 0,
    stale: 0,
    replays: 0,
    undo: 0,
  };
  const sessions = new Map();
  const collab = new Map();

  function sessionKey(user, id) {
    return id && id !== "current" ? id : user + ":" + id;
  }

  function ensureCollab(id, session) {
    let state = collab.get(id);
    if (!state) {
      state = { cells: createCellState(), undo: createUndo() };
      collab.set(id, state);
    }
    if (state.cells.size() === 0) {
      session.ops.forEach((op) => {
        if (op.kind !== "cell_update") return;
        const payload = op.payload || {};
        const clock = Number(payload.clock) || op.seq;
        state.cells.apply({
          id: op.user_id + ":" + clock,
          actor: op.user_id,
          clock,
          cell: keyOf(Number(payload.worksheet_index) || 0, Number(payload.row), Number(payload.col)),
          value: payload.value == null ? null : String(payload.value),
        });
      });
      state.undo.reset(state.cells.maxClock());
    }
    return state;
  }

  function open(user, id) {
    const key = sessionKey(user, id);
    let session = sessions.get(key);
    if (session) return session;
    let workbook;
    let ops = [];
    let version = 0;
    if (id && id !== "current") {
      if (!store.workbook || store.workbook.id !== id) {
        throw new Error("sheet not found: " + id);
      }
      workbook = clone(store.workbook);
      ops = clone(store.oplog.ops || []);
      version = Number(store.oplog.version) || 0;
      metrics.materializations += 1;
    } else {
      workbook = { id: "current", name: "Scratch " + user, owner_id: user, acl: {}, worksheets: [{ name: "Sheet1", data: {} }] };
      metrics.scratch_sessions += 1;
    }
    session = {
      key,
      id: id || "current",
      user,
      workbook,
      ops,
      version,
      dirty: false,
      deleted: false,
      saveCount: 0,
    };
    sessions.set(key, session);
    return session;
  }

  function reserve(session) {
    session.version += 1;
    return session.version;
  }

  function observe(session, seq) {
    session.version = Math.max(session.version, Number(seq) || 0);
  }

  function log(session, seq, user, kind, payload) {
    session.ops.push({ seq, user_id: user, kind, payload: clone(payload) });
    while (session.ops.length > 512) session.ops.shift();
  }

  function writeCell(session, ws, row, col, value) {
    const worksheet = session.workbook.worksheets[ws];
    if (!worksheet) return;
    const key = row + "," + col;
    const text = value == null ? "" : String(value);
    const data = worksheet.data[key] || {};
    if (text.startsWith("=")) {
      data.formula = text;
      data.value = evalFormula(text, worksheet);
    } else {
      data.formula = null;
      data.value = text;
    }
    worksheet.data[key] = data;
    recalc(session.workbook);
  }

  function persist(session) {
    if (session.deleted || session.id === "current") return;
    store.workbook = clone(session.workbook);
    store.oplog = { version: session.version, ops: clone(session.ops) };
    store.writes += 1;
    metrics.saves += 1;
    session.dirty = false;
    session.saveCount += 1;
  }

  function flushAll() {
    sessions.forEach((session) => {
      if (session.dirty) persist(session);
    });
  }

  function stale(winner, base) {
    return {
      ok: false,
      code: "sheet_write_stale",
      conflict: {
        base_seq: base,
        current_seq: winner ? winner.clock : 0,
        current_actor: winner ? winner.actor : "",
        current_value: winner ? winner.value : null,
      },
    };
  }

  // Owner/editor grants write; a viewer only reads and receives frames (#3705).
  // An unsaved scratch workbook has no ACL yet and stays editable by its owner.
  function canEdit(workbook, user) {
    if (workbook.owner_id === user) return true;
    const acl = workbook.acl || {};
    if (!Object.keys(acl).length) return true;
    const role = acl[user];
    return role === "owner" || role === "editor";
  }

  function updateCell(user, id, ws, row, col, value, base, options) {
    const session = open(user, id);
    if (!session.workbook.worksheets[ws]) return { ok: false, error: "Invalid worksheet index" };
    if (!canEdit(session.workbook, user)) return { ok: false, error: "forbidden" };
    const state = ensureCollab(session.id, session);
    const cell = keyOf(ws, row, col);
    const winner = state.cells.op(cell);
    const cursor = base === null || base === undefined ? null : Number(base);
    if (cursor !== null && winner && winner.clock > cursor) {
      metrics.stale += 1;
      return stale(winner, cursor);
    }
    const seq = reserve(session);
    if (options && options.inverse && (!winner || winner.actor !== user)) {
      metrics.stale += 1;
      return stale(winner, 0);
    }
    const op = { id: user + ":" + seq, actor: user, clock: seq, cell, value: value == null ? null : String(value) };
    if (!state.cells.apply(op)) {
      metrics.stale += 1;
      return stale(state.cells.op(cell), cursor === null ? 0 : cursor);
    }
    const before = winner ? winner.value : null;
    if (!(options && options.inverse)) state.undo.record(user, cell, before, op.value);
    state.undo.observe(seq);
    log(session, seq, user, "cell_update", {
      row, col, worksheet_index: ws, value: op.value,
    });
    writeCell(session, ws, row, col, op.value);
    session.dirty = true;
    metrics.accepted += 1;
    const event = {
      msg_type: "cell_update",
      sheet_id: session.id,
      user_id: user,
      row, col,
      worksheet_index: ws,
      value: op.value,
      seq,
    };
    return { ok: true, success: true, seq, event, cell: { worksheet_index: ws, row, col, value: op.value, seq } };
  }

  function mergeReplay(user, id, cursor, ops) {
    const session = open(user, id);
    const state = ensureCollab(session.id, session);
    const floor = (Number(cursor) || 0) + 1;
    const latest = new Map();
    ops.forEach((op) => {
      latest.set(keyOf(Number(op.worksheet_index) || 0, Number(op.row), Number(op.col)), op);
    });
    const superseded = ops.length - latest.size;
    const cells = Array.from(latest.keys()).sort();
    const applied = [];
    let lost = 0;
    cells.forEach((cell) => {
      const item = latest.get(cell);
      const point = coordOf(cell);
      const clock = Math.max(Number(item.clock) || 0, floor);
      const candidate = {
        id: user + ":" + clock,
        actor: user,
        clock,
        cell,
        value: item.value == null ? null : String(item.value),
      };
      if (state.cells.apply(candidate)) {
        state.undo.record(user, cell, null, candidate.value);
        state.undo.observe(clock);
        applied.push(Object.assign({}, point, { value: candidate.value, clock }));
      } else {
        lost += 1;
      }
    });
    if (applied.length) observe(session, Math.max.apply(null, applied.map((op) => op.clock)));
    const writes = applied.map((op) => {
      const seq = reserve(session);
      log(session, seq, user, "cell_update", {
        row: op.row, col: op.col, worksheet_index: op.ws,
        value: op.value, clock: op.clock, source: "offline_replay",
      });
      writeCell(session, op.ws, op.row, op.col, op.value);
      return { worksheet_index: op.ws, row: op.row, col: op.col, value: op.value, seq };
    });
    session.dirty = true;
    metrics.replays += 1;
    return { applied: writes, lost, superseded, version: session.version };
  }

  function undoStep(user, id, direction) {
    const session = open(user, id);
    const state = ensureCollab(session.id, session);
    const outcome = state.undo.step(user, direction, state.cells);
    if (!outcome.ok) return outcome;
    const writes = [];
    outcome.ops.forEach((op) => {
      const point = op.cell || {};
      const result = updateCell(user, id, point.ws, point.row, point.col, op.value, null, { inverse: true });
      if (result.ok) writes.push(result.cell);
    });
    if (!writes.length) return { ok: false, reason: "overwritten", applied: [], skipped: outcome.skipped.map(coordOf) };
    metrics.undo += 1;
    return {
      ok: true,
      applied: writes,
      skipped: outcome.skipped.map(coordOf),
      remaining: state.undo.depth(user),
      version: session.version,
    };
  }

  function opsSince(user, id, since) {
    const session = open(user, id);
    const all = session.ops.filter((op) => op.seq > Number(since || 0));
    const oldest = session.ops.length ? session.ops[0].seq : 0;
    const truncated = Number(since) > 0 && since < oldest - 1;
    return { ok: true, truncated, version: session.version, ops: all };
  }

  function version(id, user) {
    const session = open(user || "reader", id);
    return { version: session.version };
  }

  function load(user, id) {
    const session = open(user, id);
    metrics.loads += 1;
    return clone(session.workbook);
  }

  function save(user, id, name) {
    const session = open(user, id);
    if (name) session.workbook.name = name;
    persist(session);
    return { id: session.workbook.id, success: true, name: session.workbook.name, fidelity: "written" };
  }

  function scratch(user) {
    const session = open(user, "current");
    return clone(session.workbook);
  }

  function closeDuringSave(id) {
    const session = sessions.get(id);
    if (!session) return { skipped: true };
    session.dirty = true;
    session.deleted = true;
    persist(session);
    return { skipped: true, persisted: false, id };
  }

  return {
    metrics, store, sessions, collab,
    open, updateCell, mergeReplay, undoStep, opsSince, version, load, save, scratch,
    flushAll, persist, closeDuringSave,
    dump(user, id) { return clone(open(user, id).workbook); },
  };
}

function createUndo() {
  const stacks = new Map();
  let clock = 0;
  function bucket(actor) {
    if (!stacks.has(actor)) stacks.set(actor, { undo: [], redo: [] });
    return stacks.get(actor);
  }
  return {
    observe(value) { clock = Math.max(clock, Number(value) || 0); },
    reset(value) { stacks.clear(); clock = Number(value) || 0; },
    record(actor, cell, before, after) {
      bucket(actor).undo.push({ changes: [{ cell, before, after }] });
      bucket(actor).redo.length = 0;
    },
    depth(actor) {
      const b = bucket(actor);
      return { undo: b.undo.length, redo: b.redo.length };
    },
    step(actor, direction, state) {
      const b = bucket(actor);
      const source = direction === "redo" ? b.redo : b.undo;
      const target = direction === "redo" ? b.undo : b.redo;
      const record = source.pop();
      if (!record) return { ok: false, reason: "empty" };
      const ops = [];
      const skipped = [];
      record.changes.forEach((change) => {
        const winner = state.op(change.cell);
        if (!winner || winner.actor !== actor) {
          skipped.push(change.cell);
          return;
        }
        ops.push({ cell: coordOf(change.cell), value: direction === "redo" ? change.after : change.before });
      });
      if (!ops.length) return { ok: false, reason: "overwritten", applied: [], skipped: skipped.map(coordOf) };
      target.push(record);
      return { ok: true, ops, skipped };
    },
  };
}


module.exports = {
  clone, keyOf, coordOf, createCellState, colIndex, evalFormula, recalc,
  createStore, createServer, createUndo,
};
