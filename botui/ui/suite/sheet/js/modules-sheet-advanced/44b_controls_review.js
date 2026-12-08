"use strict";

// Effective policy review (#3197) — read-only.
//
// Lists what the server will actually enforce for this workbook and who changed
// it, from `GET /api/sheet/policy`. It replaces the old "local preview" banner:
// nothing here is editable, so a reviewer cannot confuse what the browser shows
// with what the handlers check.

(function () {
  var C = window.SheetControls;

  var LEVEL_KEYS = {
    public: ["sheet-ctrl-class-public", "Public"],
    internal: ["sheet-ctrl-class-internal", "Internal"],
    confidential: ["sheet-ctrl-class-confidential", "Confidential"],
    restricted: ["sheet-ctrl-class-restricted", "Restricted"],
  };

  var EXPORT_KEYS = {
    allow: ["sheet-ctrl-class-policy-allow", "Allow export"],
    deny: ["sheet-ctrl-class-policy-deny", "Deny export"],
    approve: ["sheet-ctrl-class-policy-approve", "Require approval"],
  };

  function label(map, key) {
    var entry = map[key] || ["", String(key)];
    return C.t(entry[0], entry[1]);
  }

  function levelText(state) {
    return label(LEVEL_KEYS, state.classification.level);
  }

  function exportText(state) {
    return label(EXPORT_KEYS, state.classification.exportPolicy);
  }

  function watermarkText(state) {
    if (!state.watermark.required) {
      return C.t("sheet-ctrl-review-watermark-off", "Not required");
    }
    return state.watermark.text;
  }

  function externalText(state) {
    return state.externalShare === "deny"
      ? C.t("sheet-ctrl-review-external-deny", "Denied")
      : C.t("sheet-ctrl-review-external-allow", "Allowed");
  }

  function protectionText(state) {
    var protection = state.protection;
    if (!protection.locked) {
      return C.t("sheet-ctrl-review-protection-open", "Not locked");
    }
    return C.t("sheet-ctrl-review-protection-locked", "Locked on {scope} {target}", {
      scope: protection.scope,
      target: protection.target || C.t("sheet-ctrl-review-all-cells", "all cells"),
    });
  }

  function yesNo(value) {
    return value
      ? C.t("sheet-ctrl-review-on", "On")
      : C.t("sheet-ctrl-review-off", "Off");
  }

  // Range-to-role rules (#3303) are enforced on writes, so the effective policy
  // must name them: a reviewer has to see that a range is restricted.
  function rangeAccessText(state) {
    var rules = Array.isArray(state.acl) ? state.acl : [];
    if (!rules.length) return C.t("sheet-ctrl-review-range-none", "No range rules");
    return C.t("sheet-ctrl-review-range-count", "{count} range rule(s)", {
      count: String(rules.length),
    });
  }

  // The rows the review surface shows. Pure: the harness asserts the contract
  // without a DOM.
  function summary(state) {
    return [
      { key: "sheet-ctrl-review-classification", value: levelText(state) },
      { key: "sheet-ctrl-review-export", value: exportText(state) },
      { key: "sheet-ctrl-review-watermark", value: watermarkText(state) },
      { key: "sheet-ctrl-review-external", value: externalText(state) },
      { key: "sheet-ctrl-review-retention", value: String(state.audit.retentionDays) },
      { key: "sheet-ctrl-review-on-export", value: yesNo(state.audit.onExport) },
      { key: "sheet-ctrl-review-protection", value: protectionText(state) },
      { key: "sheet-ctrl-review-range-access", value: rangeAccessText(state) },
    ];
  }

  function updatedText(meta) {
    if (!meta || !meta.updatedAt) {
      return C.t("sheet-ctrl-review-never", "No policy change recorded yet.");
    }
    var when = String(meta.updatedAt);
    var parsed = Date.parse(when);
    if (Number.isFinite(parsed)) when = new Date(parsed).toISOString().slice(0, 16).replace("T", " ");
    return C.t("sheet-ctrl-review-updated", "Updated {when} by {who}", {
      when: when,
      who: meta.updatedBy || C.t("sheet-ctrl-review-unknown", "unknown"),
    });
  }

  function render(container, ctx) {
    var doc = container.ownerDocument || document;
    function make(tag, className, text) {
      var node = doc.createElement(tag);
      if (className) node.className = className;
      if (text != null) node.textContent = text;
      return node;
    }
    var meta = C.provenance ? C.provenance() : { loaded: false, canEdit: false, history: [] };
    var state = C.state();
    var grid = make("div", "ss-ctrl-form");

    var badge = make("p", "ss-ctrl-review-badge", C.t("sheet-ctrl-review-enforcement",
      "Enforced by the server"));
    badge.setAttribute("data-i18n", "sheet-ctrl-review-enforcement");
    badge.id = "ss-ctrl-review-enforcement";
    grid.appendChild(badge);

    if (meta.loaded === false) {
      var loading = make("p", "ss-ctrl-scope-note", C.t("sheet-ctrl-review-loading",
        "Loading the policy from the server..."));
      loading.setAttribute("data-i18n", "sheet-ctrl-review-loading");
      loading.setAttribute("role", "status");
      loading.setAttribute("aria-live", "polite");
      grid.appendChild(loading);
    }

    var list = make("dl", "ss-ctrl-review-list");
    summary(state).forEach(function (row) {
      var term = make("dt", "ss-ctrl-label", C.t(row.key, row.key));
      term.setAttribute("data-i18n", row.key);
      var value = make("dd", "ss-ctrl-review-value", row.value);
      value.setAttribute("data-review", row.key);
      list.appendChild(term);
      list.appendChild(value);
    });
    grid.appendChild(list);

    var who = make("p", "ss-ctrl-review-owner", updatedText(meta));
    who.id = "ss-ctrl-review-owner";
    grid.appendChild(who);

    var historyTitle = make("h3", "ss-ctrl-review-history-title", C.t("sheet-ctrl-review-history",
      "Change history"));
    historyTitle.setAttribute("data-i18n", "sheet-ctrl-review-history");
    grid.appendChild(historyTitle);

    var history = make("ul", "ss-ctrl-list");
    history.id = "ss-ctrl-review-history";
    var entries = Array.isArray(meta.history) ? meta.history : [];
    if (!entries.length) {
      var empty = make("li", "ss-ctrl-empty", C.t("sheet-ctrl-review-never",
        "No policy change recorded yet."));
      empty.setAttribute("data-i18n", "sheet-ctrl-review-never");
      history.appendChild(empty);
    } else {
      entries.slice().reverse().forEach(function (entry) {
        var item = make("li", "ss-ctrl-list-item");
        var when = entry && entry.at ? String(entry.at).slice(0, 16).replace("T", " ") : "";
        item.textContent = [when, entry && entry.by, entry && entry.summary]
          .filter(function (part) { return Boolean(part); })
          .join(" | ");
        history.appendChild(item);
      });
    }
    grid.appendChild(history);

    var note = make("p", "ss-ctrl-scope-note", C.t("sheet-ctrl-review-readonly",
      "Read-only review. Only the workbook owner can change the policy."));
    note.setAttribute("data-i18n", "sheet-ctrl-review-readonly");
    grid.appendChild(note);

    if (!meta.canEdit) {
      var denied = make("p", "ss-ctrl-scope-note", C.t("sheet-ctrl-review-not-owner",
        "Your account can read this policy but not change it."));
      denied.setAttribute("data-i18n", "sheet-ctrl-review-not-owner");
      denied.id = "ss-ctrl-review-not-owner";
      grid.appendChild(denied);
    }
    if (meta.errorCode) {
      var failed = make("p", "ss-ctrl-status-error", C.t("sheet-ctrl-review-error",
        "The policy could not be loaded: {code}", { code: meta.errorCode }));
      grid.appendChild(failed);
    }

    container.appendChild(grid);
    if (meta.loaded === false && ctx && typeof ctx.setStatus === "function") {
      ctx.setStatus(C.t("sheet-ctrl-review-loading", "Loading the policy from the server..."), false);
    }
  }

  window.SheetControlsReview = {
    summary: summary,
    updatedText: updatedText,
    levelText: levelText,
    exportText: exportText,
    watermarkText: watermarkText,
    externalText: externalText,
    protectionText: protectionText,
    render: render,
  };
})();
