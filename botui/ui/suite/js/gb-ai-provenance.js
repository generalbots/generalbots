/*
 * #4159 — AI provenance for editable fields (gbgov auditability).
 *
 * A provenance row is written only when an AI suggestion is accepted. It
 * carries before/after hashes and lengths by default; the full text is stored
 * only when the org policy explicitly enables content logging. Reverting is
 * its own action and the row keeps its history. The store is local and
 * survives navigation within the session; nothing is sent anywhere.
 */
(function (window) {
  "use strict";

  var KEY = "gb.ai.provenance.v1";
  var MAX_ROWS = 200;

  function now() { return Date.now(); }

  function hash(text) {
    var tools = window.GBAiTools;
    if (tools && typeof tools.hash === "function") return tools.hash(text);
    return String(text == null ? "" : text).length.toString(16);
  }

  function read() {
    try {
      var raw = window.localStorage && window.localStorage.getItem(KEY);
      var parsed = raw ? JSON.parse(raw) : [];
      return Array.isArray(parsed) ? parsed : [];
    } catch (error) {
      return [];
    }
  }

  function write(rows) {
    try {
      if (window.localStorage) window.localStorage.setItem(KEY, JSON.stringify(rows.slice(-MAX_ROWS)));
    } catch (error) { /* private mode: audit stays unavailable rather than leaking */ }
  }

  /*
   * record() requires accepted === true. Previewing, reopening the menu or
   * dismissing a ghost therefore leaves no provenance entry.
   */
  function record(entry) {
    var data = entry || {};
    if (data.accepted !== true) return null;
    var before = data.before == null ? "" : String(data.before);
    var after = data.after == null ? "" : String(data.after);
    if (before === after) return null;
    var row = {
      id: "gbai-" + now() + "-" + Math.floor(Math.random() * 1e6),
      fieldId: String(data.fieldId || ""),
      app: String(data.app || ""),
      semantics: String(data.semantics || ""),
      action: String(data.action || ""),
      model: String(data.model || ""),
      provider: String(data.provider || ""),
      beforeHash: hash(before),
      afterHash: hash(after),
      beforeLength: before.length,
      afterLength: after.length,
      user: String(data.user || ""),
      at: now(),
      revertedAt: null,
      content: data.contentLogging === true ? { before: before, after: after } : null,
    };
    var rows = read();
    rows.push(row);
    write(rows);
    return row;
  }

  function list(filter) {
    var rows = read();
    var f = filter || {};
    return rows.filter(function (row) {
      if (f.fieldId && row.fieldId !== f.fieldId) return false;
      if (f.app && row.app !== f.app) return false;
      return true;
    });
  }

  function latest(fieldId) {
    var rows = list({ fieldId: fieldId });
    return rows.length ? rows[rows.length - 1] : null;
  }

  function diff(row) {
    if (!row) return null;
    if (row.content) {
      return { changed: row.content.before !== row.content.after, before: row.content.before, after: row.content.after, hasText: true };
    }
    return { changed: row.beforeHash !== row.afterHash, beforeHash: row.beforeHash, afterHash: row.afterHash, hasText: false };
  }

  /*
   * revert() returns the original text when content logging is on. Without
   * content only the caller can undo the native edit (one undo step); we still
   * stamp the row so the audit trail shows the reversal.
   */
  function revert(row) {
    if (!row || !row.id) return { ok: false, reason: "missing" };
    var rows = read();
    for (var i = 0; i < rows.length; i += 1) {
      if (rows[i].id !== row.id) continue;
      rows[i].revertedAt = now();
      write(rows);
      if (rows[i].content) return { ok: true, text: rows[i].content.before };
      return { ok: true, text: null, reason: "content-not-logged" };
    }
    return { ok: false, reason: "unknown" };
  }

  function exportAudit() {
    return list({}).map(function (row) {
      return {
        id: row.id, at: row.at, user: row.user, app: row.app, semantics: row.semantics,
        action: row.action, model: row.model, provider: row.provider,
        beforeHash: row.beforeHash, afterHash: row.afterHash,
        beforeLength: row.beforeLength, afterLength: row.afterLength, revertedAt: row.revertedAt,
      };
    });
  }

  function clear() { write([]); }

  window.GB = window.GB || {};
  window.GB.ai = window.GB.ai || {};
  window.GB.ai.provenance = {
    KEY: KEY,
    record: record,
    list: list,
    latest: latest,
    diff: diff,
    revert: revert,
    exportAudit: exportAudit,
    clear: clear,
  };
})(window);
