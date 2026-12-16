"use strict";

const { createStore, createServer } = require("./issue_3705_five_editor_model.js");

function createHub(server) {
  let active = server;
  const connections = new Set();
  const blocked = new Set();
  const metrics = { joins: 0, edits: 0, conflicts: 0, replays: 0, undos: 0 };

  function send(socket, message) {
    Promise.resolve().then(() => {
      if (socket.readyState === 1) {
        socket._fire("message", { data: JSON.stringify(message) });
      }
    });
  }

  function broadcast(message, except) {
    connections.forEach((socket) => {
      if (socket !== except && socket.readyState === 1 && socket.sheetId === message.sheet_id) {
        send(socket, message);
      }
    });
  }

  function attach(socket, clientId, sheetId) {
    socket.clientId = clientId;
    socket.sheetId = sheetId;
    socket.user = { id: clientId, name: clientId };
    if (blocked.has(clientId)) {
      Promise.resolve().then(() => {
        socket.readyState = 3;
        socket._fire("close", { code: 1006, reason: "server restart" });
      });
      return;
    }
    socket.readyState = 1;
    connections.add(socket);
    Promise.resolve().then(() => socket._fire("open", {}));
  }

  function detach(socket) {
    connections.delete(socket);
  }

  function receive(socket, msg) {
    if (!msg || !msg.msg_type) return;
    if (socket.user) { msg.user_id = socket.user.id; msg.user_name = socket.user.name; }
    const id = socket.sheetId;
    if (msg.msg_type === "hello") {
      metrics.joins += 1;
      const peer = { msg_type: "join", sheet_id: id, user_id: socket.user.id, user_name: socket.user.name, user_color: "#4ECDC4" };
      connections.forEach((other) => {
        if (other === socket || other.readyState !== 1 || other.sheetId !== id) return;
        send(other, peer);
        send(socket, { msg_type: "join", sheet_id: id, user_id: other.user.id, user_name: other.user.name, user_color: "#45B7D1" });
      });
      send(socket, { msg_type: "pong" });
      return;
    }
    if (msg.msg_type === "ping") { send(socket, { msg_type: "pong" }); return; }
    if (msg.msg_type === "cursor" || msg.msg_type === "selection" || msg.msg_type === "typing_start" || msg.msg_type === "typing_stop") {
      broadcast(Object.assign({}, msg, { sheet_id: id }), socket);
      return;
    }
    if (msg.msg_type === "edit") {
      metrics.edits += 1;
      const result = active.updateCell(socket.user.id, id, Number(msg.worksheet_index) || 0, Number(msg.row), Number(msg.col), msg.value, msg.seq == null ? null : Number(msg.seq));
      if (result.ok) {
        broadcast(Object.assign({ sheet_id: id }, result.event), null);
      } else if (result.conflict) {
        metrics.conflicts += 1;
        send(socket, { msg_type: "cell_conflict", sheet_id: id, row: msg.row, col: msg.col, value: result.conflict.current_value, seq: result.conflict.current_seq, user_id: socket.user.id });
      }
      return;
    }
    if (msg.msg_type === "undo" || msg.msg_type === "redo") {
      metrics.undos += 1;
      const result = active.undoStep(socket.user.id, id, msg.msg_type);
      if (result.ok) {
        send(socket, { msg_type: "undo_ack", applied: result.applied, skipped: result.skipped.length, remaining: result.remaining, version: result.version });
        result.applied.forEach((cell) => broadcast({
          msg_type: "cell_update", sheet_id: id, user_id: socket.user.id,
          row: cell.row, col: cell.col, worksheet_index: cell.worksheet_index, value: cell.value, seq: cell.seq,
        }, null));
      } else {
        send(socket, { msg_type: "undo_refused", reason: result.reason, applied: [] });
      }
      return;
    }
    if (msg.msg_type === "offline_replay") {
      metrics.replays += 1;
      const result = active.mergeReplay(socket.user.id, id, msg.since, msg.ops || []);
      send(socket, { msg_type: "offline_merged", applied: result.applied, lost: result.lost, superseded: result.superseded, version: result.version });
      result.applied.forEach((cell) => broadcast({
        msg_type: "cell_update", sheet_id: id, user_id: socket.user.id,
        row: cell.row, col: cell.col, worksheet_index: cell.worksheet_index, value: cell.value, seq: cell.seq,
      }, null));
    }
  }

  function drop(clientId, code, reason) {
    connections.forEach((socket) => {
      if (socket.clientId !== clientId) return;
      socket.readyState = 3;
      connections.delete(socket);
      Promise.resolve().then(() => socket._fire("close", { code: code || 1006, reason: reason || "" }));
    });
  }

  function dropAll() {
    connections.forEach((socket) => {
      socket.readyState = 3;
      Promise.resolve().then(() => socket._fire("close", { code: 1006, reason: "server restart" }));
    });
    connections.clear();
  }

  return {
    metrics, connections, blocked,
    setServer(next) { active = next; },
    getServer() { return active; },
    attach, detach, receive, broadcast, drop, dropAll,
    block(clientId, flag) { if (flag) blocked.add(clientId); else blocked.delete(clientId); },
    connectionsFor(clientId) { return Array.from(connections).filter((socket) => socket.clientId === clientId); },
  };
}

function createEnvironment(seed) {
  const store = createStore(seed);
  const server = createServer(store);
  const hub = createHub(server);
  const env = {
    store, server, hub,
    http(clientId, url, options) {
      if (url.indexOf("/api/sheet/load") === 0) {
        const id = /[?&]id=([^&]+)/.exec(url);
        return json(200, env.server.load(clientId, decodeURIComponent(id[1])));
      }
      if (/^\/api\/sheet\/[^/]+\/version$/.test(url)) {
        const id = decodeURIComponent(url.split("/")[3]);
        return json(200, env.server.version(id, clientId));
      }
      if (/^\/api\/sheet\/[^/]+\/ops\?since=/.test(url)) {
        const id = decodeURIComponent(url.split("/")[3]);
        const since = Number(/since=(\d+)/.exec(url)[1]);
        return json(200, env.server.opsSince(clientId, id, since));
      }
      if (url === "/api/sheet/cell") {
        const body = JSON.parse(options.body || "{}");
        const result = env.server.updateCell(clientId, body.sheet_id, Number(body.worksheet_index) || 0, Number(body.row), Number(body.col), body.value, body.since);
        if (result.ok) {
          env.hub.broadcast(Object.assign({ sheet_id: body.sheet_id }, result.event), null);
          return json(200, result);
        }
        return json(409, result);
      }
      if (url === "/api/sheet/save") {
        const body = JSON.parse(options.body || "{}");
        return json(200, env.server.save(clientId, body.id, body.name));
      }
      return json(404, { error: "not found: " + url });
    },
    restart() {
      env.hub.dropAll();
      env.server = createServer(env.store);
      env.hub.setServer(env.server);
      return env.server;
    },
  };
  return env;
}

function json(status, body) {
  return { ok: status >= 200 && status < 300, status, json() { return Promise.resolve(body); } };
}

module.exports = { createEnvironment, createHub };

