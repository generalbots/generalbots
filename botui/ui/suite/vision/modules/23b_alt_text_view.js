/* #4060 — the alt-text review view: editable draft, language/style controls,
 * comparison block and the copy action. The controller and its rules live in
 * 23_alt_text.js; this module only renders and binds them.
 */
(function (global) {
  "use strict";

  var core = global.GBVisionAltText;
  if (!core) return;
  var STYLES = core.STYLES;
  var LANGUAGES = core.LANGUAGES;

  function t(key, fallback, params) {
    var text;
    try {
      text = global.gbT ? global.gbT(key, fallback, params) : fallback;
    } catch (error) {
      text = fallback;
    }
    if (text == null || text === "") text = fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  function esc(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function statusText(snapshot) {
    switch (snapshot.status) {
      case "loading":
        return t("vision-alt-suggesting", "Writing a draft…");
      case "ready":
        return snapshot.backend
          ? t("vision-alt-backend", "Draft by {engine}", { engine: snapshot.backend }) + " · " +
            t("vision-alt-editable", "Review and edit it before copying.")
          : t("vision-alt-editable", "Review and edit it before copying.");
      case "compare":
        return t("vision-alt-compare", "A new draft arrived. Compare it with your text before replacing it.");
      case "failed":
        return t("vision-alt-failed", "The draft could not be written. Your text was kept.") + " " +
          t("vision-alt-manual", "Write the alternative text yourself; nothing will be published.");
      case "stale":
        return t("vision-alt-source-changed", "The image changed while a draft was pending; the old draft was discarded.");
      case "language-unavailable":
        return t("vision-alt-unsupported-language", "Choose English: the caption service cannot write in that language yet.");
      case "decorative":
        return t("vision-alt-decorative-hint", "A decorative image needs no description; copying it copies an empty value on purpose.");
      case "decorative-copied":
        return t("vision-alt-decorative-copied", "Empty alternative text copied");
      case "copied":
        return t("vision-alt-copied", "Alternative text copied");
      case "empty-copy":
        return t("vision-alt-empty-copy", "Write some text first.");
      case "manual":
        return t("vision-alt-manual", "Write the alternative text yourself; nothing will be published.");
      default:
        return "";
    }
  }

  function render(controller) {
    var snapshot = controller.snapshot();
    var languageOptions = LANGUAGES.map(function (entry) {
      return '<option value="' + esc(entry.code) + '"' +
        (entry.code === snapshot.language ? " selected" : "") +
        (entry.supported ? "" : " disabled") + ">" +
        esc(t(entry.key, entry.fallback)) + "</option>";
    }).join("");
    var styleOptions = Object.keys(STYLES).map(function (code) {
      return '<option value="' + esc(code) + '"' +
        (code === snapshot.style ? " selected" : "") + ">" +
        esc(t(STYLES[code].key, STYLES[code].fallback)) + "</option>";
    }).join("");
    return '<section class="vision-description" aria-labelledby="visionAltHeading">' +
      '<div class="vision-alt-head"><h4 id="visionAltHeading" class="evidence-heading">' +
      esc(t("vision-alt-heading", "Alternative text")) + "</h4>" +
      '<p class="vision-alt-purpose">' +
      esc(t("vision-alt-purpose", "Turn this photo into a short text a reader can hear; review and edit it before copying.")) +
      "</p></div>" +
      '<p id="visionAltHint" class="vision-alt-guidance">' +
      esc(t("vision-alt-guidance", "Name what matters and avoid repeating nearby caption text. Do not claim brands, prices or conditions you cannot see.")) +
      "</p>" +
      '<div class="vision-alt-controls">' +
      '<label class="vision-alt-field"><span>' + esc(t("vision-alt-style-label", "Length")) + "</span>" +
      '<select data-alt-style>' + styleOptions + "</select></label>" +
      '<label class="vision-alt-field"><span>' + esc(t("vision-alt-language-label", "Language")) + "</span>" +
      '<select data-alt-language>' + languageOptions + "</select></label>" +
      '<label class="vision-alt-decorative"><input type="checkbox" id="visionAltDecorative"' +
      (snapshot.decorative ? " checked" : "") + "> " +
      esc(t("vision-alt-decorative", "This image is decorative")) + "</label></div>" +
      '<p class="vision-alt-guidance" id="visionAltLanguageNote">' +
      esc(t("vision-alt-language-note", "Only English is available for drafts; the caption service cannot write other languages yet.")) +
      "</p>" +
      '<textarea id="visionAltText" class="vision-alt-text" rows="7" spellcheck="true"' +
      ' aria-describedby="visionAltHint" placeholder="' +
      esc(t("vision-alt-placeholder", "Write or edit the alternative text here.")) + '">' +
      esc(snapshot.text) + "</textarea>" +
      '<div class="vision-alt-actions">' +
      '<button type="button" class="btn btn-sm" data-alt-suggest>' +
      esc(t("vision-alt-suggest", "Suggest draft")) + "</button>" +
      '<button type="button" class="btn btn-sm btn-primary" data-alt-copy>' +
      esc(t("vision-alt-copy", "Copy alternative text")) + "</button></div>" +
      '<div class="vision-alt-compare" id="visionAltCompare"' + (snapshot.status === "compare" ? "" : " hidden") + ">" +
      '<p class="vision-alt-guidance">' + esc(t("vision-alt-compare-preview", "Draft to compare:")) + " " +
      esc(snapshot.pending) + "</p>" +
      '<div class="vision-alt-actions">' +
      '<button type="button" class="btn btn-sm" data-alt-use>' +
      esc(t("vision-alt-use-suggestion", "Use the draft")) + "</button>" +
      '<button type="button" class="btn btn-sm" data-alt-keep>' +
      esc(t("vision-alt-keep-mine", "Keep mine")) + "</button></div></div>" +
      '<p class="vision-alt-status" id="visionAltStatus" role="status" aria-live="polite">' +
      esc(statusText(snapshot)) + "</p></section>";
  }

  function bind(root, controller, hooks) {
    var cb = hooks || {};
    var area = root && root.querySelector("#visionAltText");
    var status = root && root.querySelector("#visionAltStatus");
    if (!area || !status) return null;

    function paint() {
      var snapshot = controller.snapshot();
      status.textContent = statusText(snapshot);
      var copyButton = root.querySelector("[data-alt-copy]");
      if (copyButton) copyButton.disabled = !snapshot.decorative && !String(snapshot.text).trim();
      var suggestButton = root.querySelector("[data-alt-suggest]");
      if (suggestButton) suggestButton.disabled = snapshot.status === "loading" || snapshot.decorative;
      var compare = root.querySelector("#visionAltCompare");
      if (compare) compare.hidden = snapshot.status !== "compare";
      if (cb.onStatus) cb.onStatus(snapshot);
    }

    function notify(message, type) {
      if (typeof cb.notify === "function") cb.notify(message, type);
    }

    area.addEventListener("input", function () {
      controller.setText(area.value);
      paint();
    });
    root.querySelectorAll("[data-alt-style]").forEach(function (select) {
      select.addEventListener("change", function () {
        controller.setStyle(select.value);
        paint();
      });
    });
    root.querySelectorAll("[data-alt-language]").forEach(function (select) {
      select.addEventListener("change", function () {
        controller.setLanguage(select.value);
        paint();
      });
    });
    var decorative = root.querySelector("#visionAltDecorative");
    if (decorative) decorative.addEventListener("change", function () {
      controller.setDecorative(decorative.checked);
      paint();
    });
    var suggestButton = root.querySelector("[data-alt-suggest]");
    if (suggestButton) suggestButton.addEventListener("click", function () {
      suggestButton.disabled = true;
      controller.suggest().then(function (snapshot) {
        // A comparison keeps the textarea untouched; only an applied draft
        // replaces it, and only when the reviewer's file is still selected.
        if (snapshot.status === "ready") area.value = snapshot.text;
        paint();
      });
    });
    var useButton = root.querySelector("[data-alt-use]");
    if (useButton) useButton.addEventListener("click", function () {
      area.value = controller.useSuggestion().text;
      paint();
    });
    var keepButton = root.querySelector("[data-alt-keep]");
    if (keepButton) keepButton.addEventListener("click", function () {
      controller.keepMine();
      paint();
    });
    var copyButton = root.querySelector("[data-alt-copy]");
    if (copyButton) copyButton.addEventListener("click", function () {
      controller.copy().then(function (result) {
        if (result && result.ok) {
          notify(result.decorative
            ? t("vision-alt-decorative-copied", "Empty alternative text copied")
            : t("vision-alt-copied", "Alternative text copied"));
        } else if (result && result.reason === "empty") {
          notify(t("vision-alt-empty-copy", "Write some text first."), "error");
        } else {
          notify(t("vision-copy-failed", "Could not copy text"), "error");
        }
        paint();
      });
    });
    paint();
    return { paint: paint, area: area };
  }

  function open(config) {
    var cfg = config || {};
    var controller = core.createController({
      describe: cfg.describe,
      purpose: cfg.purpose,
      clipboard: cfg.clipboard
    });
    if (cfg.file) controller.setFile(cfg.file);
    if (cfg.host) cfg.host.innerHTML = render(controller);
    var view = cfg.host ? bind(cfg.host, controller, {
      notify: cfg.notify, onStatus: cfg.onStatus
    }) : null;
    if (cfg.host && cfg.autoSuggest !== false) {
      controller.suggest().then(function (snapshot) {
        if (view && snapshot.status === "ready") view.area.value = snapshot.text;
        if (view) view.paint();
      });
    }
    return { controller: controller, view: view, render: function () { return render(controller); } };
  }


  core.statusText = statusText;
  core.render = render;
  core.bind = bind;
  core.open = open;
})(window);
