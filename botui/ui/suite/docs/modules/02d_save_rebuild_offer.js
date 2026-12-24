"use strict";

/*
 * #4210 — render the clearly described rebuilt-copy offer next to the save
 * notice when an unsupported table edit left the opened Drive file untouched.
 * The offer is only a description + button; nothing is rebuilt until the user
 * clicks, and that click sends allow_regenerate:true through the normal save
 * queue. Strings come from botlib/locales/<locale>/office-save.ftl.
 */
(function () {
  var STYLE_ID = "gb-docs-rebuild-offer-style";

  function ensureStyle() {
    if (document.getElementById(STYLE_ID)) return;
    var style = document.createElement("style");
    style.id = STYLE_ID;
    style.textContent =
      ".gb-office-save-actions{display:flex;flex-wrap:wrap;gap:6px;padding-top:2px;" +
      "min-width:0;max-width:100%;}" +
      ".gb-office-save-action{background:var(--id-surface-solid);color:var(--id-ink);" +
      "border:1px solid var(--id-line);border-radius:var(--id-radius-sm);cursor:pointer;" +
      "font-size:var(--id-text-xs);padding:3px 8px;max-width:100%;white-space:normal;" +
      "text-align:left;overflow-wrap:anywhere;}" +
      ".gb-office-save-action:hover{border-color:var(--id-accent);}" +
      ".gb-office-save-action:focus-visible{outline:2px solid var(--id-accent);outline-offset:1px;}";
    var parent = document.head || document.body;
    if (parent) parent.appendChild(style);
  }

  function render(saved, action) {
    if (!saved || !action) return null;
    var host = typeof docsSaveReceiptHost === "function"
      ? docsSaveReceiptHost()
      : document.getElementById("officeSaveStatus");
    if (!host) return null;
    ensureStyle();
    var detail = document.createElement("div");
    detail.className = "gb-office-save-line is-warn";
    detail.textContent = typeof docsT === "function"
      ? docsT(action.detailKey, action.detail, action.params)
      : action.detail;
    host.appendChild(detail);
    var row = document.createElement("div");
    row.className = "gb-office-save-actions";
    var button = document.createElement("button");
    button.setAttribute("type", "button");
    button.className = "gb-office-save-action";
    button.textContent = typeof docsT === "function"
      ? docsT(action.key, action.fallback, action.params)
      : action.fallback;
    button.addEventListener("click", function () { action.onClick(); });
    row.appendChild(button);
    host.appendChild(row);
    host.hidden = false;
    return button;
  }

  window.GBDocsRebuildOffer = { render: render };
})();
