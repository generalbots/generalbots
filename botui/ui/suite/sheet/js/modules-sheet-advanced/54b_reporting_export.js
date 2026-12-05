"use strict";

// Server-side PDF for the print-and-report workspace (#3200).
//
// The print tab used to be a local preview only. "Export PDF" posts the first
// print area plus the page setup to `POST /api/sheet/print-report` and
// downloads the file the server rendered; when the request fails the sheet
// page is printed instead and a toast explains why, so the action is never a
// silent no-op.

(function () {
  var C = window.SheetReportingCore;
  var t = C.t;
  var ENDPOINT = "/api/sheet/print-report";
  var busy = false;

  function authHeaders(extra) {
    var headers = extra ? Object.assign({}, extra) : {};
    var token = "";
    try {
      if (typeof window.getGBAccessToken === "function") token = window.getGBAccessToken() || "";
      if (!token) {
        token = localStorage.getItem("gb-access-token") || sessionStorage.getItem("gb-access-token") || "";
      }
    } catch (error) {
      token = "";
    }
    if (token) headers.Authorization = "Bearer " + token;
    return headers;
  }

  function download(blob, filename) {
    var url = URL.createObjectURL(blob);
    var anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = filename;
    anchor.rel = "noopener";
    anchor.style.display = "none";
    document.body.appendChild(anchor);
    anchor.click();
    setTimeout(function () {
      if (anchor.parentNode) anchor.parentNode.removeChild(anchor);
      URL.revokeObjectURL(url);
    }, 1500);
  }

  function errorMessage(response) {
    var type = (response.headers.get("content-type") || "").toLowerCase();
    if (type.indexOf("application/json") === -1) {
      return response.text().then(function (body) {
        return (body && body.trim()) || "HTTP " + response.status;
      }).catch(function () {
        return "HTTP " + response.status;
      });
    }
    return response.json().then(function (body) {
      if (body && typeof body.error === "string" && body.error) return body.error;
      return "HTTP " + response.status;
    }).catch(function () {
      return "HTTP " + response.status;
    });
  }

  function currentArea() {
    var areas = C.state().printAreas;
    return areas && areas.length ? areas[0] : null;
  }

  // The server range grammar is the sheet's own A1 grammar; a "Sheet1!"
  // prefix names the same worksheet the request already selects.
  function rangeParam(area) {
    var raw = String((area && area.range) || "").trim().toUpperCase();
    var bang = raw.lastIndexOf("!");
    return bang >= 0 ? raw.slice(bang + 1) : raw;
  }

  function payload(area) {
    var setup = C.state().pageSetup;
    return {
      id: C.sheetId(),
      range: rangeParam(area),
      orientation: setup.orientation,
      paper: setup.paper,
      scale_mode: setup.scaleMode,
      fit_to_width: setup.fitToWidth,
      percent: setup.percent,
      repeat_rows: setup.repeatRows,
      gridlines: Boolean(setup.gridlines),
      page_numbers: true,
      title: area.name
    };
  }

  function attachmentName(response, fallback) {
    var disposition = response.headers.get("content-disposition") || "";
    var match = /filename="?([^";]+)"?/i.exec(disposition);
    return match && match[1] ? match[1] : fallback;
  }

  function toast(message, isError) {
    if (typeof window.sheetNotify === "function") window.sheetNotify(message, Boolean(isError));
    else C.flash(message);
  }

  // Browser print of the sheet page: the honest fallback when the server
  // cannot render, never a fake "exported" toast.
  function printFallback(ctx, status, reason) {
    var message = t("sheet-rpt-export-failed", "PDF export failed ({ error }). Printing this page instead.", { error: reason });
    ctx.setStatus(message, true);
    toast(message, true);
    if (status) status.textContent = message;
    try {
      window.print();
    } catch (error) {
      C.flash(String(error && error.message ? error.message : error));
    }
  }

  function exportPdf(ctx, status) {
    if (busy) return Promise.resolve(false);
    var area = currentArea();
    if (!area) {
      var missing = t("sheet-rpt-export-needs-area", "Add a print area before exporting a PDF.");
      ctx.setStatus(missing, true);
      toast(missing, true);
      return Promise.resolve(false);
    }
    busy = true;
    var progress = t("sheet-rpt-export-progress", "Rendering the PDF on the server…");
    ctx.setStatus(progress, false);
    if (status) status.textContent = progress;
    return fetch(ENDPOINT, {
      method: "POST",
      credentials: "same-origin",
      headers: authHeaders({ "Content-Type": "application/json", Accept: "application/pdf" }),
      body: JSON.stringify(payload(area))
    })
      .then(function (response) {
        if (!response.ok) {
          return errorMessage(response).then(function (message) {
            throw new Error(message);
          });
        }
        return response.blob().then(function (blob) {
          if (!blob || blob.size === 0) {
            throw new Error(t("sheet-rpt-export-empty", "The server returned an empty PDF."));
          }
          var filename = attachmentName(response, "report.pdf");
          download(blob, filename);
          var done = t("sheet-rpt-export-done", "{ file } downloaded.", { file: filename });
          ctx.setStatus(done, false);
          if (status) status.textContent = done;
          toast(done, false);
          if (typeof window.gbPerfSignal === "function") window.gbPerfSignal("sheet", "print-report", "pdf");
        });
      })
      .catch(function (error) {
        printFallback(ctx, status, error && error.message ? error.message : "request failed");
      })
      .then(function () {
        busy = false;
        return true;
      });
  }

  function section(ctx) {
    var wrap = C.element("section", "ss-rpt-section");
    var heading = C.element("h3", "ss-rpt-section-title", t("sheet-rpt-export-pdf", "Export PDF"));
    heading.setAttribute("data-i18n", "sheet-rpt-export-pdf");
    wrap.appendChild(heading);

    var area = currentArea();
    var summary = C.element("p", "ss-rpt-summary", area
      ? t("sheet-rpt-export-target", "Print area: { range }", { range: area.range })
      : t("sheet-rpt-export-needs-area", "Add a print area before exporting a PDF."));
    // A parameterized key must not carry `data-i18n`: the relocalizer would
    // replace the rendered value with the raw template.
    if (!area) summary.setAttribute("data-i18n", "sheet-rpt-export-needs-area");
    wrap.appendChild(summary);

    var status = C.element("p", "ss-rpt-summary", "");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    wrap.appendChild(status);

    var button = C.element("button", "ss-rpt-button", t("sheet-rpt-export-pdf", "Export PDF"));
    button.type = "button";
    button.id = "sheetExportPdfBtn";
    button.setAttribute("data-i18n", "sheet-rpt-export-pdf");
    button.addEventListener("click", function () {
      exportPdf(ctx, status);
    });
    wrap.appendChild(button);
    return wrap;
  }

  window.SheetReportingExport = {
    section: section,
    exportPdf: exportPdf,
    payload: payload,
    currentArea: currentArea,
    rangeParam: rangeParam,
    ENDPOINT: ENDPOINT
  };
})();
