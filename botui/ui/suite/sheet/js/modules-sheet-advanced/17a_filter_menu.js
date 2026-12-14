"use strict";

/*
 * #3790 — the column filter menu.
 *
 * The checkbox list used to render `vals.slice(0, 200)` but kept a selection
 * entry for every value, so clearing the 200 visible boxes submitted the 800
 * hidden ones without telling the user. This module keeps one explicit
 * selection Set for the whole column, pages through the values, shows the
 * selected/total count and never sends a value the user could not see or
 * exclude. "Select none" is explicit: Apply is disabled because the server has
 * no match-none filter.
 */

(function () {
  const PAGE_SIZE = 200;
  let menu = null;

  function t(key, fallback, params) {
    let text = null;
    try {
      if (typeof window.gbT === "function") text = window.gbT(key, fallback, params || {});
    } catch (_) {
      text = null;
    }
    if (!text) text = fallback;
    return String(text).replace(/\{(\w+)\}/g, function (match, name) {
      const value = params ? params[name] : null;
      return value == null ? match : String(value);
    });
  }

  function countText(n) {
    try {
      return Number(n).toLocaleString();
    } catch (_) {
      return String(n);
    }
  }

  function selectionFor(values, current) {
    const all = new Set(values);
    if (!current || !Array.isArray(current.values)) return all;
    const wanted = new Set(current.values);
    const picked = new Set();
    values.forEach(function (value) { if (wanted.has(value)) picked.add(value); });
    return picked;
  }

  function make(tag, css, text) {
    const node = document.createElement(tag);
    if (css) node.style.cssText = css;
    if (text != null) node.textContent = text;
    return node;
  }

  function actionButton(label, action) {
    const btn = make("button", "background:var(--sheet-border, var(--id-ink));color:var(--sheet-fg, var(--id-gray-100));border:none;border-radius: var(--id-radius-sm);padding:6px;font-size: var(--id-text-xs);cursor:pointer;", label);
    btn.type = "button";
    btn.dataset.filterAction = action;
    return btn;
  }

  function closeMenu() {
    if (menu) {
      menu.remove();
      menu = null;
    }
  }

  function contains(node) {
    return !!menu && menu.contains(node);
  }

  function openMenu(ctx) {
    closeMenu();
    const values = ctx.values || [];
    const selected = selectionFor(values, ctx.current);
    let page = 0;
    let pages = 1;
    let statusKind = "info";

    menu = make("div", "position:absolute;z-index:60;box-sizing:border-box;display:flex;flex-direction:column;gap:6px;background:var(--sheet-bg-elevated, var(--id-ink));border:1px solid var(--sheet-border, var(--id-ink));border-radius: var(--id-radius-sm);box-shadow:0 8px 24px color-mix(in srgb, var(--id-ink) 40%, transparent);width:min(270px, calc(100vw - 16px));max-height:min(78vh, 460px);padding:8px;");
    menu.className = "ss-filter-menu";

    const title = make("div", "color:var(--sheet-muted, var(--id-gray-400));font-size: var(--id-text-xs);text-transform:uppercase;letter-spacing:0.5px;", t("sheet-filter-title", "Filter column {column}", { column: ctx.columnName || "" }));
    menu.appendChild(title);

    const countEl = make("div", "color:var(--sheet-fg, var(--id-gray-100));font-size: var(--id-text-xs);font-weight:600;");
    countEl.dataset.filterCount = "1";
    countEl.setAttribute("role", "status");
    countEl.setAttribute("aria-live", "polite");
    menu.appendChild(countEl);

    const actions = make("div", "display:flex;gap:6px;");
    const applyBtn = make("button", "flex:1;background:var(--id-accent);color:var(--id-surface-solid);border:none;border-radius: var(--id-radius-sm);padding:6px;font-size: var(--id-text-xs);cursor:pointer;", t("action-apply", "Apply"));
    applyBtn.type = "button";
    applyBtn.dataset.filterAction = "apply";
    const clearBtn = actionButton(t("action-clear", "Clear"), "clear");
    clearBtn.style.flex = "1";
    actions.appendChild(applyBtn);
    actions.appendChild(clearBtn);
    menu.appendChild(actions);

    const search = make("input", "width:100%;box-sizing:border-box;background:var(--sheet-bg, var(--id-ink));color:var(--sheet-fg, var(--id-gray-100));border:1px solid var(--sheet-border, var(--id-ink));border-radius: var(--id-radius-sm);padding:5px 6px;font-size: var(--id-text-xs);");
    search.type = "text";
    search.dataset.filterSearch = "1";
    search.placeholder = t("sheet-filter-search", "Search values");
    search.setAttribute("aria-label", t("sheet-filter-search", "Search values"));
    menu.appendChild(search);

    const bulk = make("div", "display:flex;flex-wrap:wrap;gap:4px;");
    const allBtn = actionButton(t("sheet-filter-select-all", "Select all values"), "select-all");
    const noneBtn = actionButton(t("sheet-filter-select-none", "Select none"), "select-none");
    const visibleBtn = actionButton(t("sheet-filter-select-visible", "Select visible"), "select-visible");
    bulk.appendChild(allBtn);
    bulk.appendChild(noneBtn);
    bulk.appendChild(visibleBtn);
    menu.appendChild(bulk);

    const body = make("div", "flex:1 1 auto;min-height:0;overflow-y:auto;");
    body.dataset.filterList = "1";
    menu.appendChild(body);

    const pager = make("div", "display:flex;flex-wrap:wrap;align-items:center;justify-content:space-between;gap:6px;");
    const prevBtn = actionButton(t("action-previous", "Previous"), "previous");
    const nextBtn = actionButton(t("action-next", "Next"), "next");
    const pageEl = make("span", "color:var(--sheet-muted, var(--id-gray-400));font-size: var(--id-text-xs);white-space:nowrap;");
    pageEl.dataset.filterPage = "1";
    pager.appendChild(prevBtn);
    pager.appendChild(pageEl);
    pager.appendChild(nextBtn);
    menu.appendChild(pager);

    const statusEl = make("div", "font-size: var(--id-text-xs);min-height:1em;");
    statusEl.dataset.filterStatus = "1";
    statusEl.setAttribute("role", "status");
    statusEl.setAttribute("aria-live", "polite");
    menu.appendChild(statusEl);

    function setStatus(text, kind) {
      statusKind = kind || "info";
      statusEl.textContent = text || "";
      statusEl.style.color = statusKind === "error"
        ? "var(--id-danger-icon, #f87171)"
        : "var(--sheet-muted, var(--id-gray-400))";
    }

    function updateCount() {
      const total = values.length;
      const chosen = selected.size;
      countEl.dataset.selected = String(chosen);
      countEl.dataset.total = String(total);
      countEl.textContent = total > 0 && chosen === total
        ? t("sheet-filter-all-selected", "All {total} values selected", { total: countText(total) })
        : t("sheet-filter-count", "{selected} of {total} selected", { selected: countText(chosen), total: countText(total) });
      applyBtn.disabled = chosen === 0;
      if (chosen === 0) setStatus(t("sheet-filter-nothing-selected", "Select at least one value to apply."), "hint");
      else if (statusKind !== "error") setStatus("", "info");
    }

    function visiblePage() {
      const query = String(search.value || "").trim().toLowerCase();
      const filtered = query
        ? values.filter(function (value) { return value.toLowerCase().indexOf(query) >= 0; })
        : values;
      pages = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
      if (page > pages - 1) page = pages - 1;
      if (page < 0) page = 0;
      const start = page * PAGE_SIZE;
      return { values: filtered.slice(start, start + PAGE_SIZE), filtered: filtered };
    }

    function renderList() {
      const view = visiblePage();
      body.textContent = "";
      if (!values.length) {
        body.appendChild(make("div", "color:var(--sheet-muted, var(--id-gray-400));font-size: var(--id-text-xs);padding:8px;", t("sheet-filter-empty", "No values in this column.")));
      } else if (!view.filtered.length) {
        body.appendChild(make("div", "color:var(--sheet-muted, var(--id-gray-400));font-size: var(--id-text-xs);padding:8px;", t("sheet-filter-no-matches", "No values match \"{query}\".", { query: String(search.value || "").trim() })));
      } else {
        view.values.forEach(function (value) {
          const row = make("label", "display:flex;align-items:center;gap:8px;min-height:2.75rem;font-size: var(--id-text-xs);color:var(--sheet-fg, var(--id-gray-100));cursor:pointer;");
          const cb = make("input");
          cb.type = "checkbox";
          cb.checked = selected.has(value);
          cb.dataset.filterValue = value;
          cb.addEventListener("change", function () {
            if (cb.checked) selected.add(value);
            else selected.delete(value);
            updateCount();
          });
          const span = make("span", "white-space:nowrap;overflow:hidden;text-overflow:ellipsis;", value);
          row.appendChild(cb);
          row.appendChild(span);
          body.appendChild(row);
        });
      }
      pageEl.textContent = t("sheet-filter-page", "Page {page} of {pages}", { page: countText(page + 1), pages: countText(pages) });
      prevBtn.disabled = page <= 0;
      nextBtn.disabled = page >= pages - 1;
      updateCount();
    }

    search.addEventListener("input", function () {
      page = 0;
      renderList();
    });
    prevBtn.addEventListener("click", function () {
      if (page > 0) {
        page -= 1;
        renderList();
      }
    });
    nextBtn.addEventListener("click", function () {
      visiblePage();
      if (page < pages - 1) {
        page += 1;
        renderList();
      }
    });
    allBtn.addEventListener("click", function () {
      values.forEach(function (value) { selected.add(value); });
      renderList();
    });
    noneBtn.addEventListener("click", function () {
      selected.clear();
      renderList();
    });
    visibleBtn.addEventListener("click", function () {
      const view = visiblePage();
      selected.clear();
      view.values.forEach(function (value) { selected.add(value); });
      renderList();
    });

    applyBtn.addEventListener("click", function () {
      const chosen = values.filter(function (value) { return selected.has(value); });
      if (!chosen.length) return;
      applyBtn.disabled = true;
      setStatus(t("sheet-filter-saving", "Applying..."), "info");
      ctx.persist(ctx.col, { filter_type: "list", values: chosen }).then(function (res) {
        if (!res || res.success !== true) {
          applyBtn.disabled = false;
          setStatus(t("sheet-filter-save-failed", "Could not save the filter. Your selection was kept."), "error");
          return;
        }
        ctx.reload();
        closeMenu();
      });
    });
    clearBtn.addEventListener("click", function () {
      clearBtn.disabled = true;
      ctx.clear(ctx.col).then(function (res) {
        if (!res || res.success !== true) {
          clearBtn.disabled = false;
          setStatus(t("sheet-filter-clear-failed", "Could not clear the filter."), "error");
          return;
        }
        ctx.reload();
        closeMenu();
      });
    });

    renderList();
    document.body.appendChild(menu);
    const rect = ctx.anchor.getBoundingClientRect();
    const width = Math.max(0, Math.min(270, window.innerWidth - 16));
    let left = rect.left;
    let top = rect.bottom + 4;
    if (left + width > window.innerWidth - 8) left = Math.max(0, window.innerWidth - width - 8);
    if (top + 460 > window.innerHeight) top = Math.max(0, rect.top - 460);
    menu.style.left = left + "px";
    menu.style.top = top + "px";
  }

  window.SheetFilterMenu = {
    open: openMenu,
    close: closeMenu,
    contains: contains,
  };
})();
