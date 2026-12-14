"use strict";

/*
 * Deterministic ranking for the command palette (#3599).
 *
 * Kept apart from the overlay so the ordering rules are one small unit:
 *   1. exact label / exact title (or exact alias) beats every prefix;
 *   2. prefix beats word-start, word-start beats substring, and a loose
 *      subsequence match loses to all of them;
 *   3. a tie prefers the focused app's action, then the stable group order
 *      action → application → help, then localized title order, then the
 *      command name/id, so two identically titled rows never swap places.
 *
 * Rows stay grouped: after ranking, each group is emitted as one contiguous
 * block. The block that owns the best-ranked row comes first, so an exact
 * result is never pushed past the page limit by broad matches in another
 * group (a query with no exact row keeps action → application → help).
 *
 * The caller passes only already-authorized entries; nothing here widens the
 * catalog.
 */
(function (window) {
  if (window.GBPaletteRank) return;

  var GROUP_ORDER = { action: 0, application: 1, help: 2 };

  function fold(s) {
    var text = String(s == null ? "" : s).toLowerCase();
    if (typeof text.normalize === "function") {
      text = text.normalize("NFD").replace(/[\u0300-\u036f]/g, "");
    }
    return text.replace(/\s+/g, " ").trim();
  }

  function locale() {
    if (document.documentElement && document.documentElement.lang) return document.documentElement.lang;
    if (typeof navigator !== "undefined" && navigator.language) return navigator.language;
    return "en";
  }

  function compareText(a, b) {
    try {
      return String(a).localeCompare(String(b), locale(), { sensitivity: "base" });
    } catch (e) {
      return String(a).localeCompare(String(b));
    }
  }

  /** Score one candidate text against the folded needle. 0 means "no match". */
  function scoreText(text, needle) {
    if (!needle) return 1;
    var hay = fold(text);
    if (!hay) return 0;
    if (hay === needle) return 1000;
    if (hay.indexOf(needle + " ") === 0 || hay.indexOf(needle + ".") === 0) return 760;
    if (hay.indexOf(needle) === 0) return 700;
    var words = hay.split(/[\s._/()-]+/);
    for (var i = 0; i < words.length; i++) {
      if (words[i] === needle) return 640;
      if (words[i].indexOf(needle) === 0) return 560;
    }
    if (hay.indexOf(needle) !== -1) return 380;
    var at = 0;
    for (var c = 0; c < needle.length; c++) {
      at = hay.indexOf(needle.charAt(c), at);
      if (at === -1) return 0;
      at += 1;
    }
    return 120;
  }

  function bestScore(candidates, needle) {
    var best = 0;
    candidates.forEach(function (text) {
      var value = scoreText(text, needle);
      if (value > best) best = value;
    });
    return best;
  }

  function commandAliases(command) {
    var names = [];
    if (command.name) names.push(String(command.name).split(".").pop());
    if (Array.isArray(command.aliases)) command.aliases.forEach(function (a) { names.push(a); });
    if (typeof command.alias === "string") names.push(command.alias);
    return names;
  }

  /**
   * Required (non-optional) deep-link placeholders, in declaration order.
   * Optional {key?} placeholders are skipped, so they never prompt.
   */
  function commandNeeds(command) {
    if (!command.deep_link) return [];
    return (command.deep_link.match(/\{([^}]+)\}/g) || [])
      .map(function (p) { return p.slice(1, -1).trim(); })
      .filter(function (p) { return p.charAt(p.length - 1) !== "?"; });
  }

  function compareOrder(a, b) {
    return a < b ? -1 : (a > b ? 1 : 0);
  }

  /** Score and tie-break comparison for two candidate rows. */
  function compareRows(a, b) {
    if (b.score !== a.score) return b.score - a.score;
    if (a.exact !== b.exact) return a.exact ? -1 : 1;
    if (a.focused !== b.focused) return a.focused ? -1 : 1;
    var group = GROUP_ORDER[a.group] - GROUP_ORDER[b.group];
    if (group !== 0) return group;
    var byTitle = compareText(a.title, b.title);
    if (byTitle !== 0) return byTitle;
    return compareOrder(a.order, b.order);
  }

  /**
   * Keep one contiguous block per group, ordered by that group's best row.
   * Broad matches in a high-volume group can therefore never displace the
   * group that holds the exact result.
   */
  function orderRows(rows) {
    var ranked = rows.slice().sort(compareRows);
    var groupRank = {};
    var nextRank = 0;
    ranked.forEach(function (row) {
      if (!Object.prototype.hasOwnProperty.call(groupRank, row.group)) {
        groupRank[row.group] = nextRank;
        nextRank += 1;
      }
    });
    rows.sort(function (a, b) {
      var group = groupRank[a.group] - groupRank[b.group];
      if (group !== 0) return group;
      return compareRows(a, b);
    });
    return rows;
  }

  /**
   * options = { query, apps, catalog, tours:[{id,title,appTitle,summary}],
   *             focused, appFilter }
   * Returns every matching row, grouped and sorted. Slicing is the caller's
   * decision so the palette can offer the rest of the list on demand.
   */
  function rank(options) {
    var opts = options || {};
    var needle = fold(opts.query || "");
    var focused = String(opts.focused || "");
    var catalog = opts.catalog || [];
    var cmdByApp = {};
    catalog.forEach(function (a) { cmdByApp[a.id] = a.commands || []; });

    var rows = [];
    (opts.apps || []).forEach(function (app) {
      if (opts.appFilter && app.id !== opts.appFilter) return;
      var title = app.title || app.id;
      // Curated keywords are aliases (same class as a label); the prose
      // description is a broad match and ranks below either.
      var appScore = bestScore([title, app.id].concat(app.aliases || [], [app.keywords || ""]), needle);
      var appBroad = bestScore([app.description || ""], needle);
      var score = Math.max(appScore, appBroad > 0 ? appBroad - 100 : 0);
      if (!needle) score = 1;
      if (score > 0) {
        rows.push({
          type: "app",
          group: "application",
          appId: app.id,
          title: title,
          appTitle: title,
          app: app,
          score: score,
          exact: appScore === 1000,
          focused: app.id === focused,
          order: title + "\u0000" + app.id,
          needs: [],
        });
      }

      (cmdByApp[app.id] || []).forEach(function (command) {
        var label = command.label || command.name || "";
        var labelScore = bestScore([label], needle);
        var aliasScore = bestScore(commandAliases(command), needle);
        var summaryScore = bestScore([command.summary || ""], needle);
        var value = Math.max(labelScore, aliasScore, summaryScore > 0 ? summaryScore - 100 : 0);
        if (!needle) value = 1;
        if (value <= 0) return;
        var help = command.category === "help" || command.kind === "help";
        rows.push({
          type: "command",
          group: help ? "help" : "action",
          appId: app.id,
          appTitle: title,
          command: command,
          title: label,
          summary: command.summary,
          deepLink: command.deep_link || null,
          score: value,
          exact: labelScore === 1000 || aliasScore === 1000,
          focused: app.id === focused,
          order: label + "\u0000" + String(command.name || "") + "\u0000" + app.id,
          destination: title + (command.name ? " · " + command.name : ""),
          needs: commandNeeds(command),
        });
      });
    });

    (opts.tours || []).forEach(function (tour) {
      if (opts.appFilter && tour.id !== opts.appFilter) return;
      var title = tour.title || tour.id;
      var score = bestScore([title, tour.id], needle);
      if (!needle) score = 1;
      if (score <= 0) return;
      rows.push({
        type: "tour",
        group: "help",
        appId: tour.id,
        appTitle: tour.appTitle || tour.id,
        title: title,
        summary: tour.summary || "",
        score: score,
        exact: bestScore([title], needle) === 1000,
        focused: tour.id === focused,
        order: title + "\u0000" + tour.id + "\u0000" + (tour.action || "start"),
        destination: tour.appTitle || tour.id,
        needs: [],
        tourAction: tour.action || "start",
        tourDisabled: !!tour.disabled,
        disabled: !!tour.disabled,
      });
    });

    return orderRows(rows);
  }

  window.GBPaletteRank = {
    rank: rank,
    fold: fold,
    compareText: compareText,
    scoreText: scoreText,
    compareRows: compareRows,
    commandNeeds: commandNeeds,
    GROUP_ORDER: GROUP_ORDER,
  };
})(window);
