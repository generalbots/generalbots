(function () {
  "use strict";

  /* Form factor is decided by the MEASURED INLINE SIZE OF THE PANE ROOT, not
   * by the viewport: a 550px app inside a 1440px desktop is compact. CSS does
   * this with @container queries (gb-panes.css); this module mirrors the same
   * breakpoints on the root so the container itself and browsers without
   * container query support follow the pane width too. */
  var COMPACT_MAX = 767;
  var MEDIUM_MAX = 1024;
  var MODE_COMPACT = "gb-panes-compact";
  var MODE_MEDIUM = "gb-panes-medium";
  var MODE_WIDE = "gb-panes-wide";
  var initialized = new WeakSet();
  var saved = new WeakMap();
  var observer = null;
  var fallbackBound = false;
  var viewportBound = false;

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function all(selector, scope) {
    try {
      return Array.prototype.slice.call((scope || document).querySelectorAll(selector));
    } catch (e) {
      return [];
    }
  }

  function one(selector, scope) {
    try {
      return (scope || document).querySelector(selector);
    } catch (e) {
      return null;
    }
  }

  function paneWidth(root) {
    if (root.getBoundingClientRect) {
      var rect = root.getBoundingClientRect();
      if (rect && rect.width) return rect.width;
    }
    if (typeof root.clientWidth === "number") return root.clientWidth;
    return 0;
  }

  function minViewport(root) {
    var raw = root.getAttribute && root.getAttribute("data-gb-panes-min-viewport");
    var value = Number(raw);
    return value > 0 ? value : 0;
  }

  function desktopViewportForced(root) {
    var min = minViewport(root);
    if (!min) return false;
    var width = typeof window.innerWidth === "number" ? window.innerWidth : 0;
    return width > 0 && width >= min;
  }

  function modeOf(root) {
    var width = paneWidth(root);
    if (!width) return "";
    if (desktopViewportForced(root)) {
      return width <= MEDIUM_MAX ? "medium" : "wide";
    }
    if (width <= COMPACT_MAX) return "compact";
    if (width <= MEDIUM_MAX) return "medium";
    return "wide";
  }

  function applyMode(root) {
    var mode = modeOf(root);
    if (!mode) return "";
    root.classList.toggle(MODE_COMPACT, mode === "compact");
    root.classList.toggle(MODE_MEDIUM, mode === "medium");
    root.classList.toggle(MODE_WIDE, mode === "wide");
    /* Leaving compact closes a pushed pane, but an overlay drawer (for
     * example XRM record details) can stay open through rotation so the
     * selected record and pending form text are preserved. */
    if (mode !== "compact" && root.getAttribute("data-gb-panes-detail-mode") !== "overlay") {
      closeDetail(root);
    }
    return mode;
  }

  function observe(root) {
    if (typeof window.ResizeObserver === "function") {
      if (!observer) {
        observer = new window.ResizeObserver(function (entries) {
          (entries || []).forEach(function (entry) {
            if (entry && entry.target) applyMode(entry.target);
          });
        });
      }
      observer.observe(root);
      return;
    }
    if (fallbackBound) return;
    fallbackBound = true;
    window.addEventListener("resize", function () {
      all("[data-gb-panes]").forEach(applyMode);
    });
  }

  function rootOf(element) {
    return element.closest(".gb-panes");
  }

  function visiblePrimary(root) {
    var panes = all(".gb-pane-primary", root);
    for (var i = 0; i < panes.length; i += 1) {
      if (panes[i].getClientRects().length) return panes[i];
    }
    return panes[0] || null;
  }


  function addBack(detail) {
    var back = one(".gb-pane-back", detail);
    if (back) return back;
    back = document.createElement("button");
    back.type = "button";
    back.className = "gb-pane-back";
    back.setAttribute("data-i18n-aria-label", "panes-back-aria");
    back.setAttribute("aria-label", t("panes-back-aria", "Back to list"));
    back.innerHTML =
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">' +
      '<line x1="19" y1="12" x2="5" y2="12"></line>' +
      '<polyline points="12 19 5 12 12 5"></polyline></svg>' +
      '<span data-i18n="panes-back">' + t("panes-back", "Back") + "</span>";
    var first = detail.firstChild;
    if (first) detail.insertBefore(back, first);
    else detail.appendChild(back);
    return back;
  }

  function addResize(root, primary, detail, selector) {
    var handle = selector ? one(selector, root) : null;
    if (!handle) {
      handle = document.createElement("div");
      handle.className = "gb-panes-resize";
      primary.parentNode.insertBefore(handle, detail);
    }
    handle.classList.add("gb-panes-resize");
    handle.setAttribute("role", "separator");
    handle.setAttribute("tabindex", "0");
    handle.setAttribute("aria-orientation", "vertical");
    handle.setAttribute("data-i18n-aria-label", "panes-resize-handle");
    handle.setAttribute("aria-label", t("panes-resize-handle", "Resize panes"));
    var size = Math.round(parseFloat(root.style.getPropertyValue("--gb-pane-primary-size")) || 42);
    handle.setAttribute("aria-valuemin", "30");
    handle.setAttribute("aria-valuemax", "70");
    handle.setAttribute("aria-valuenow", String(size));
    bindResize(root, handle);
    return handle;
  }

  function addStatus(root) {
    var status = one(".gb-panes-status", root);
    if (status) return status;
    status = document.createElement("div");
    status.className = "gb-panes-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.setAttribute("aria-atomic", "true");
    root.appendChild(status);
    return status;
  }

  function announce(root, key, fallback) {
    var status = one(".gb-panes-status", root);
    if (status) status.textContent = t(key, fallback);
  }


  function scrollContainer(primary) {
    if (primary.scrollHeight > primary.clientHeight) return primary;
    var candidates = all("*", primary);
    for (var i = 0; i < candidates.length; i += 1) {
      var el = candidates[i];
      var overflow = window.getComputedStyle(el).overflowY;
      if ((overflow === "auto" || overflow === "scroll") && el.scrollHeight > el.clientHeight) {
        return el;
      }
    }
    return primary;
  }

  function filterControls(primary) {
    var entries = all(
      "input.grid-search, input[data-filter], input[type='search'], select.grid-filter, select[data-filter], select[name]",
      primary
    ).map(function (el) {
      return { kind: "value", el: el, value: el.value };
    });
    var active = one("[data-filter].active, [aria-pressed='true']", primary);
    if (active && active.getAttribute("data-filter")) {
      entries.push({
        kind: "click",
        selector: "[data-filter='" + active.getAttribute("data-filter") + "']"
      });
    }
    return entries;
  }

  function saveState(root, primary, rows, trigger) {
    saved.set(root, {
      primary: primary,
      scroll: scrollContainer(primary).scrollTop,
      filters: filterControls(primary),
      selected: rows
        .map(function (row, index) {
          return row.classList.contains("selected") || row.getAttribute("aria-selected") === "true" ? index : -1;
        })
        .filter(function (index) {
          return index >= 0;
        }),
      trigger: trigger || null
    });
  }

  function restoreState(root, rows) {
    var state = saved.get(root);
    if (!state) return;
    var primary = state.primary || visiblePrimary(root);
    if (!primary) return;
    window.requestAnimationFrame(function () {
      window.requestAnimationFrame(function () {
        scrollContainer(primary).scrollTop = state.scroll;
        (state.filters || []).forEach(function (entry) {
          if (entry.kind === "click") {
            var target = entry.selector ? one(entry.selector, primary) : null;
            if (target && !target.classList.contains("active")) target.click();
            return;
          }
          if (entry.el && entry.el.isConnected && entry.el.value !== entry.value) {
            entry.el.value = entry.value;
            if (entry.el.tagName === "SELECT") {
              entry.el.dispatchEvent(new Event("change", { bubbles: true }));
            }
          }
        });
        state.selected.forEach(function (index) {
          if (rows[index]) {
            rows[index].classList.add("selected");
            rows[index].setAttribute("aria-selected", "true");
          }
        });
      });
    });
  }


  function openDetail(root) {
    var trigger = arguments[1] || null;
    if (modeOf(root) !== "compact" || root.classList.contains("is-detail-open")) return;
    var primary = visiblePrimary(root);
    var detail = one(".gb-pane-detail", root);
    if (!primary || !detail) return;
    var rows = all(root.getAttribute("data-gb-panes-rows") || "", primary);
    saveState(root, primary, rows, trigger);
    root.classList.add("is-detail-open");
    detail.classList.add("open", "active");
    announce(root, "panes-detail-open", "Detail opened");
    root.dispatchEvent(new CustomEvent("gbpane:open", { bubbles: true }));
    var back = one(".gb-pane-back", detail);
    if (back) back.focus();
  }

  function closeDetail(root) {
    if (!root.classList.contains("is-detail-open")) return;
    var state = saved.get(root);
    var primary = visiblePrimary(root);
    var detail = one(".gb-pane-detail", root);
    var rows = primary ? all(root.getAttribute("data-gb-panes-rows") || "", primary) : [];
    root.classList.remove("is-detail-open");
    if (detail) detail.classList.remove("open", "active", "show", "visible");
    restoreState(root, rows);
    announce(root, "panes-detail-closed", "Back to list");
    root.dispatchEvent(new CustomEvent("gbpane:close", { bubbles: true }));
    var focusTarget = state && state.trigger && state.trigger.isConnected ? state.trigger : primary;
    if (focusTarget && typeof focusTarget.focus === "function") focusTarget.focus();
  }


  function setSize(root, handle, percent) {
    var clamped = Math.max(30, Math.min(70, percent));
    root.style.setProperty("--gb-pane-primary-size", clamped + "%");
    handle.setAttribute("aria-valuenow", String(Math.round(clamped)));
  }

  function bindResize(root, handle) {
    handle.addEventListener("keydown", function (event) {
      var current = Number(handle.getAttribute("aria-valuenow")) || 42;
      if (event.key === "ArrowLeft") setSize(root, handle, current - 2);
      else if (event.key === "ArrowRight") setSize(root, handle, current + 2);
      else if (event.key === "Home") setSize(root, handle, 30);
      else if (event.key === "End") setSize(root, handle, 70);
      else return;
      event.preventDefault();
    });

    handle.addEventListener("pointerdown", function (event) {
      if (modeOf(root) !== "medium") return;
      var rect = root.getBoundingClientRect();
      if (!rect.width) return;
      handle.setPointerCapture(event.pointerId);
      function move(moveEvent) {
        setSize(root, handle, ((moveEvent.clientX - rect.left) / rect.width) * 100);
      }
      function up() {
        handle.removeEventListener("pointermove", move);
        handle.removeEventListener("pointerup", up);
        handle.removeEventListener("pointercancel", up);
      }
      handle.addEventListener("pointermove", move);
      handle.addEventListener("pointerup", up);
      handle.addEventListener("pointercancel", up);
    });
  }


  function bindViewportGuard() {
    if (viewportBound || typeof window.addEventListener !== "function") return;
    viewportBound = true;
    window.addEventListener("resize", function () {
      /* Roots with a minimum desktop viewport (Mail #4183) change mode when
       * the browser viewport crosses the threshold even if the app window
       * keeps the same measured width. */
      all("[data-gb-panes][data-gb-panes-min-viewport]").forEach(applyMode);
    });
  }

  function init(root) {
    var primarySelector = root.getAttribute("data-gb-panes-primary") || ".gb-pane-primary";
    var detailSelector = root.getAttribute("data-gb-panes-detail") || ".gb-pane-detail";
    var primaries = all(primarySelector, root);
    var detail = one(detailSelector, root) || one(detailSelector);
    if (!primaries.length || !detail) return;
    if (initialized.has(root)) {
      // #4330 — an htmx swap replaces the detail pane's innerHTML after the
      // first init. Keep the compact Back control in the swapped content.
      addBack(detail);
      return;
    }
    initialized.add(root);

    primaries.forEach(function (primary) {
      primary.classList.add("gb-pane", "gb-pane-primary");
      if (!primary.hasAttribute("tabindex")) primary.setAttribute("tabindex", "0");
    });
    detail.classList.add("gb-pane", "gb-pane-detail");

    observe(root);
    bindViewportGuard();
    applyMode(root);
    addBack(detail);
    addStatus(root);
    if (!root.hasAttribute("data-gb-panes-detail-mode")) {
      addResize(root, primaries[0], detail, root.getAttribute("data-gb-panes-resize"));
    }
  }

  function initAll() {
    all("[data-gb-panes]").forEach(init);
  }

  document.addEventListener("click", function (event) {
    var back = event.target.closest && event.target.closest(".gb-pane-back");
    if (back) {
      var rootForBack = rootOf(back);
      if (rootForBack) closeDetail(rootForBack);
      return;
    }
    var root = rootOf(event.target);
    if (!root || modeOf(root) !== "compact" || root.classList.contains("is-detail-open")) return;
    var selector = root.getAttribute("data-gb-panes-rows");
    if (!selector) return;
    if (event.target.closest("button, input, a, select, textarea, [role='button']")) return;
    var primaries = all(".gb-pane-primary", root);
    var row = null;
    try {
      row = event.target.closest(selector);
    } catch (e) {
      return;
    }
    if (row && primaries.some(function (primary) { return primary.contains(row); })) {
      openDetail(root, row);
    }
  });

  document.addEventListener("DOMContentLoaded", initAll);
  document.addEventListener("htmx:afterSwap", initAll);
  document.addEventListener("htmx:afterRequest", initAll);
  if (document.readyState !== "loading") initAll();

  window.GBPanes = {
    init: init,
    initAll: initAll,
    open: openDetail,
    close: closeDetail,
    mode: modeOf
  };
})();
