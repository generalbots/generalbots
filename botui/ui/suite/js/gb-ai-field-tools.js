/*
 * #4159 — shared field-transform tools for the universal field wizard.
 *
 * Pure helpers used by both the LLM transform bus and the field wizard:
 * scope resolution, the slash parser, local action ranking, ghost
 * completion gating, clipboard classification and a deterministic hash for
 * provenance/audit records (never the field content).
 *
 * No network, no model, no DOM mutation happens here.
 */
(function (window) {
  "use strict";

  var RANK_KEY = "gb.ai.rank.v1";
  var RANK_DAYS = 30;
  var DAY = 86400000;
  var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

  function hash(text) {
    // FNV-1a: stable, dependency-free, only for change detection.
    var value = String(text == null ? "" : text);
    var h = 0x811c9dc5;
    for (var i = 0; i < value.length; i += 1) {
      h ^= value.charCodeAt(i);
      h = (h + ((h << 1) + (h << 4) + (h << 7) + (h << 8) + (h << 24))) >>> 0;
    }
    return ("00000000" + h.toString(16)).slice(-8);
  }

  function clamp(value, min, max) {
    var n = Number(value);
    if (!isFinite(n)) n = min;
    return Math.max(min, Math.min(max, n));
  }

  function scope(text, start, end) {
    var value = String(text == null ? "" : text);
    var from = clamp(start == null ? 0 : start, 0, value.length);
    var to = clamp(end == null ? from : end, from, value.length);
    var kind = to > from ? "selection" : "field";
    return {
      kind: kind,
      start: kind === "selection" ? from : 0,
      end: kind === "selection" ? to : value.length,
      text: kind === "selection" ? value.slice(from, to) : value,
      counts: { selection: to - from, field: value.length },
    };
  }

  function charCounts(text, start, end) {
    var info = scope(text, start, end);
    return info.counts;
  }

  /*
   * A slash token is a command only at offset 0 (empty field, or a selection
   * that starts at 0). Everything else — "/usr/bin", "12/05", "10/m" — is
   * plain text. Unknown verbs are never commands.
   */
  function parseSlash(value, options) {
    var opts = options || {};
    var text = String(value == null ? "" : value);
    if (opts.disabled === true) return null;
    if (text.charAt(0) !== "/") return null;
    if (opts.selectionStart != null && Number(opts.selectionStart) !== 0) return null;
    var match = /^\/([a-z][a-z-]*)(?::([A-Za-z][A-Za-z-]*))?(?:\s+([\s\S]*))?$/.exec(text);
    if (!match) return null;
    var name = match[1].toLowerCase();
    var arg = match[2] ? match[2].trim() : "";
    var rest = match[3] ? match[3].trim() : "";
    var params = {};
    var action = "";
    if (name === "fix" || name === "improve" || name === "rewrite" || name === "shorten" ||
        name === "expand" || name === "table" || name === "list" || name === "summarize" ||
        name === "explain" || name === "fix-casing" || name === "format") {
      action = name === "rewrite" ? "improve" : name;
    } else if (name === "formal" || name === "casual") {
      action = name;
    } else if (name === "tone") {
      if (arg !== "formal" && arg !== "casual") return null;
      action = arg;
    } else if (name === "to" || name === "translate") {
      if (LOCALES.indexOf(arg) < 0) return null;
      action = "translate";
      params.target = arg;
    } else if (name === "custom") {
      if (!rest) return null;
      action = "custom";
      params.instruction = rest;
    } else {
      return null;
    }
    return { action: action, params: params, command: name, raw: text };
  }

  function isCommandPosition(value, selectionStart) {
    return String(value == null ? "" : value).charAt(0) === "/" && Number(selectionStart || 0) === 0;
  }

  function storageKey(context) {
    var ctx = context || {};
    return ["gb.ai.rank", ctx.app || "-", ctx.semantics || "-", ctx.locale || "en"].join(".");
  }

  function readStore() {
    try {
      var raw = window.localStorage && window.localStorage.getItem(RANK_KEY);
      var parsed = raw ? JSON.parse(raw) : {};
      return parsed && typeof parsed === "object" ? parsed : {};
    } catch (error) {
      return {};
    }
  }

  function writeStore(store) {
    try {
      if (window.localStorage) window.localStorage.setItem(RANK_KEY, JSON.stringify(store));
    } catch (error) { /* private mode: ranking silently stays in memory */ }
  }

  function decayed(entry, now) {
    if (!entry || !entry.score) return 0;
    var age = Math.max(0, now - Number(entry.at || now)) / DAY;
    return Number(entry.score) * Math.pow(0.5, age / RANK_DAYS);
  }

  function rankingScores(context) {
    var store = readStore();
    var bucket = store[storageKey(context)] || {};
    var now = Date.now();
    var out = {};
    Object.keys(bucket).forEach(function (id) { out[id] = decayed(bucket[id], now); });
    return out;
  }

  /*
   * Learned order: the three most-accepted actions for app + semantic +
   * locale move to the front; every other action keeps its catalog position.
   * Nothing is removed and safety filtering happens before this function.
   */
  function ranked(ids, context) {
    var list = (ids || []).slice();
    var scores = rankingScores(context);
    var scored = list.filter(function (id) { return scores[id] > 0; })
      .map(function (id, index) { return { id: id, score: scores[id], index: index }; })
      .sort(function (a, b) { return b.score - a.score || a.index - b.index; })
      .slice(0, 3)
      .map(function (entry) { return entry.id; });
    var rest = list.filter(function (id) { return scored.indexOf(id) < 0; });
    return scored.concat(rest);
  }

  function record(id, context) {
    if (!id) return;
    var store = readStore();
    var key = storageKey(context);
    var bucket = store[key] || {};
    var now = Date.now();
    var score = Math.min(20, decayed(bucket[id], now) + 1);
    bucket[id] = { score: score, at: now };
    store[key] = bucket;
    writeStore(store);
  }

  function resetRanking() {
    writeStore({});
  }

  function filterActions(query, actions) {
    var q = String(query == null ? "" : query).trim();
    if (!q) return (actions || []).slice();
    if (q.charAt(0) === "/") {
      var parsed = parseSlash(q);
      if (parsed) return (actions || []).filter(function (action) { return action.id === parsed.action; });
      q = q.slice(1);
    }
    var lower = q.toLowerCase();
    return (actions || []).filter(function (action) {
      return [action.id, action.key, action.label].some(function (field) {
        return String(field || "").toLowerCase().indexOf(lower) >= 0;
      });
    });
  }

  /*
   * Ghost completion is opt-in, prose/markdown only, and never runs while an
   * IME composition or a transform is active. Offline falls back to the
   * deterministic trigram predictor shipped in ai-features.js.
   */
  function ghost(options) {
    var opts = options || {};
    var semantic = opts.semantics || "";
    if (semantic !== "prose" && semantic !== "markdown") {
      return { status: "none", reason: "semantics" };
    }
    if (opts.enabled !== true) return { status: "none", reason: "disabled" };
    if (opts.composing === true) return { status: "none", reason: "composing" };
    if (opts.busy === true) return { status: "none", reason: "busy" };
    var text = String(opts.text == null ? "" : opts.text);
    if (!text || text.length < 3) return { status: "none", reason: "short" };
    var features = window.AIFeatures;
    if (!features || typeof features.predictNext !== "function") {
      return { status: "none", reason: "unavailable" };
    }
    var lang = String(opts.locale || "").indexOf("en") === 0 ? "en" : "pt";
    var candidates = features.predictNext(text, lang) || [];
    if (!candidates.length) return { status: "none", reason: "no-candidate" };
    return { status: "local", suggestion: String(candidates[0]), candidates: candidates.slice(0, 3) };
  }

  function looksTabular(text) {
    var lines = String(text || "").split(/\r?\n/).filter(function (line) { return line.trim(); });
    if (lines.length < 2) return false;
    var first = lines[0];
    var pipes = (first.match(/\|/g) || []).length;
    var tabs = (first.match(/\t/g) || []).length;
    var commas = (first.match(/,/g) || []).length;
    return pipes >= 1 || tabs >= 1 || commas >= 1;
  }

  function classifyPaste(text, types) {
    var value = String(text == null ? "" : text);
    var list = types || [];
    var rich = list.indexOf("text/html") >= 0 || (list.indexOf && list.indexOf("text/rtf") >= 0);
    var lines = value.split(/\r?\n/).filter(function (line) { return line.trim(); });
    return {
      offer: rich || value.length > 200,
      rich: !!rich,
      bytes: value.length,
      multiline: lines.length > 1,
      tabular: looksTabular(value),
    };
  }

  function markdownTable(rows) {
    var table = (rows || []).filter(function (row) { return row && row.length; });
    if (!table.length) return "";
    var width = table.reduce(function (max, row) { return Math.max(max, row.length); }, 0);
    function line(row) {
      var cells = [];
      for (var i = 0; i < width; i += 1) cells.push(String(row[i] == null ? "" : row[i]).trim());
      return "| " + cells.join(" | ") + " |";
    }
    var out = [line(table[0]), "|" + new Array(width + 1).join(" --- |")];
    table.slice(1).forEach(function (row) { out.push(line(row)); });
    return out.join("\n");
  }

  window.GBAiTools = {
    LOCALES: LOCALES,
    hash: hash,
    scope: scope,
    charCounts: charCounts,
    parseSlash: parseSlash,
    isCommandPosition: isCommandPosition,
    ranked: ranked,
    rankingScores: rankingScores,
    record: record,
    resetRanking: resetRanking,
    filterActions: filterActions,
    ghost: ghost,
    classifyPaste: classifyPaste,
    looksTabular: looksTabular,
    markdownTable: markdownTable,
  };
})(window);
