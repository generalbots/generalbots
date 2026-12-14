"use strict";

(function () {
  let menu = null;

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
    const headers = extra ? Object.assign({}, extra) : {};
    let token = "";
    try {
      if (typeof window.getGBAccessToken === "function") {
        token = window.getGBAccessToken() || "";
      }
      if (!token) {
        token =
          localStorage.getItem("gb-access-token") ||
          sessionStorage.getItem("gb-access-token") ||
          "";
      }
    } catch (e) {
      token = "";
    }
    if (token) headers.Authorization = "Bearer " + token;
    return headers;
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
        showToast(msg, false);
        if (window.GBOfficeSaveNotice) {
          window.GBOfficeSaveNotice.show({ success: false, message: msg }, { kind: "export", app: "sheet" });
        }
      });
  }

  function exportedLabel(filename) {
    return (typeof window.gbT === "function" ? window.gbT("sheet-exported", "Exported") : "Exported") + " " + filename;
  }

  function showToast(msg, ok) {
    const id = "ss-export-toast";
    let toast = document.getElementById(id);
    if (!toast) {
      toast = document.createElement("div");
      toast.id = id;
      toast.style.cssText = "position:fixed;bottom:24px;left:50%;transform:translateX(-50%);background:var(--id-success-text);color:var(--id-surface-solid);padding:10px 18px;border-radius: var(--id-radius-sm);font-size: var(--id-text-xs);z-index:var(--z-system);box-shadow:0 4px 12px color-mix(in srgb, var(--id-ink) 30%, transparent);";
      document.body.appendChild(toast);
    }
    toast.textContent = msg;
    toast.style.background = ok ? "#16a34a" : "#dc2626";
    toast.style.display = "block";
    clearTimeout(toast.__timer);
    toast.__timer = setTimeout(function () { toast.style.display = "none"; }, 2600);
  }

  function openMenu(anchor) {
    closeMenu();
    menu = document.createElement("div");
    menu.className = "ss-export-menu";
    menu.style.cssText =
      "position:absolute;z-index:60;background:var(--sheet-bg-elevated, var(--id-ink));border:1px solid var(--sheet-border, var(--id-ink));border-radius: var(--id-radius-sm);" +
      "box-shadow:0 8px 24px color-mix(in srgb, var(--id-ink) 40%, transparent);min-width:180px;overflow:hidden;";
    const item = function (label, fn) {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = label;
      b.setAttribute("aria-label", "Export " + label);
      b.style.cssText =
        "display:block;width:100%;padding:8px 14px;background:none;border:none;color:var(--sheet-fg, var(--id-gray-100));" +
        "text-align:left;font-size: var(--id-text-xs);cursor:pointer;";
      b.addEventListener("mouseover", function () { b.style.background = "var(--sheet-border, #334155)"; });
      b.addEventListener("mouseout", function () { b.style.background = "none"; });
      b.addEventListener("click", function () { closeMenu(); fn(); });
      return b;
    };
    menu.appendChild(item("CSV", function () { exportFormat("csv", "csv"); }));
    menu.appendChild(item("XLSX", function () { exportFormat("xlsx", "xlsx"); }));
    menu.appendChild(item("Markdown", function () { exportFormat("markdown", "md"); }));
    menu.appendChild(item("ODS", function () { exportFormat("ods", "ods"); }));
    menu.appendChild(item("PDF", function () { exportFormat("pdf", "pdf"); }));
    menu.appendChild(item("HTML", function () { exportFormat("html", "html"); }));
    menu.appendChild(item("JSON", function () { exportFormat("json", "json"); }));
    document.body.appendChild(menu);
    const rect = anchor.getBoundingClientRect();
    let left = rect.left;
    let top = rect.bottom + 4;
    if (left + 190 > window.innerWidth) left = window.innerWidth - 200;
    menu.style.left = left + "px";
    menu.style.top = top + "px";
  }

  function closeMenu() {
    if (menu) {
      menu.remove();
      menu = null;
    }
  }

  function wire() {
    const host = document.getElementById("sheet-app");
    if (!host) {
      setTimeout(wire, 100);
      return;
    }
    if (host.__exportBound) return;
    host.__exportBound = true;

    const btn = document.createElement("button");
    btn.className = "btn-icon";
    btn.id = "exportSheetBtn";
    btn.type = "button";
    btn.title = "Export";
    btn.setAttribute("aria-label", "Export");
    btn.setAttribute("data-i18n-title", "table-export");
    btn.setAttribute("data-i18n-aria-label", "table-export");
    btn.style.cssText = "display:inline-flex;align-items:center;gap:4px;";
    btn.innerHTML =
      '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"></path><polyline points="7 10 12 15 17 10"></polyline><line x1="12" y1="15" x2="12" y2="3"></line></svg>';

    btn.addEventListener("click", function (e) {
      e.preventDefault();
      openMenu(btn);
    });
    const right = host.querySelector(".toolbar-right");
    if (right) right.insertBefore(btn, right.firstChild);

    document.addEventListener("pointerdown", function (e) {
      if (menu && !menu.contains(e.target) && e.target.closest("#exportSheetBtn")) return;
      if (menu && !menu.contains(e.target)) closeMenu();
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

  setTimeout(wire, 0);
})();