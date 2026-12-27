"use strict";

/* #4057 — category strip with focus restoration across rerenders. */
(function (window) {
  if (window.GBStoreNav) return;

  function t(key, fallback) {
    if (typeof window.gbT !== "function") return fallback;
    var text = window.gbT(key, fallback);
    return text == null ? fallback : String(text);
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;")
      .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
  }

  function categoryLabel(key, labels) {
    if (key === "all") return t("store-category-all", "All");
    if (key === "ai") return t("store-category-ai", "AI & Assistants");
    if (key === "business") return t("store-category-business", "Business");
    if (key === "office") return t("store-category-office", "Office & Productivity");
    if (key === "dev") return t("store-category-dev", "Development");
    if (key === "system") return t("store-category-system", "System & Tools");
    if (labels && typeof labels[key] === "string" && labels[key]) return labels[key];
    return key;
  }

  function render(nav, catalog, activeCat, onPick, labels) {
    if (!nav) return;
    var focusedCat = document.activeElement && document.activeElement.dataset
      ? document.activeElement.dataset.cat : null;
    var cats = { all: categoryLabel("all", labels) };
    (catalog || []).forEach(function (a) {
      if (a && a.category && !cats[a.category]) {
        cats[a.category] = categoryLabel(a.category, labels);
      }
    });
    nav.innerHTML = Object.keys(cats).map(function (key) {
      return '<button class="store-cat" type="button" data-cat="' + escapeHtml(key) + '">' + escapeHtml(cats[key]) + "</button>";
    }).join("");
    Array.from(nav.querySelectorAll(".store-cat")).forEach(function (btn) {
      var selected = btn.dataset.cat === activeCat;
      btn.type = "button";
      btn.setAttribute("aria-pressed", selected ? "true" : "false");
      if (selected) btn.classList.add("active");
      else btn.classList.remove("active");
      btn.addEventListener("click", function () { onPick(btn.dataset.cat); });
      if (focusedCat && btn.dataset.cat === focusedCat && typeof btn.focus === "function") btn.focus();
    });
  }
  window.GBStoreNav = { render: render };
})(window);
