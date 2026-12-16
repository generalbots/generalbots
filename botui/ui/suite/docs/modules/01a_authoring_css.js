"use strict";
/*
 * #3799 — authoring styles for the Docs editor: tables, images, citations,
 * equations and the reference panel. Split out of 09_authoring.js so the
 * dialog behaviour file stays inside the 450-line limit.
 */
var DocsAuthoringCss = window.DocsAuthoringCss || (function () {
  var CSS_ID = "gb-docs-authoring-css";

  function ensureCss() {
    if (document.getElementById(CSS_ID)) return;
    var css = [
      ":where(article.docs-doc-view) :where(table.docs-table){border-collapse:collapse;margin:0.8em 0;width:100%;}",
      ":where(article.docs-doc-view) :where(table.docs-table) :where(td,th){",
      "border:1px solid var(--gb-border,var(--id-line));padding:6px 10px;min-width:60px;font-size:var(--id-text-md);vertical-align:top;}",
      ":where(article.docs-doc-view) :where(table.docs-table) :where(th){background:var(--gb-accent-soft,var(--id-accent-soft));font-weight:600;}",
      "article.docs-doc-view img.docs-image{max-width:100%;height:auto;border-radius: var(--id-radius-sm);margin:0.5em 0;}",
      "article.docs-doc-view sup.docs-citation{cursor:pointer;color:var(--id-hl-function);font-weight:600;",
      "padding:0 2px;white-space:nowrap;}",
      "article.docs-doc-view .docs-references{margin-top:2em;border-top:1px solid var(--id-line);padding-top:1em;",
      "font-size: var(--id-text-xs);color:var(--id-text);}",
      "article.docs-doc-view .docs-references h4{margin:0 0 0.5em;color:var(--id-ink);font-size: var(--id-text-sm);}",
      "article.docs-doc-view .docs-references ol{margin:0 0 0 1.5em;padding:0;}",
      "article.docs-doc-view .docs-references li{margin:0.3em 0;}",
      "article.docs-doc-view .docs-equation{display:inline-flex;align-items:center;padding:2px 6px;",
      "margin:0 2px;background:var(--id-surface-solid);border-radius: var(--id-radius-sm);font-family:'Cambria Math',Georgia,serif;",
      "font-size:1.05em;color:var(--id-ink);}",
      "article.docs-doc-view .eq-frac{display:inline-flex;flex-direction:column;align-items:center;",
      "vertical-align:middle;margin:0 2px;}",
      "article.docs-doc-view .eq-frac-top{border-bottom:1px solid var(--id-line);padding:0 4px;line-height:1.1;}",
      "article.docs-doc-view .eq-frac-bot{padding:0 4px;line-height:1.1;}",
      "article.docs-doc-view .eq-sup{font-size:0.7em;vertical-align:super;}",
      "article.docs-doc-view .eq-sub{font-size:0.7em;vertical-align:sub;}",
      "article.docs-doc-view .eq-sqrt{display:inline-flex;align-items:center;margin:0 2px;}",
      "article.docs-doc-view .eq-sqrt-rad{border-top:1px solid var(--id-line);padding:0 2px;}",
      "#gb-refs-panel{position:fixed;top:0;right:0;bottom:0;width:380px;max-width:94vw;",
      "background:var(--id-paper);border-left:1px solid var(--id-line);z-index:var(--z-blocker);display:flex;flex-direction:column;",
      "box-shadow:-8px 0 24px color-mix(in srgb, var(--id-overlay) 40%, transparent);transform:translateX(100%);transition:transform .2s ease;",
      "font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif;}",
      "#gb-refs-panel.gref-open{transform:translateX(0);}",
      "#gb-refs-panel .gref-header{display:flex;align-items:center;gap:8px;padding:12px 14px;",
      "border-bottom:1px solid var(--id-line);background:var(--id-surface-solid);}",
      "#gb-refs-panel .gref-title{flex:1;color:var(--id-ink);font-size: var(--id-text-sm);font-weight:600;}",
      "#gb-refs-panel .gref-close{background:none;border:none;color:var(--id-muted);font-size: var(--id-text-2xl);",
      "line-height:1;cursor:pointer;padding:0 4px;}",
      "#gb-refs-panel .gref-close:hover{color:var(--id-ink);}",
      "#gb-refs-panel .gref-list{flex:1;overflow-y:auto;padding:12px 14px;display:flex;",
      "flex-direction:column;gap:10px;}",
      "#gb-refs-panel .gref-empty{color:var(--id-muted);font-size: var(--id-text-xs);text-align:center;padding:24px 8px;}",
      "#gb-refs-panel .gref-item{background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-sm);padding:10px 12px;}",
      "#gb-refs-panel .gref-item-top{display:flex;align-items:center;gap:8px;margin-bottom:4px;}",
      "#gb-refs-panel .gref-num{background:var(--id-accent);color:var(--id-on-accent);font-size: var(--id-text-xs);font-weight:600;",
      "min-width:20px;height:20px;border-radius: var(--id-radius-pill);display:inline-flex;align-items:center;",
      "justify-content:center;padding:0 4px;}",
      "#gb-refs-panel .gref-cite{margin-left:auto;background:var(--id-paper);border:1px solid var(--id-line);",
      "color:var(--id-accent-text);border-radius: var(--id-radius-sm);padding:3px 10px;font-size: var(--id-text-xs);cursor:pointer;}",
      "#gb-refs-panel .gref-cite:hover{background:var(--id-fill);}",
      "#gb-refs-panel .gref-meta{color:var(--id-muted);font-size: var(--id-text-xs);line-height:1.5;}",
      "#gb-refs-panel .gref-form{display:flex;flex-direction:column;gap:8px;padding:12px 14px;",
      "border-top:1px solid var(--id-line);}",
      "#gb-refs-panel .gref-form input{background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius: var(--id-radius-sm);",
      "color:var(--id-ink);padding:8px 10px;font-size: var(--id-text-xs);}",
      "#gb-refs-panel .gref-form button{background:var(--id-accent);border:none;color:var(--id-on-accent);border-radius: var(--id-radius-sm);",
      "padding:8px;font-size: var(--id-text-xs);cursor:pointer;}",
      "#gb-refs-panel .gref-form button:hover{background:var(--id-hl-function);}"
    ].join("");
    var style = document.createElement("style");
    style.id = CSS_ID;
    style.textContent = css;
    document.head.appendChild(style);
  }
  return { ensureCss: ensureCss };
})();

window.DocsAuthoringCss = DocsAuthoringCss;
