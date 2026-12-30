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
    // A repeated refusal outcome with dedupe can arrive after an older offer;
    // never stack a second stale warning/button pair in the receipt.
    if (host.querySelectorAll) {
      Array.prototype.slice.call(host.querySelectorAll("[data-gb-rebuild-offer]")).forEach(function (node) {
        if (node.parentNode) node.parentNode.removeChild(node);
      });
    }
    var detail = document.createElement("div");
    detail.className = "gb-office-save-line is-warn";
    detail.setAttribute("data-gb-rebuild-offer", "detail");
    detail.textContent = typeof docsT === "function"
      ? docsT(action.detailKey, action.detail, action.params)
      : action.detail;
    host.appendChild(detail);
    var row = document.createElement("div");
    row.className = "gb-office-save-actions";
    row.setAttribute("data-gb-rebuild-offer", "actions");
    var button = document.createElement("button");
    button.setAttribute("type", "button");
    button.className = "gb-office-save-action";
    button.textContent = typeof docsT === "function"
      ? docsT(action.key, action.fallback, action.params)
      : action.fallback;
    button.addEventListener("click", function () {
      // The rebuilt-copy click starts a new save; retire the old refusal
      // receipt immediately so its warning and button cannot linger behind
      // the "Saving..." status or the new outcome (#4203/#4206).
      button.disabled = true;
      while (host.firstChild) host.removeChild(host.firstChild);
      host.removeAttribute("data-gb-office-signature");
      host.hidden = true;
      action.onClick();
    });
    row.appendChild(button);
    host.appendChild(row);
    host.hidden = false;
    return button;
  }

  window.GBDocsRebuildOffer = { render: render };
})();
