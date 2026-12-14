"use strict";
/* Shared behaviour for data grids (#3593).
 *
 * A table opts in with data-gb-table. The module then:
 *   - completes the header relationships (scope=col) and header units;
 *   - turns th.sortable into a real button that carries aria-sort;
 *   - announces the result count and the sort direction through ONE
 *     politely-live region per table (never per row);
 *   - describes row actions with the visible row context, skipping
 *     hidden, aria-hidden, restricted or sensitive cells;
 *   - keeps focus on the same row action (or the table) when the body
 *     is re-rendered.
 *
 * Nothing here adds a tab stop to a cell: read-only tables stay as
 * cheap to traverse as they look.
 */
(function (window, document) {
  if (window.GBDataTable && window.GBDataTable.__loaded) {
    window.GBDataTable.init(document);
    return;
  }
  var seq = 0;
  var lastFocus = new WeakMap();
  var announced = new WeakMap();

  function t(key, fallback, params) {
    var text = typeof window.gbT === "function" ? window.gbT(key, fallback, params) : fallback;
    if (!text) text = fallback || "";
    if (!params) return text;
    Object.keys(params).forEach(function (name) {
      text = text.replace(new RegExp("\\{\\s*" + name + "\\s*\\}", "g"), String(params[name]));
    });
    return text;
  }

  function hiddenText(el) {
    if (!el) return true;
    if (el.hidden || el.getAttribute("aria-hidden") === "true") return true;
    if (el.hasAttribute("data-sensitive") || el.hasAttribute("data-gb-row-label")) return true;
    var cls = el.classList;
    if (!cls) return false;
    return cls.contains("gb-restricted") || cls.contains("gb-visually-hidden") ||
      cls.contains("sr-only") || cls.contains("gb-table-status");
  }

  function visibleText(node) {
    var out = "";
    (function walk(el) {
      if (!el) return;
      if (el.nodeType === 3) { out += el.nodeValue; return; }
      if (el.nodeType !== 1 || hiddenText(el)) return;
      if (el.tagName === "INPUT" || el.tagName === "SELECT" || el.tagName === "TEXTAREA") return;
      for (var child = el.firstChild; child; child = child.nextSibling) walk(child);
    })(node);
    return out.replace(/\s+/g, " ").trim();
  }

  function statusFor(table) {
    var next = table.nextElementSibling;
    if (next && next.classList && next.classList.contains("gb-table-status")) return next;
    var status = document.createElement("p");
    status.className = "gb-table-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    status.setAttribute("aria-atomic", "true");
    table.insertAdjacentElement("afterend", status);
    return status;
  }

  function announce(table, message) {
    if (!table || !message) return;
    var status = statusFor(table);
    var last = announced.get(table);
    var now = Date.now();
    if (last && last.text === message && now - last.at < 1500) return;
    announced.set(table, { text: message, at: now });
    status.textContent = "";
    window.setTimeout(function () { status.textContent = message; }, 20);
  }

  function applyName(table) {
    if (table.getAttribute("aria-label") || table.getAttribute("aria-labelledby")) return;
    if (table.querySelector("caption")) return;
    var label = table.getAttribute("data-gb-table-label");
    var key = table.getAttribute("data-i18n-aria-label");
    if (!label && key && typeof window.gbT === "function") label = window.gbT(key, key);
    if (!label && key) label = key;
    if (label) table.setAttribute("aria-label", label);
  }

  function sortLabel(th) {
    var label = th.querySelector(".gb-table-sort-label");
    return label ? visibleText(label) : visibleText(th);
  }

  function sortControl(th) {
    var existing = th.querySelector(".gb-table-sort");
    if (existing) return existing;
    var button = document.createElement("button");
    button.type = "button";
    button.className = "gb-table-sort";
    var label = document.createElement("span");
    label.className = "gb-table-sort-label";
    ["data-i18n", "data-i18n-params", "data-i18n-title"].forEach(function (name) {
      if (!th.hasAttribute(name)) return;
      label.setAttribute(name, th.getAttribute(name));
      th.removeAttribute(name);
    });
    while (th.firstChild) label.appendChild(th.firstChild);
    button.appendChild(label);
    var indicator = document.createElement("span");
    indicator.className = "gb-table-sort-indicator";
    indicator.setAttribute("aria-hidden", "true");
    button.appendChild(indicator);
    th.appendChild(button);
    if (window.i18n && typeof window.i18n.translateElement === "function") {
      window.i18n.translateElement(label);
    }
    return button;
  }

  function setSort(table, th, direction) {
    table.querySelectorAll("thead th.sortable").forEach(function (other) {
      other.setAttribute("aria-sort", other === th ? direction : "none");
    });
  }

  function applyHeaders(table) {
    table.querySelectorAll("thead th").forEach(function (th) {
      if (!th.hasAttribute("scope")) th.setAttribute("scope", "col");
      if (th.classList.contains("sortable")) {
        sortControl(th);
        if (!th.hasAttribute("aria-sort")) th.setAttribute("aria-sort", "none");
      }
      var unit = th.getAttribute("data-unit");
      if (unit && !th.querySelector(".gb-table-unit")) {
        var unitEl = document.createElement("span");
        unitEl.className = "gb-table-unit gb-visually-hidden";
        unitEl.textContent = " (" + unit + ")";
        (th.querySelector(".gb-table-sort-label") || th).appendChild(unitEl);
      }
    });
  }

  function rowLabel(row, cells) {
    var parts = [];
    for (var i = 0; i < cells.length - 1 && parts.length < 3; i++) {
      var text = visibleText(cells[i]);
      if (text) parts.push(text);
    }
    return parts.join(" — ").slice(0, 140);
  }

  function describeRow(row) {
    var cells = row.cells;
    if (!cells || cells.length < 2) return;
    var actionCell = cells[cells.length - 1];
    var controls = actionCell.querySelectorAll("button, a[href], [role=button]");
    if (!controls.length) return;
    var text = rowLabel(row, cells);
    if (!text) return;
    var label = actionCell.querySelector("[data-gb-row-label]");
    if (!label) {
      label = document.createElement("span");
      label.className = "gb-visually-hidden";
      label.setAttribute("data-gb-row-label", "");
      label.id = "gb-row-label-" + (++seq);
      actionCell.appendChild(label);
    }
    label.textContent = text;
    Array.prototype.forEach.call(controls, function (control) {
      var ids = (control.getAttribute("aria-describedby") || "").split(/\s+/).filter(Boolean);
      if (ids.indexOf(label.id) === -1) ids.push(label.id);
      control.setAttribute("aria-describedby", ids.join(" "));
    });
  }

  function applyRows(table) {
    var body = table.tBodies && table.tBodies[0];
    if (!body) return;
    Array.prototype.forEach.call(body.rows, function (row) {
      if (row.querySelector("td[colspan], th[colspan]")) return;
      describeRow(row);
    });
  }

  function resultCount(table) {
    var body = table.tBodies && table.tBodies[0];
    if (!body) return null;
    if (body.querySelector(".loading-row, [role=alert]")) return null;
    var count = 0;
    Array.prototype.forEach.call(body.rows, function (row) {
      if (row.cells.length > 1) count++;
    });
    return count;
  }

  function announceCount(table) {
    var count = resultCount(table);
    if (count === null) return;
    if (count === 0) announce(table, t("table-no-results", "No results"));
    else if (count === 1) announce(table, t("table-result-count-one", "1 result"));
    else announce(table, t("table-result-count", "{ $count } results", { count: count }));
  }

  function attrValue(value) {
    return String(value).replace(/\\/g, "\\\\").replace(/"/g, '\\"');
  }

  function fingerprint(el) {
    var row = el.closest ? el.closest("tr") : null;
    var cell = el.closest ? el.closest("td, th") : null;
    var key = el.getAttribute("data-id") || el.getAttribute("data-record-id") ||
      el.getAttribute("data-transcript-view") ||
      (row && (row.getAttribute("data-id") || row.getAttribute("data-row-key")));
    return {
      key: key || "",
      tag: el.tagName,
      rowIndex: row && row.parentElement && row.parentElement.tagName === "TBODY" ? row.sectionRowIndex : -1,
      cellIndex: cell ? cell.cellIndex : -1
    };
  }

  function findByKey(body, key) {
    if (!key) return null;
    var selector = [
      '[data-id="' + attrValue(key) + '"]',
      '[data-record-id="' + attrValue(key) + '"]',
      '[data-transcript-view="' + attrValue(key) + '"]'
    ].join(",");
    try { return body.querySelector(selector); } catch (e) { return null; }
  }

  function restoreFocus(table, memo) {
    var body = table.tBodies && table.tBodies[0];
    var target = body ? findByKey(body, memo.key) : null;
    if (!target && body && memo.rowIndex >= 0 && body.rows[memo.rowIndex]) {
      var row = body.rows[memo.rowIndex];
      target = row.querySelector(memo.tag) || row.querySelector("button, a[href], [role=button]");
    }
    if (!target) target = table.querySelector('th[aria-sort="ascending"] .gb-table-sort, th[aria-sort="descending"] .gb-table-sort');
    if (!target) target = table.querySelector(".gb-table-sort");
    if (!target) {
      if (!table.hasAttribute("tabindex")) table.setAttribute("tabindex", "-1");
      target = table;
    }
    try { target.focus({ preventScroll: false }); } catch (e) { target.focus(); }
  }

  function observe(table) {
    if (table.__gbTableObserver) return;
    table.addEventListener("focusin", function (event) {
      if (!event.target || !event.target.closest || !event.target.closest("tr")) return;
      lastFocus.set(table, { el: event.target, memo: fingerprint(event.target) });
    });
    table.addEventListener("focusout", function (event) {
      if (event.relatedTarget && !table.contains(event.relatedTarget)) lastFocus.delete(table);
    });
    var body = table.tBodies && table.tBodies[0];
    if (!body || typeof window.MutationObserver !== "function") return;
    var observer = new window.MutationObserver(function () {
      observer.disconnect();
      var saved = lastFocus.get(table);
      if (saved && saved.el && !document.contains(saved.el)) {
        restoreFocus(table, saved.memo);
        lastFocus.delete(table);
      }
      applyRows(table);
      announceCount(table);
      observer.observe(body, { childList: true });
    });
    observer.observe(body, { childList: true });
    table.__gbTableObserver = observer;
  }

  function handleClick(table, event) {
    var target = event.target;
    if (!target || !target.closest) return;
    var th = target.closest("th.sortable");
    if (!th || !table.contains(th)) return;
    var next = th.getAttribute("aria-sort") === "ascending" ? "descending" : "ascending";
    setSort(table, th, next);
    var column = sortLabel(th);
    announce(table, next === "ascending"
      ? t("table-sort-ascending", "Sorted by { $column }, ascending", { column: column })
      : t("table-sort-descending", "Sorted by { $column }, descending", { column: column }));
  }

  function enhance(table) {
    if (!table || table.tagName !== "TABLE") return;
    applyName(table);
    applyHeaders(table);
    applyRows(table);
    observe(table);
    if (table.getAttribute("data-gb-table-ready") !== "1") {
      table.setAttribute("data-gb-table-ready", "1");
      table.classList.add("gb-data-table");
      table.addEventListener("click", function (event) { handleClick(table, event); });
      announceCount(table);
    }
  }

  function init(root) {
    var scope = root && root.querySelectorAll ? root : document;
    Array.prototype.forEach.call(scope.querySelectorAll("table[data-gb-table]"), enhance);
  }

  window.GBDataTable = {
    init: init,
    enhance: enhance,
    announce: announce,
    announceCount: announceCount,
    setSort: setSort,
    __loaded: true
  };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", function () { init(document); });
  } else {
    init(document);
  }
  document.addEventListener("htmx:afterSwap", function () { init(document); });
})(window, document);
