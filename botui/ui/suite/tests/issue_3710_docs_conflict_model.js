"use strict";

/*
 * #3710 — deterministic Docs server copy for the five-editor harness.
 *
 * The shipped autosave sends the whole article. This model is the server the
 * client guard is written against: a save is accepted only when its
 * `expected_version` still matches the stored revision, so two editors cannot
 * both overwrite one another. The live server implements the same rule since
 * #3710; the harness keeps this deterministic copy so the client path is
 * testable offline without cargo.
 */

function paragraph(id, text) {
  return '<p data-block-id="' + id + '">' + text + "</p>";
}

function heading(id, text) {
  return '<h2 data-block-id="' + id + '">' + text + "</h2>";
}

function table(id, cells) {
  var rows = (cells || []).map(function (row) {
    return "<tr>" + row.map(function (cell) { return "<td>" + cell + "</td>"; }).join("") + "</tr>";
  }).join("");
  return '<table data-block-id="' + id + '"><tbody>' + rows + "</tbody></table>";
}

function comment(id, text) {
  return '<div data-comment-id="' + id + '" data-block-id="' + id + '">' + text + "</div>";
}

function fixture() {
  return [
    heading("h1", "Five editors"),
    paragraph("b0", "beginning"),
    paragraph("b1", "one"),
    paragraph("b2", "two"),
    paragraph("b3", "three"),
    paragraph("b4", "middle"),
    paragraph("b5", "five"),
    paragraph("b6", "six"),
    paragraph("b7", "end"),
    table("t1", [["A", "B"], ["C", "D"]]),
    comment("c1", "review: keep this comment")
  ].join("");
}

function createServer(html, id) {
  var state = {
    id: id || "doc-3710-five",
    title: "Five editors",
    version: 1,
    content: String(html || ""),
    history: []
  };
  var metrics = { accepted: 0, refused: 0, overwrites: 0 };

  function read() {
    return {
      id: state.id,
      title: state.title,
      version: state.version,
      content: state.content
    };
  }

  /* expectedVersion === undefined models the old unconditional autosave; the
     harness uses it only for the negative control. */
  function save(user, body, expectedVersion) {
    var expected = expectedVersion === undefined || expectedVersion === null
      ? null : Number(expectedVersion);
    if (expected !== null && expected !== state.version) {
      metrics.refused += 1;
      return {
        status: 409,
        ok: false,
        body: {
          code: "stale_version",
          error: "stale base_version",
          current_version: state.version,
          current_content: state.content
        }
      };
    }
    var previous = state.version;
    state.version += 1;
    state.content = String(body == null ? "" : body);
    metrics.accepted += 1;
    if (expected === null) metrics.overwrites += 1;
    state.history.push({
      user: user,
      previous_version: previous,
      new_version: state.version,
      content: state.content
    });
    return {
      status: 200,
      ok: true,
      body: {
        id: state.id,
        success: true,
        previous_version: String(previous),
        new_version: String(state.version),
        fidelity: "html",
        content: state.content
      }
    };
  }

  function snapshot() {
    return { id: state.id, version: state.version, content: state.content };
  }

  function restore(snap) {
    state.id = snap.id;
    state.version = Number(snap.version) || 1;
    state.content = String(snap.content || "");
    state.history = [];
    return read();
  }

  return {
    state: state,
    metrics: metrics,
    read: read,
    save: save,
    snapshot: snapshot,
    restore: restore
  };
}

function createClient(guard, server, identity, html) {
  var client = {
    id: identity.id,
    name: identity.name,
    server: server,
    html: String(html || ""),
    entry: { baseVersion: server.state.version, baseContent: String(html || "") },
    saves: 0,
    retries: 0,
    merged: 0,
    conflicts: 0
  };

  function load() { return server.read(); }

  function send(attempt, body, expectedVersion) {
    var reply = server.save(identity.id, body, expectedVersion);
    if (reply.status === 409 && attempt < guard.MAX_RETRIES) {
      client.retries += 1;
      return guard.recover(server.state.id, client.entry, body, reply.body, load)
        .then(function (recovered) {
          return send(attempt + 1, recovered.body, recovered.expectedVersion);
        });
    }
    if (reply.status !== 200) {
      return {
        ok: false,
        conflict: reply.body,
        body: body,
        expectedVersion: expectedVersion
      };
    }
    guard.accept(server.state.id, client.entry, reply.body, body);
    client.html = body;
    client.saves += 1;
    return { ok: true, saved: reply.body, body: body, expectedVersion: expectedVersion };
  }

  client.edit = function (from, to) {
    if (client.html.indexOf(from) < 0) throw new Error(client.id + " cannot find " + from);
    client.html = client.html.replace(from, to);
    return client.html;
  };

  client.save = function () {
    var local = client.html;
    return guard.reconcile(server.state.id, client.entry, local, load)
      .then(function (prepared) {
        if (prepared.merged) client.merged += 1;
        if (prepared.conflicts && prepared.conflicts.length) client.conflicts += prepared.conflicts.length;
        return send(0, prepared.body, prepared.expectedVersion);
      });
  };

  client.reload = function () {
    var doc = server.read();
    client.html = doc.content;
    client.entry = { baseVersion: doc.version, baseContent: doc.content };
    return client;
  };

  client.reconnect = function () {
    guard.markRemote(server.state.id);
    return client.save();
  };

  return client;
}

function occurrences(text, needle) {
  if (!needle) return 0;
  var count = 0;
  var at = 0;
  for (;;) {
    var index = String(text).indexOf(needle, at);
    if (index < 0) return count;
    count += 1;
    at = index + needle.length;
  }
}

module.exports = {
  fixture: fixture,
  paragraph: paragraph,
  heading: heading,
  table: table,
  comment: comment,
  createServer: createServer,
  createClient: createClient,
  occurrences: occurrences
};
