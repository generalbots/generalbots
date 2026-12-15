/* #3807 — quick Print dialog (#print-form).
 *
 * "Refresh preview" is a normal htmx submit that swaps only
 * #print-preview-result, so the chosen orientation and scale stay in place
 * even when the preview fails. "Download PDF" renders through the same
 * /api/sheet/export PDF arm with the form's orientation and scale, so the file
 * matches the preview (page size, row/column metrics and page count).
 */
(function () {
  "use strict";

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function status(message) {
    var node = document.getElementById("print-preview-status");
    if (node) node.textContent = message || "";
  }

  function field(form, name) {
    var node = form.querySelector('[name="' + name + '"]');
    return node ? String(node.value || "").trim() : "";
  }

  function saveBlob(blob, filename) {
    if (window.GBShared && typeof window.GBShared.download === "function") {
      window.GBShared.download(blob, filename);
      return;
    }
    var url = URL.createObjectURL(blob);
    var link = document.createElement("a");
    link.href = url;
    link.download = filename;
    link.rel = "noopener";
    link.style.display = "none";
    document.body.appendChild(link);
    link.click();
    setTimeout(function () {
      link.remove();
      URL.revokeObjectURL(url);
    }, 1500);
  }

  function filename(form) {
    var name = field(form, "filename") || "sheet";
    return name.replace(/\.[^.]+$/, "") + ".pdf";
  }

  function errorNote(form) {
    return form.getAttribute("data-print-error")
      || t("form.print.error", "The preview could not be built. Your settings are kept.");
  }

  function download(button) {
    var form = button.closest("#print-form");
    if (!form) return;
    var payload = {
      id: field(form, "id"),
      format: "pdf",
      orientation: field(form, "orientation"),
      scale: field(form, "scale"),
    };
    button.disabled = true;
    status("");
    fetch("/api/sheet/export", {
      method: "POST",
      credentials: "same-origin",
      headers: { "Content-Type": "application/json", Accept: "application/pdf" },
      body: JSON.stringify(payload),
    })
      .then(function (response) {
        if (!response.ok) throw new Error("export failed");
        return response.blob();
      })
      .then(function (blob) {
        saveBlob(blob, filename(form));
      })
      .catch(function () {
        // The inputs are untouched, so the user can adjust and retry.
        status(errorNote(form));
      })
      .then(function () {
        button.disabled = false;
      });
  }

  document.addEventListener("click", function (event) {
    var button = event.target.closest && event.target.closest("[data-print-download]");
    if (!button) return;
    event.preventDefault();
    download(button);
  });
})();
