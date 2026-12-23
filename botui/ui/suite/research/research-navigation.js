(function () {
  "use strict";
  const menu = document.getElementById("research-menu");
  const sidebar = document.getElementById("research-sidebar");
  const close = document.getElementById("toggle-research-sidebar");
  if (!menu || !sidebar || !close) return;
  const root = sidebar.closest("#research-app");

  if (!root) return;

  function setOpen(open, restore) {
    if (open) sidebar.classList.remove("collapsed");
    sidebar.classList.toggle("open", open);
    menu.setAttribute("aria-expanded", String(open));
    if (open) close.focus();
    else if (restore) menu.focus({ preventScroll: true });
  }

  menu.addEventListener("click", () => setOpen(!sidebar.classList.contains("open"), false));
  sidebar.addEventListener("keydown", event => {
    if (event.key !== "Escape" || !sidebar.classList.contains("open")) return;
    event.stopPropagation();
    setOpen(false, true);
  });
  sidebar.addEventListener("click", event => {
    if (!sidebar.classList.contains("open")) return;
    if (close.contains(event.target)) {
      setOpen(false, true);
      return;
    }
    if (event.target.closest(".focus-btn, .collection-item, .recent-item, .source-category, .prompt-chip")) {
      setOpen(false, sidebar.contains(document.activeElement));
    }
  });
  root.addEventListener("pointerdown", event => {
    if (!sidebar.contains(event.target) && !menu.contains(event.target)) setOpen(false, false);
  });
  if (typeof ResizeObserver === "function") {
    const observer = new ResizeObserver(() => {
      if (!menu.getClientRects().length && sidebar.classList.contains("open")) setOpen(false, false);
    });
    observer.observe(root);
    window.GBAppLifecycle?.onCleanup?.("research", () => observer.disconnect());
  }
})();
