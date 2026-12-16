"use strict";

/*
 * #3785 — navigation intent for command-palette rows.
 *
 * A reviewed navigation row opens its target app with the chosen record. A
 * template on a write verb describes a destination but is not intent, and a
 * template naming another app than the row's own is not trusted. `of()` returns
 * the target app id, "" for intent with an invalid target, or null for no
 * intent. `run()` asks for each required value once and never drafts Chat;
 * cancel or a blank required value is a no-op.
 */
(function (window) {
  if (window.GBPaletteNav) return;

  function of(row) {
    var command = row && row.command;
    if (!command || command.navigation === false) return null;
    var template = typeof command.deep_link === "string" ? command.deep_link : "";
    if (command.navigation !== true && !template && !(row && row.deepLink)) return null;
    var declared = /^app:\/\/([^/?#]+)/i.exec(template);
    var target = declared ? declared[1] : row.appId;
    return target === row.appId ? target : "";
  }

  function run(row, tr) {
    var target = of(row);
    if (target === null) return false;
    if (!target) return true;
    var translate = typeof tr === "function" ? tr : function (key, fallback) { return fallback; };
    var rank = window.GBPaletteRank;
    var required = (rank ? rank.commandNeeds(row.command) : row.needs) || [];
    var params = {};
    (function askNext(index) {
      if (index >= required.length) { window.openDeepLink(target, params); return; }
      var key = required[index];
      GBModal.prompt(translate("palette-value-prompt", "{name}: {summary} — value for {key}:", {
        name: row.command.name || "", summary: row.summary || "", key: key,
      }), function (value) {
        // Cancel and an empty required value leave the user in place.
        if (value == null || String(value).trim() === "") return;
        params[key] = String(value).trim();
        askNext(index + 1);
      });
    })(0);
    return true;
  }

  window.GBPaletteNav = { of: of, run: run };
})(window);
