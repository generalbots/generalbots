"use strict";

document.addEventListener("click", function (e) {
  var tab = e.target.closest("[data-sidebar-tab]");
  if (tab) {
    var which = tab.dataset.sidebarTab;
    $$(".sidebar-tab").forEach(function (b) {
      b.classList.toggle("active", b === tab);
      b.style.background = b === tab ? "var(--id-surface-solid)" : TITLE_BG;
      b.style.color = b === tab ? TITLE_COLOR : "var(--id-muted)";
    });
    $$(".sidebar-content").forEach(function (c) {
      c.style.display = c.dataset.sidebarContent === which ? "flex" : "none";
    });
    try { sessionStorage.setItem(SIDEBAR_TAB_KEY, which); } catch (_) { window.gbLogError ? gbLogError(_, "js") : console.error("js", _); }
  }
});

function initSidebar() {
  var saved = null;
  try { saved = sessionStorage.getItem(SIDEBAR_TAB_KEY); } catch (_) { window.gbLogError ? gbLogError(_, "initSidebar") : console.error("initSidebar", _); }
  if (saved) {
    var btn = document.querySelector('[data-sidebar-tab="' + saved + '"]');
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
