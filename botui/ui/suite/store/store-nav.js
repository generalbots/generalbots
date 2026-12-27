"use strict";

/* #4057 — category strip with focus restoration across rerenders. */
(function (window) {
  if (window.GBStoreNav) return;
  function render(nav, catalog, activeCat, onPick) {
    if (!nav) return;
    var focusedCat = document.activeElement && document.activeElement.dataset
      ? document.activeElement.dataset.cat : null;
    var cats = { all: "All" };
    (catalog || []).forEach(function (a) {
      if (!cats[a.category]) cats[a.category] = a.category;
    });
    nav.innerHTML = Object.keys(cats).map(function (key) {
      return '<button class="store-cat" data-cat="' + key + '">' + cats[key] + "</button>";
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
