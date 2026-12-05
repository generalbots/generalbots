"use strict";

// Classification, watermark and external sharing (#3197).
//
// These three rules are stored with the workbook and enforced by the server:
// the export policy gates `/api/sheet/export`, the watermark is stamped into the
// download, and `externalShare: "deny"` refuses a grant addressed by e-mail
// only. The form writes the policy; it never decides the outcome.

(function () {
  var C = window.SheetControls;

  var LEVELS = [
    { key: "public", label: "sheet-ctrl-class-public", fallback: "Public" },
    { key: "internal", label: "sheet-ctrl-class-internal", fallback: "Internal" },
    { key: "confidential", label: "sheet-ctrl-class-confidential", fallback: "Confidential" },
    { key: "restricted", label: "sheet-ctrl-class-restricted", fallback: "Restricted" },
  ];

  var POLICIES = [
    { key: "allow", label: "sheet-ctrl-class-policy-allow", fallback: "Allow export" },
    { key: "deny", label: "sheet-ctrl-class-policy-deny", fallback: "Deny export" },
    { key: "approve", label: "sheet-ctrl-class-policy-approve", fallback: "Require approval" },
  ];

  function labelOf(list, key) {
    var found = list.filter(function (item) { return item.key === key; })[0];
    return found ? C.t(found.label, found.fallback) : String(key);
  }

  function levelLabel() { return labelOf(LEVELS, C.state().classification.level); }

  function bannerText() {
    return C.t("sheet-ctrl-class-banner", "Classification: {level}", { level: levelLabel() });
  }

  function watermarkText() {
    var state = C.state();
    if (state.watermark.required && String(state.watermark.text || "").trim()) {
      return state.watermark.text;
    }
    return C.t("sheet-ctrl-class-watermark-none", "{level} - no watermark required", {
      level: levelLabel(),
    });
  }

  function exportStatusKey() {
    var policy = C.state().classification.exportPolicy;
    if (policy === "deny") return "sheet-ctrl-class-export-denied";
    if (policy === "approve") return "sheet-ctrl-class-export-approval";
    return "sheet-ctrl-class-export-allowed";
  }

  function exportStatusText() {
    var key = exportStatusKey();
    var fallbacks = {
      "sheet-ctrl-class-export-allowed": "Export is allowed by the workbook policy.",
      "sheet-ctrl-class-export-denied": "Export is denied by the workbook policy.",
      "sheet-ctrl-class-export-approval": "The workbook policy requires approval before export.",
    };
    return C.t(key, fallbacks[key]);
  }

  // A hint for the button state; the server is the authority and answers 403/422
  // with a code when the policy refuses.
  function canExport() {
    return C.state().classification.exportPolicy === "allow";
  }

  function writable() {
    return typeof C.canEdit === "function" ? C.canEdit() : true;
  }

  function setExternalDomains(value) {
    var domains = String(value || "").split(/[;,]/).map(function (item) {
      return item.trim().replace(/^@/, "").toLowerCase();
    }).filter(function (item) { return item.length > 1; });
    C.mutate(function (state) { state.internalDomains = domains; });
    return domains;
  }

  function set(level, policy) {
    var validLevel = LEVELS.filter(function (item) { return item.key === level; })[0];
    var validPolicy = POLICIES.filter(function (item) { return item.key === policy; })[0];
    if (!validLevel || !validPolicy) return false;
    C.mutate(function (state) {
      state.classification.level = level;
      state.classification.exportPolicy = policy;
    });
    paintBanner();
    return true;
  }

  function setWatermark(required, text) {
    var clean = String(text == null ? "" : text).trim();
    if (required && !clean) return false;
    C.mutate(function (state) {
      state.watermark.required = Boolean(required);
      state.watermark.text = clean;
    });
    return true;
  }

  function setExternalShare(mode) {
    if (mode !== "allow" && mode !== "deny") return false;
    C.mutate(function (state) { state.externalShare = mode; });
    return true;
  }

  function paintBanner() {
    var host = document.getElementById("sheet-content") || document.body;
    if (!host) return null;
    var banner = document.getElementById("ss-ctrl-class-banner");
    if (!banner) {
      banner = C.element("div", "ss-ctrl-class-banner");
      banner.id = "ss-ctrl-class-banner";
      banner.setAttribute("role", "status");
      banner.setAttribute("aria-live", "polite");
      if (host.insertBefore) host.insertBefore(banner, host.firstChild);
      else host.appendChild(banner);
    }
    var level = C.state().classification.level;
    banner.textContent = bannerText();
    banner.setAttribute("data-level", level);
    return banner;
  }

  function render(container, ctx) {
    var doc = container.ownerDocument || document;
    function make(tag, className, text) {
      var node = doc.createElement(tag);
      if (className) node.className = className;
      if (text != null) node.textContent = text;
      return node;
    }
    var state = C.state();
    var editable = writable();
    var grid = make("div", "ss-ctrl-form");

    function row(labelKey, labelFallback, control) {
      var wrap = make("div", "ss-ctrl-row");
      var label = make("label", "ss-ctrl-label", C.t(labelKey, labelFallback));
      label.setAttribute("data-i18n", labelKey);
      wrap.appendChild(label);
      wrap.appendChild(control);
      grid.appendChild(wrap);
      return control;
    }

    var level = make("select", "ss-ctrl-input");
    level.id = "ss-ctrl-class-level";
    LEVELS.forEach(function (item) {
      var option = make("option", "", C.t(item.label, item.fallback));
      option.value = item.key;
      option.setAttribute("data-i18n", item.label);
      if (state.classification.level === item.key) option.selected = true;
      level.appendChild(option);
    });
    level.disabled = !editable;
    row("sheet-ctrl-class-level", "Classification label", level);

    var policy = make("select", "ss-ctrl-input");
    policy.id = "ss-ctrl-class-policy";
    POLICIES.forEach(function (item) {
      var option = make("option", "", C.t(item.label, item.fallback));
      option.value = item.key;
      option.setAttribute("data-i18n", item.label);
      if (state.classification.exportPolicy === item.key) option.selected = true;
      policy.appendChild(option);
    });
    policy.disabled = !editable;
    row("sheet-ctrl-class-policy", "Export policy", policy);

    var watermarkRow = make("label", "ss-ctrl-check");
    var watermarkToggle = make("input");
    watermarkToggle.type = "checkbox";
    watermarkToggle.id = "ss-ctrl-class-watermark-required";
    watermarkToggle.checked = Boolean(state.watermark.required);
    watermarkToggle.disabled = !editable;
    watermarkToggle.setAttribute("aria-label", C.t("sheet-ctrl-class-watermark-required",
      "Require watermark"));
    watermarkToggle.setAttribute("data-i18n-aria-label", "sheet-ctrl-class-watermark-required");
    watermarkRow.appendChild(watermarkToggle);
    var watermarkLabel = make("span", "", C.t("sheet-ctrl-class-watermark-required",
      "Require watermark"));
    watermarkLabel.setAttribute("data-i18n", "sheet-ctrl-class-watermark-required");
    watermarkRow.appendChild(watermarkLabel);
    grid.appendChild(watermarkRow);

    var watermarkInput = make("input", "ss-ctrl-input");
    watermarkInput.type = "text";
    watermarkInput.id = "ss-ctrl-class-watermark-text";
    watermarkInput.value = state.watermark.text || "";
    watermarkInput.disabled = !editable;
    watermarkInput.placeholder = C.t("sheet-ctrl-class-watermark-text-input", "Watermark text");
    watermarkInput.setAttribute("data-i18n-placeholder", "sheet-ctrl-class-watermark-text-input");
    row("sheet-ctrl-class-watermark-text-input", "Watermark text", watermarkInput);

    var watermark = make("div", "ss-ctrl-watermark", watermarkText());
    watermark.id = "ss-ctrl-watermark";
    grid.appendChild(watermark);

    var share = make("select", "ss-ctrl-input");
    share.id = "ss-ctrl-class-external-share";
    [
      ["allow", "sheet-ctrl-class-external-allow", "Allow external sharing"],
      ["deny", "sheet-ctrl-class-external-deny", "Deny external sharing"],
    ].forEach(function (option) {
      var node = make("option", "", C.t(option[1], option[2]));
      node.value = option[0];
      node.setAttribute("data-i18n", option[1]);
      if (state.externalShare === option[0]) node.selected = true;
      share.appendChild(node);
    });
    share.disabled = !editable;
    row("sheet-ctrl-class-external", "External sharing", share);

    var domains = make("input", "ss-ctrl-input");
    domains.type = "text";
    domains.id = "ss-ctrl-class-domains";
    domains.value = (state.internalDomains || []).join(", ");
    domains.disabled = !editable;
    domains.placeholder = C.t("sheet-ctrl-class-domains-hint",
      "Comma-separated domains treated as internal");
    domains.setAttribute("data-i18n-placeholder", "sheet-ctrl-class-domains-hint");
    row("sheet-ctrl-class-domains", "Internal domains", domains);

    var exportButton = make("button", "ss-ctrl-button", C.t("sheet-ctrl-class-export",
      "Export preview"));
    exportButton.type = "button";
    exportButton.id = "ss-ctrl-class-export";
    exportButton.setAttribute("data-i18n", "sheet-ctrl-class-export");
    exportButton.disabled = !canExport();
    grid.appendChild(exportButton);

    if (!editable) {
      var readonly = make("p", "ss-ctrl-scope-note", C.t("sheet-ctrl-review-not-owner",
        "Your account can read this policy but not change it."));
      readonly.setAttribute("data-i18n", "sheet-ctrl-review-not-owner");
      grid.appendChild(readonly);
    }
    container.appendChild(grid);

    function reported(result, okKey, okFallback) {
      if (result && result.ok) return ctx.setStatus(C.t(okKey, okFallback), false);
      var code = (result && result.code) || (result && result.offline ? "offline" : "");
      return ctx.setStatus(C.t("sheet-ctrl-save-failed",
        "The policy was not saved: {code}", { code: code || "error" }), true);
    }

    function refresh() {
      watermark.textContent = watermarkText();
      exportButton.disabled = !canExport();
      paintBanner();
    }
    level.addEventListener("change", function () {
      set(level.value, policy.value);
      refresh();
      ctx.setStatus(C.t("sheet-ctrl-class-saved", "Policy saved by the server."), false);
    });
    policy.addEventListener("change", function () {
      set(level.value, policy.value);
      refresh();
      ctx.setStatus(exportStatusText(), false);
    });
    watermarkToggle.addEventListener("change", function () {
      if (!watermarkToggle.checked) {
        setWatermark(false, watermarkInput.value);
        refresh();
        ctx.setStatus(C.t("sheet-ctrl-class-saved", "Policy saved by the server."), false);
        return;
      }
      if (!setWatermark(true, watermarkInput.value)) {
        ctx.setStatus(C.t("sheet-ctrl-class-watermark-text-required",
          "Enter the watermark text first."), true);
        watermarkToggle.checked = false;
        return;
      }
      refresh();
      ctx.setStatus(C.t("sheet-ctrl-class-saved", "Policy saved by the server."), false);
    });
    watermarkInput.addEventListener("change", function () {
      if (!watermarkToggle.checked) return;
      if (!setWatermark(true, watermarkInput.value)) {
        ctx.setStatus(C.t("sheet-ctrl-class-watermark-text-required",
          "Enter the watermark text first."), true);
        return;
      }
      refresh();
      ctx.setStatus(C.t("sheet-ctrl-class-saved", "Policy saved by the server."), false);
    });
    share.addEventListener("change", function () {
      setExternalShare(share.value);
      ctx.setStatus(C.t("sheet-ctrl-class-saved", "Policy saved by the server."), false);
    });
    domains.addEventListener("change", function () {
      setExternalDomains(domains.value);
      ctx.setStatus(C.t("sheet-ctrl-class-saved", "Policy saved by the server."), false);
    });
    exportButton.addEventListener("click", function () {
      if (!canExport()) return;
      if (window.SheetControlsAudit && window.SheetControlsAudit.recordEvent) {
        window.SheetControlsAudit.recordEvent("export", "sheet-ctrl-class-export", function (result) {
          reported(result, "sheet-ctrl-class-saved", "Policy saved by the server.");
        });
      }
      ctx.setStatus(exportStatusText(), false);
    });
    refresh();
  }

  window.SheetControlsClassification = {
    LEVELS: LEVELS,
    POLICIES: POLICIES,
    levelLabel: levelLabel,
    bannerText: bannerText,
    watermarkText: watermarkText,
    exportStatusKey: exportStatusKey,
    canExport: canExport,
    writable: writable,
    set: set,
    setWatermark: setWatermark,
    setExternalShare: setExternalShare,
    setExternalDomains: setExternalDomains,
    paintBanner: paintBanner,
    render: render,
  };
})();
