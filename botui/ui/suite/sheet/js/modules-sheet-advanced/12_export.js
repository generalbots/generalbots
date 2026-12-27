"use strict";

(function () {
  let menu = null;
  let menuAnchor = null;
  const MENU_ID = "sheet-export-menu";
  const MENU_WIDTH = 200;
  const MENU_ROW = 44;
  const MENU_HEIGHT = 7 * MENU_ROW + 2;
  const FORMATS = [
    ["CSV", "csv", "csv"],
    ["XLSX", "xlsx", "xlsx"],
    ["Markdown", "markdown", "md"],
    ["ODS", "ods", "ods"],
    ["PDF", "pdf", "pdf"],
    ["HTML", "html", "html"],
    ["JSON", "json", "json"],
  ];

  function defaults() {
    return window.SheetDefaults || null;
  }

  function activeInstance() {
    const D = defaults();
    if (!D || typeof D.getActiveSheetInstance !== "function") return null;
    return D.getActiveSheetInstance() || null;
  }

  function currentSheetId(inst) {
    const D = defaults();
    if (D && typeof D.currentSheetId === "function") {
      const bound = D.currentSheetId(inst || undefined);
      if (isExportableId(String(bound || "").trim())) return String(bound).trim();
    }
    const sheet = (inst && inst.loadedSheet) || window.__LOADED_SHEET;
    if (sheet && sheet.id) return String(sheet.id);
    if (window.SheetCore && typeof window.SheetCore.currentSheetId === "function") {
      const id = window.SheetCore.currentSheetId();
      if (id) return String(id);
    }
    return window.__SHEET_INITIAL_ID ? String(window.__SHEET_INITIAL_ID) : "";
  }

  function isExportableId(id) {
    return !!id && id !== "current" && id !== "loading" && id !== "new";
  }

  function currentName(inst) {
    const D = defaults();
    let input = null;
    if (D && typeof D.qInSheet === "function") input = D.qInSheet(inst || undefined, "#sheetName");
    if (!input) input = document.getElementById("sheetName");
    if (input && input.value) return input.value.trim();
    const sheet = (inst && inst.loadedSheet) || window.__LOADED_SHEET;
    return (sheet && sheet.name) || "sheet";
  }

  function slug(s) {
    return String(s || "sheet")
      .replace(/[^\w\-]+/g, "_")
      .replace(/_+/g, "_")
      .replace(/^_|_$/g, "") || "sheet";
  }

  function download(blob, filename) {
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    a.style.display = "none";
    a.rel = "noopener";
    document.body.appendChild(a);
    a.click();
    setTimeout(function () {
      if (a.parentNode) a.parentNode.removeChild(a);
      URL.revokeObjectURL(url);
    }, 1500);
  }

  function readErrorMessage(response) {
    const ct = (response.headers.get("content-type") || "").toLowerCase();
    if (ct.indexOf("application/json") !== -1) {
      return response.json().then(function (body) {
        if (body && typeof body.error === "string" && body.error) return body.error;
        return "Export failed";
      }).catch(function () { return "Export failed"; });
    }
    return response.text().then(function (text) {
      return (text && text.trim()) || "Export failed";
    }).catch(function () { return "Export failed"; });
  }

  function authHeaders(extra) {
    var headers = Object.assign({}, extra || {});
    var security = window.GBSecurity;
    return security && typeof security.buildAuthHeaders === "function"
      ? security.buildAuthHeaders(headers) : headers;
  }

  // #3780 — an export request belongs to the workbook that started it. The id,
  // the click-time name and the window binding generation are captured before
  // either the network or the Blob wait; nothing at completion may look up the
  // workbook that happens to be open then.
  function exportJob(format, ext) {
    const inst = activeInstance();
    const id = currentSheetId(inst);
    if (!isExportableId(id)) return null;
    return Object.freeze({
      id: id,
      format: format,
      filename: slug(currentName(inst)) + "." + ext,
      windowId: inst ? String(inst.windowId || "") : "",
      generation: inst ? Number(inst.bindEpoch || 0) : -1,
    });
  }

  // The response may only be attributed to the live workbook when the very
  // binding that started it is still in place. A newer open of any workbook
  // increments `bindEpoch`, so a stale reply cannot land in the new one.
  function jobStillBound(job) {
    const inst = activeInstance();
    const liveId = currentSheetId(inst);
    if (!liveId || liveId !== job.id) return false;
    if (!job.windowId) return true;
    if (!inst || String(inst.windowId || "") !== job.windowId) return false;
    return Number(inst.bindEpoch || 0) === job.generation;
  }

  function exportFormat(format, ext) {
    const job = exportJob(format, ext);
    let exportHeaders = null;
    if (!job) {
      showToast((typeof window.gbT === "function" ? window.gbT("sheet-export-no-sheet", "Save or open a sheet before exporting") : "Save or open a sheet before exporting"), false);
      return Promise.resolve();
    }
    return fetch("/api/sheet/export", {
      method: "POST",
      headers: authHeaders({
        "Content-Type": "application/json",
        "Accept": "application/octet-stream, */*"
      }),
      body: JSON.stringify({ id: job.id, format: job.format }),
    })
      .then(function (r) {
        if (!r.ok) {
          return readErrorMessage(r).then(function (msg) { throw new Error(msg); });
        }
        // #3270 — the export names the package fidelity and the cells it
        // preserved; keep the headers for the visible notice.
        exportHeaders = r.headers;
        return r.blob();
      })
      .then(function (blob) {
        if (!blob || blob.size === 0) {
          throw new Error("Export returned an empty file");
        }
        // The bytes belong to job.id, so they always save under the name that
        // workbook had when the user clicked Export. Switching workbooks in the
        // meantime can never turn A's package into B's file.
        download(blob, job.filename);
        if (typeof window.gbPerfSignal === "function") window.gbPerfSignal("sheet", "export", job.format);
        if (!jobStillBound(job)) {
          // The editor moved on while the package was built. Discard the
          // response's claim on the live workbook: do not write B's save state
          // or replace B's notice with A's outcome. A's own name stays visible.
          showToast(exportedLabel(job.filename), true);
          return;
        }
        if (window.GBOfficeSaveNotice && exportHeaders) {
          window.GBOfficeSaveNotice.fromHeaders(exportHeaders, { filename: job.filename, app: "sheet" });
        } else {
          showToast(exportedLabel(job.filename), true);
        }
      })
      .catch(function (err) {
        // A delayed failure that belongs to a workbook the editor already left
        // is discarded: it must not surface over B or overwrite B's save state.
        if (!jobStillBound(job)) return;
        const msg = (err && err.message) ? String(err.message) : "Export failed";
        // #4158 — a failed export keeps a visible retry instead of vanishing
        // with the toast: the user can re-run the same format from the notice.
        showToast(msg, false, function () { exportFormat(format, ext); });
        if (window.GBOfficeSaveNotice) {
          window.GBOfficeSaveNotice.show({ success: false, message: msg }, { kind: "export", app: "sheet" });
        }
      });
  }

  function exportedLabel(filename) {
    return t("sheet-exported", "Exported") + " " + filename;
  }

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function showToast(msg, ok, retry) {
    const id = "ss-export-toast";
    let toast = document.getElementById(id);
    if (!toast) {
      toast = document.createElement("div");
      toast.id = id;
      toast.setAttribute("role", "status");
      toast.setAttribute("aria-live", "polite");
      toast.style.cssText = "position:fixed;bottom:24px;left:50%;transform:translateX(-50%);display:flex;align-items:center;gap:10px;background:var(--id-success-text);color:var(--id-surface-solid);padding:10px 18px;border-radius:var(--id-radius-sm);font-size:var(--id-text-xs);z-index:var(--z-toast);box-shadow:var(--id-shadow-float);";
      document.body.appendChild(toast);
    }
    toast.textContent = msg;
    toast.style.background = ok ? "var(--id-success-text)" : "var(--id-danger)";
    toast.style.display = "flex";
    if (!ok && typeof retry === "function") {
      const again = document.createElement("button");
      again.type = "button";
      again.className = "ss-export-retry";
      again.textContent = t("action-retry", "Retry");
      again.style.cssText = "padding:6px 10px;border:1px solid currentColor;border-radius:var(--id-radius-sm);background:transparent;color:inherit;font:inherit;cursor:pointer;min-height:32px;";
      again.addEventListener("click", function () {
        toast.style.display = "none";
        retry();
      });
      toast.appendChild(again);
    }
    clearTimeout(toast.__timer);
    toast.__timer = setTimeout(function () { toast.style.display = "none"; }, ok ? 2600 : 8000);
  }

  /* #4158 — the picker is a fixed-position portal. The old absolute menu used
     viewport coordinates on document.body at z-index 60: inside a floating
     desktop window (z-index 100+) it painted behind the window, and a scrolled
     page moved it off-screen. Fixed + a layer above the owning window keeps the
     format list visible on a phone. */
  function viewportSize() {
    const view = window.visualViewport;
    return {
      width: Math.round((view && view.width) || window.innerWidth || 0),
      height: Math.round((view && view.height) || window.innerHeight || 0),
    };
  }

  function tokenZ(name, fallback) {
    try {
      const value = window.getComputedStyle
        ? parseInt(window.getComputedStyle(document.documentElement).getPropertyValue(name), 10) : NaN;
      return isFinite(value) ? value : fallback;
    } catch (_) { return fallback; }
  }
  function layerFor(anchor) {
    // The desktop shell wraps windows in a z-index:400 stacking context, so
    // base+1 relative to the window is still painted behind the shell.
    let top = tokenZ("--z-dropdown", 1000);
    let node = anchor;
    while (node) {
      const base = node.style ? parseInt(node.style.zIndex, 10) : NaN;
      if (isFinite(base)) top = Math.max(top, base + 1);
      if (node === document.body) break;
      node = node.parentElement || null;
    }
    return top;
  }

  function placeMenu(anchor) {
    const rect = anchor.getBoundingClientRect();
    const size = viewportSize();
    // Follow the visual viewport too: the on-screen keyboard shrinks it on a
    // phone while the layout viewport stays tall.
    menu.style.maxHeight = Math.round(Math.max(160, size.height * 0.7)) + "px";
    const width = menu.offsetWidth || MENU_WIDTH;
    const height = menu.offsetHeight || MENU_HEIGHT;
    const left = Math.max(8, Math.min(rect.left, size.width - width - 8));
    let top = rect.bottom + 4;
    if (top + height > size.height - 8) top = Math.max(8, rect.top - height - 4);
    menu.style.left = Math.round(left) + "px";
    menu.style.top = Math.round(top) + "px";
  }

  function menuItems() {
    return menu ? Array.prototype.slice.call(menu.querySelectorAll('[role="menuitem"]')) : [];
  }

  function focusItem(index) {
    const list = menuItems();
    if (!list.length) return;
    list[(index + list.length) % list.length].focus();
  }

  function itemButton(label, format, ext) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "ss-export-item";
    b.setAttribute("role", "menuitem");
    b.setAttribute("data-export-format", format);
    b.tabIndex = -1;
    b.textContent = label;
    b.setAttribute("aria-label", t("table-export", "Export") + " " + label);
    b.style.cssText = "display:flex;align-items:center;width:100%;min-height:" + MENU_ROW + "px;padding:10px 14px;background:none;border:none;color:var(--id-ink);text-align:left;font-size:var(--id-text-sm);cursor:pointer;";
    b.addEventListener("mouseover", function () { b.style.background = "var(--id-fill)"; });
    b.addEventListener("mouseout", function () { b.style.background = "none"; });
    b.addEventListener("click", function () {
      // Keep keyboard focus on the control that owns the picker.
      closeMenu(true);
      exportFormat(format, ext);
    });
    return b;
  }

  function onMenuKeydown(event) {
    const list = menuItems();
    if (!list.length) return;
    const current = list.indexOf(document.activeElement);
    let next = null;
    if (event.key === "ArrowDown") next = current < 0 ? 0 : current + 1;
    else if (event.key === "ArrowUp") next = current < 0 ? list.length - 1 : current - 1;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = list.length - 1;
    else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeMenu(true);
      return;
    } else if (event.key === "Tab") {
      closeMenu(true);
      return;
    } else return;
    event.preventDefault();
    event.stopPropagation();
    focusItem(next);
  }

  function openMenu(anchor) {
    if (!anchor) return;
    closeMenu(false);
    menu = document.createElement("div");
    menu.id = MENU_ID;
    menu.className = "ss-export-menu";
    menu.setAttribute("role", "menu");
    menu.setAttribute("aria-orientation", "vertical");
    menu.setAttribute("aria-label", t("command-export-format", "Export format"));
    menu.style.cssText = "position:fixed;box-sizing:border-box;min-width:180px;max-width:calc(100vw - 16px);max-height:min(70vh, calc(100dvh - 16px));overflow-y:auto;overscroll-behavior:contain;pointer-events:auto;background:var(--id-surface-solid);border:1px solid var(--id-line);border-radius:var(--id-radius-sm);box-shadow:var(--id-shadow-float);";
    menu.style.position = "fixed";
    menu.style.zIndex = String(layerFor(anchor));
    FORMATS.forEach(function (entry) {
      menu.appendChild(itemButton(entry[0], entry[1], entry[2]));
    });
    document.body.appendChild(menu);
    menuAnchor = anchor;
    anchor.setAttribute("aria-expanded", "true");
    placeMenu(anchor);
    menu.addEventListener("keydown", onMenuKeydown);
    focusItem(0);
  }

  function closeMenu(focusAnchor) {
    const anchor = menuAnchor;
    if (menu && menu.parentNode) menu.parentNode.removeChild(menu);
    menu = null;
    menuAnchor = null;
    if (!anchor) return;
    anchor.setAttribute("aria-expanded", "false");
    if (focusAnchor) anchor.focus();
  }

  function wire() {
    const host = document.getElementById("sheet-app");
    if (!host) {
      setTimeout(wire, 100);
      return;
    }
    const right = host.querySelector(".toolbar-right");
    if (!right) {
      setTimeout(wire, 100);
      return;
    }
    if (host.__exportBound) return;
    // #4158 — one export command per workbook: never register a second button
    // when a previous fragment/swatch already left one in the toolbar.
    const existing = document.getElementById("exportSheetBtn");
    if (existing) {
      host.__exportBound = true;
      existing.setAttribute("aria-expanded", "false");
      existing.setAttribute("aria-controls", MENU_ID);
      return;
    }
    host.__exportBound = true;

    const btn = document.createElement("button");
    btn.className = "btn-icon";
    btn.id = "exportSheetBtn";
    btn.type = "button";
    btn.title = t("table-export", "Export");
    btn.setAttribute("aria-label", t("table-export", "Export"));
    btn.setAttribute("data-i18n-title", "table-export");
    btn.setAttribute("data-i18n-aria-label", "table-export");
    // The shared overflow treats a declared primary action as a landmark and
    // does not copy it into "More" under its raw English label.
    btn.setAttribute("data-gb-primary", "true");
    btn.setAttribute("aria-haspopup", "menu");
    btn.setAttribute("aria-expanded", "false");
    btn.setAttribute("aria-controls", MENU_ID);
    btn.style.cssText = "display:inline-flex;align-items:center;gap:4px;";
    btn.innerHTML =
      '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"></path><polyline points="7 10 12 15 17 10"></polyline><line x1="12" y1="15" x2="12" y2="3"></line></svg>';

    btn.addEventListener("click", function (e) {
      e.preventDefault();
      e.stopPropagation();
      openMenu(btn);
    });
    btn.addEventListener("keydown", function (e) {
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      e.preventDefault();
      openMenu(btn);
    });
    right.insertBefore(btn, right.firstChild);

    document.addEventListener("pointerdown", function (e) {
      if (!menu) return;
      if (menu.contains(e.target)) return;
      if (e.target === btn || (e.target.closest && e.target.closest("#exportSheetBtn"))) return;
      closeMenu(false);
    }, true);
    document.addEventListener("keydown", function (e) {
      if (e.key === "Escape" && menu) {
        e.preventDefault();
        e.stopPropagation();
        closeMenu(true);
      }
    }, true);
  }

  window.SheetExport = {
    csv: function () { return exportFormat("csv", "csv"); },
    xlsx: function () { return exportFormat("xlsx", "xlsx"); },
    markdown: function () { return exportFormat("markdown", "md"); },
    ods: function () { return exportFormat("ods", "ods"); },
    pdf: function () { return exportFormat("pdf", "pdf"); },
    html: function () { return exportFormat("html", "html"); },
    json: function () { return exportFormat("json", "json"); },
  };

  window.SheetExportMenu = {
    open: openMenu,
    close: closeMenu,
  };

  setTimeout(wire, 0);
})();