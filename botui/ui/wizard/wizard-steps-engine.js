/* Engine step — an overview of the app's four engines (Settings > Modelo),
 * same order, words, icons, consequence lines and meters. Nothing is chosen
 * here: setup always starts on the free engine, whose card is shown chosen
 * and locked; the other three are dimmed and inert until Settings > Modelo. */
(function () {
  "use strict";
  var W = window.GBWizard;
  var I = window.WizardI18n;
  var t = function (key, params) { return I.t(key, params); };
  var esc = function (value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  };

  function svg(d, size, w) {
    return '<svg width="' + (size || 15) + '" height="' + (size || 15) +
      '" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="' +
      (w || 1.7) + '" stroke-linecap="round" stroke-linejoin="round"' +
      ' aria-hidden="true"><path d="' + d + '"/></svg>';
  }

  function sl() {
    return '<span class="wiz-sl">//</span>';
  }

  function segs(n, tone) {
    var h = "";
    for (var i = 0; i < 5; i += 1) {
      h += '<i class="' + (i < n ? "on" : "") + '"></i>';
    }
    return '<span class="wiz-segs" data-tone="' + tone + '" role="img"' +
      ' aria-label="' + esc(t("model.privacy-label") + " " + n + "/5") + '">' +
      h + '</span>';
  }

  var LOCK = "M7 11V8a5 5 0 0 1 10 0v3M5 11h14v10H5z";

  function engineCard(m, startId) {
    var start = m.id === startId;
    return '<div class="wiz-engine' + (start ? " start" : "") + '" role="radio"' +
      ' aria-checked="' + (start ? "true" : "false") + '" aria-disabled="true"' +
      (start ? ' tabindex="0" aria-describedby="wizEngineLocked wizEngineHint"' : "") +
      ' data-engine="' + esc(m.id) + '">' +
      '<span class="wiz-engine-top">' +
        '<span class="wiz-engine-ico">' + svg(m.icon, 15) + '</span>' +
        '<span class="wiz-engine-num">' + m.num + '</span>' +
        '<span class="wiz-engine-sp"></span>' +
        (start ? '<span class="wiz-engine-tag">' + svg(LOCK, 10, 2.2) + esc(t("model.at-start")) + '</span>' : "") +
      '</span>' +
      '<span class="wiz-engine-txt">' +
        '<strong>' + esc(t(m.titleKey)) + '</strong>' +
        '<span>' + esc(t(m.descKey)) + '</span>' +
      '</span>' +
      '<span class="wiz-engine-foot">' +
        '<span class="wiz-engine-dest" data-tone="' + m.tone + '">' +
          '<span class="wiz-engine-sq"></span>' + esc(t(m.consequenceKey)) +
        '</span>' +
        segs(m.privacy, m.tone) +
      '</span>' +
      (start ? '<span class="wz-sr" id="wizEngineLocked">' + esc(t("model.locked")) + '</span>' : "") +
      '</div>';
  }

  function renderEngine(draft) {
    var startId = (draft && draft.model && draft.model.mode) || "free";
    var check = svg("M20 6 9 17l-5-5", 13, 2.2);
    return '' +
      '<p class="lead wiz-engine-lead">' + esc(t("model.overview-lead")) + '</p>' +
      '<section class="wiz-engine-section" aria-labelledby="wizEngineLabel">' +
        '<div class="wiz-engine-head">' +
          '<span class="wiz-engine-label" id="wizEngineLabel">' + sl() + esc(t("model.overview-label")) + '</span>' +
          '<span class="wiz-engine-hint" id="wizEngineHint">' + esc(t("model.overview-hint")) + '</span>' +
        '</div>' +
        '<div class="wiz-engine-card">' +
          '<div class="wiz-engine-grid" id="wizEngineGrid" role="radiogroup" aria-labelledby="wizEngineLabel"' +
            ' aria-describedby="wizEngineHint">' +
            W.MODELS.map(function (m) { return engineCard(m, startId); }).join("") +
          '</div>' +
          '<div class="wiz-engine-dhead">' +
            '<div><span class="wiz-engine-k">' + sl() + esc(t("model.detail-label")) + '</span>' +
              '<span class="wiz-engine-dname">' + esc(t("model.free.title")) + '</span></div>' +
            '<span class="wiz-engine-now">' + check + esc(t("model.at-start")) + '</span>' +
          '</div>' +
          '<div class="wiz-engine-dbody" id="wizEngineDetail">' +
            '<p>' + esc(t("model.free.detail-text")) + '</p>' +
            '<p class="wiz-engine-links">' +
              '<a href="https://kilo.ai/terms" data-open-url="https://kilo.ai/terms">' + esc(t("model.free.terms-link")) + '</a> \xb7 ' +
              '<a href="https://kilo.ai/privacy" data-open-url="https://kilo.ai/privacy">' + esc(t("model.free.privacy-link")) + '</a>' +
            '</p>' +
            '<p>' + esc(t("model.free.confirm-first")) + '</p>' +
          '</div>' +
        '</div>' +
      '</section>';
  }

  window.GBWizardEngine = {
    renderEngine: renderEngine,
    svg: svg,
    sl: sl,
    segs: segs,
    esc: esc
  };
})();
