"use strict";
(function () {
  var menu = null;

  function tr(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (text === undefined || text === null) text = fallback;
    if (params && typeof text === "string") {
      Object.keys(params).forEach(function (name) {
        text = String(text).split("{" + name + "}").join(String(params[name]));
        text = text.split("{ $" + name + " }").join(String(params[name]));
        text = text.split("{$" + name + "}").join(String(params[name]));
      });
    }
    return String(text === undefined || text === null ? fallback : text);
  }

  function presentationId() {
    return (window.getSlidesPresentationId && window.getSlidesPresentationId()) || "";
  }

  function elementFromTarget(t) {
    return t && t.closest ? t.closest(".sl-element") : null;
  }

  function openElementComments(el) {
    if (!window.GBCollabComments || !el || !el.dataset.id) return;
    var slide = (el.closest(".sl-canvas") && el.closest(".sl-canvas").dataset.slideId) || "0";
    window.GBCollabComments.open({
      resourceType: "slides:element",
      resourceId: presentationId() + ":" + el.dataset.id,
      title: tr("slides-comments-element-title", "Comments on element (slide {n})", { n: slide }),
    });
  }

  function closeMenu() {
    if (menu) { menu.remove(); menu = null; }
  }

  function openMenu(el, e) {
    closeMenu();
    menu = document.createElement("div");
    menu.className = "sl-comment-menu";
    menu.style.cssText =
      "position:fixed;z-index:70;background:var(--id-ink);border:1px solid var(--id-ink);border-radius:6px;" +
      "box-shadow:0 8px 24px color-mix(in srgb, var(--id-ink) 40%, transparent);min-width:180px;overflow:hidden;";
    var item = function (label, fn) {
      var b = document.createElement("button");
      b.type = "button";
      b.textContent = label;
      b.style.cssText =
        "display:block;width:100%;padding:8px 14px;background:none;border:none;color:var(--id-gray-100);" +
        "text-align:left;font-size:13px;cursor:pointer;";
      b.addEventListener("mouseover", function () { b.style.background = "var(--id-fill)"; });
      b.addEventListener("mouseout", function () { b.style.background = "none"; });
      b.addEventListener("click", function () { closeMenu(); fn(); });
      return b;
    };
    menu.appendChild(item(tr("slides-comment-action", "Comment…"), function () { openElementComments(el); }));
    document.body.appendChild(menu);
    var left = e.clientX;
    var top = e.clientY;
    if (left + 190 > window.innerWidth) left = window.innerWidth - 200;
    if (top + 40 > window.innerHeight) top = window.innerHeight - 50;
    menu.style.left = left + "px";
    menu.style.top = top + "px";
  }

  function onContextMenu(e) {
    var el = elementFromTarget(e.target);
    if (!el) return;
    e.preventDefault();
    openMenu(el, e);
  }

  document.addEventListener("contextmenu", onContextMenu, true);
  document.addEventListener("pointerdown", function (e) {
    if (menu && !menu.contains(e.target)) closeMenu();
  }, true);
})();
