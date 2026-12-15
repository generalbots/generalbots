"use strict";

document.addEventListener("click", function (e) {
  var tab = e.target && e.target.closest ? e.target.closest("[data-sidebar-tab]") : null;
  if (tab) {
    var which = tab.dataset.sidebarTab;
    // #4157 — the Docs window owns its tabs, panels and file list. Sheets
    // keeps the same selectors in its own window; a global sweep switched the
    // sibling window's panels and left this drawer blank.
    var scope = typeof docsSidebarScope === "function" ? docsSidebarScope() : document;
    var tabs = scope.querySelectorAll ? scope.querySelectorAll(".sidebar-tab") : [];
    var contents = scope.querySelectorAll ? scope.querySelectorAll(".sidebar-content") : [];
    Array.prototype.forEach.call(tabs, function (b) {
      b.classList.toggle("active", b === tab);
      b.style.background = b === tab ? "var(--id-surface-solid)" : TITLE_BG;
      b.style.color = b === tab ? TITLE_COLOR : "var(--id-muted)";
    });
    Array.prototype.forEach.call(contents, function (c) {
      c.style.display = c.dataset.sidebarContent === which ? "flex" : "none";
    });
    try { sessionStorage.setItem(SIDEBAR_TAB_KEY, which); } catch (_) { window.gbLogError ? gbLogError(_, "js") : console.error("js", _); }
  }
});

function initSidebar() {
  var saved = null;
  try { saved = sessionStorage.getItem(SIDEBAR_TAB_KEY); } catch (_) { window.gbLogError ? gbLogError(_, "initSidebar") : console.error("initSidebar", _); }
  if (saved) {
    var scope = typeof docsSidebarScope === "function" ? docsSidebarScope() : document;
    var btn = scope.querySelector ? scope.querySelector('[data-sidebar-tab="' + saved + '"]') : null;
    if (btn) btn.click();
  }
}

function initAuth() {
  var slot = document.getElementById("gb-auth-button");
  if (slot && window.GBAuthGuard) GBAuthGuard.injectLoginButton(slot);
}

document.addEventListener("htmx:afterSwap", function (e) {
  if (e.target.id === "docs-content") {
    attachEditorHandlers(e.target);
  }
  var node = e.target;
  var inDocs = node && node.closest && node.closest('[id^="window-body-docs"]');
  if (inDocs && typeof ensureDocArticle === "function") ensureDocArticle();
});
