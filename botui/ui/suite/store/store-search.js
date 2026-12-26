"use strict";

/* #4057 — App Store task discovery.
 *
 * Builds one normalized index per catalog and locale: app names, descriptions,
 * keywords, curated command labels/summaries (never derived endpoints) and
 * localized task synonyms. Exact app names rank before command and task
 * matches. The matched action is shown under the app name; only a reviewed
 * navigation command gets an explicit Open button, and nothing runs on search,
 * Enter or preview. */
(function (window) {
  if (window.GBStoreSearch) return;

  var TASK_SYNONYMS = {
    clock: ["store-task-timezones", "store-task-stopwatch"],
    timer: ["store-task-stopwatch"],
    translation: ["store-task-translation"]
  };
  var STOP_WORDS = {
    a: 1, an: 1, the: 1, to: 1, for: 1, of: 1, in: 1, on: 1, my: 1, me: 1,
    your: 1, with: 1, and: 1, or: 1, uma: 1, um: 1, de: 1, da: 1, do: 1,
    das: 1, dos: 1, para: 1, por: 1, com: 1, e: 1, o: 1, os: 1, as: 1
  };
  var index = {};
  var indexedCatalog = null;
  var indexedLocale = null;

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params || {}) : null;
    // The direct route has no shared translator; only substitute the fallback here.
    if (text != null && text !== fallback && text !== key) return String(text);
    return String(fallback).replace(/\{\s*\$?\s*([^{}]+?)\s*\}/g, function (token, name) {
      return params && Object.prototype.hasOwnProperty.call(params, name)
        ? String(params[name] == null ? "" : params[name]) : token;
    });
  }

  function normalize(value) {
    var text = String(value == null ? "" : value).toLowerCase();
    if (typeof text.normalize === "function") {
      text = text.normalize("NFD").replace(/[\u0300-\u036f]/g, "");
    }
    return text.replace(/\s+/g, " ").trim();
  }

  function stem(word) {
    var w = String(word || "");
    if (w.length > 4 && /ing$/.test(w)) {
      var base = w.slice(0, -3);
      var last = base.charAt(base.length - 1);
      if (base.length <= 4 && /[bcdfghjklmnpqrstvwxz]/.test(last)) return base + "e";
      return base;
    }
    if (w.length > 3 && /ies$/.test(w)) return w.slice(0, -3) + "y";
    if (w.length > 3 && /s$/.test(w) && !/ss$/.test(w)) return w.slice(0, -1);
    return w;
  }

  function tokens(text) {
    return normalize(text).split(/[^a-z0-9]+/).filter(Boolean).map(stem);
  }

  function matches(haystack, q) {
    if (!q) return true;
    var text = normalize(haystack);
    if (text.indexOf(q) !== -1) return true;
    var words = tokens(text);
    var wanted = tokens(q).filter(function (token) {
      return token.length > 1 && !STOP_WORDS[token];
    });
    if (!wanted.length) return text.indexOf(q) !== -1;
    return wanted.every(function (needle) {
      return words.some(function (word) {
        return word === needle || word.indexOf(needle) === 0 || needle.indexOf(word) === 0;
      });
    });
  }

  function commandSearchText(cmd) {
    return [cmd.label || "", cmd.summary || ""].join(" ");
  }

  function ensure(catalog) {
    var locale = (document.documentElement && document.documentElement.lang) || "en";
    if (indexedCatalog === catalog && indexedLocale === locale) return index;
    indexedCatalog = catalog;
    indexedLocale = locale;
    index = {};
    (catalog || []).forEach(function (app) {
      var commands = (app.commands || []).filter(function (cmd) {
        return cmd && cmd.label && cmd.derived !== true;
      }).map(function (cmd) {
        return {
          raw: cmd,
          label: String(cmd.label || ""),
          labelNorm: normalize(cmd.label || ""),
          summary: String(cmd.summary || ""),
          text: normalize(commandSearchText(cmd)),
        };
      });
      var tasks = (TASK_SYNONYMS[app.id] || []).map(function (key) {
        return t(key, "");
      }).filter(Boolean).map(function (label) {
        return { label: label, text: normalize(label) };
      });
      index[app.id] = {
        title: normalize(app.title || ""),
        text: normalize([
          app.title || "", app.description || "",
          Array.isArray(app.keywords) ? app.keywords.join(" ") : (app.keywords || ""),
        ].join(" ")),
        commands: commands,
        tasks: tasks,
      };
    });
    return index;
  }

  function match(app, query) {
    if (!app) return null;
    var q = normalize(query);
    if (!q) return { rank: 0, command: null, task: null };
    var entry = index[app.id] || ensure(indexedCatalog || [])[app.id];
    if (!entry) return null;
    if (entry.title === q) return { rank: 0, command: null, task: null };
    var best = null;
    if (entry.title.indexOf(q) === 0) best = { rank: 1, command: null, task: null };
    else if (entry.title.indexOf(q) !== -1) best = { rank: 2, command: null, task: null };
    entry.commands.forEach(function (cmd) {
      var rank = -1;
      if (cmd.labelNorm === q) rank = 3;
      else if (cmd.labelNorm.indexOf(q) === 0) rank = 4;
      else if (matches(cmd.text, q)) rank = 5;
      if (rank !== -1 && (!best || rank < best.rank)) {
        best = { rank: rank, command: cmd.raw, task: null };
      }
    });
    entry.tasks.forEach(function (task) {
      if (matches(task.text, q) && (!best || 6 < best.rank)) {
        best = { rank: 6, command: null, task: task };
      }
    });
    if (!best && matches(entry.text, q)) best = { rank: 7, command: null, task: null };
    return best;
  }

  function filter(catalog, category, query) {
    var q = normalize(query);
    ensure(catalog);
    var list = [];
    (catalog || []).forEach(function (app) {
      if (category && category !== "all" && app.category !== category) return;
      var found = match(app, q);
      if (!found) return;
      list.push({ app: app, match: found });
    });
    if (q) {
      list.sort(function (a, b) {
        if (a.match.rank !== b.match.rank) return a.match.rank - b.match.rank;
        return 0;
      });
    }
    return list;
  }

  function renderMatch(app, found, verdict, blockerLabel) {
    if (!found || (!found.command && !found.task)) return "";
    var html = '<div class="store-match" data-store-match="' + (found.command ? "command" : "task") + '">';
    if (found.command) {
      var cmd = found.command;
      var navigation = cmd.navigation === true && !!cmd.deep_link && verdict && verdict.openable;
      html += '<div class="store-match-row"><span class="store-match-label">' +
        escape(t("store-match-action", "Matched action: {label}", { label: cmd.label || cmd.name || "" })) +
        "</span>";
      if (navigation) {
        html += '<button type="button" class="store-match-open" data-match-open="' +
          escape(app.id) + '">' + escape(t("store-match-open", "Open app")) + "</button>";
      }
      html += "</div>";
      if (cmd.summary) html += '<span class="store-match-summary">' + escape(cmd.summary) + "</span>";
    } else {
      html += '<div class="store-match-row"><span class="store-match-label">' +
        escape(t("store-match-task", "Matches: {label}", { label: found.task.label })) + "</span></div>";
    }
    if (app.requires) {
      var req = typeof app.requires === "string" ? app.requires :
        (app.requires.id || app.requires.component || "");
      if (req) {
        html += '<span class="store-match-requires">' +
          escape(t("store-detail-requires", "Requires: {name}", { name: req })) + "</span>";
      }
    }
    if (verdict && !verdict.openable) {
      html += '<span class="store-match-blocked">' + escape(blockerLabel ? blockerLabel(app, verdict) : "") + "</span>";
    } else if (!found.command || found.command.navigation !== true || !found.command.deep_link) {
      html += '<span class="store-match-next">' +
        escape(t("store-match-next", "Open this app to use this action.")) + "</span>";
    } else if (found.command && found.command.navigation === true && !found.command.deep_link) {
      html += '<span class="store-match-next">' +
        escape(t("store-match-next", "Open this app to use this action.")) + "</span>";
    }
    html += "</div>";
    return html;
  }

  function escape(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;")
      .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  window.GBStoreSearch = {
    ensure: ensure,
    match: match,
    filter: filter,
    renderMatch: renderMatch,
    normalize: normalize,
  };
})(window);
