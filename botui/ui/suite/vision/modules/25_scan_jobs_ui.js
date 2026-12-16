/* #4001 — "Scan document" and "Recent document jobs" for the Vision app.
 *
 * Reopens a multi-page scan by job ID without resubmitting it, shows every
 * page the server reported, names the pages that failed and offers text,
 * Markdown or JSON only when the job actually returned them.
 */
(function (global) {
  "use strict";

  var model = global.GBVisionScanJobModel;
  var factory = global.GBVisionScanJob;
  if (!model || !factory) return;

  function t(key, fallback, params) {
    var text;
    try {
      text = global.gbT ? global.gbT(key, fallback, params) : fallback;
    } catch (error) {
      text = fallback;
    }
    if (text == null || text === "") text = fallback;
    Object.keys(params || {}).forEach(function (name) {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  }

  var LABELS = {
    queued: ["vision-scan-status-queued", "Queued"],
    running: ["vision-scan-status-running", "Scanning pages"],
    completed: ["vision-scan-status-completed", "Scan completed"],
    completed_with_failures: ["vision-scan-complete-with-failures", "Completed with failed pages"],
    failed: ["vision-scan-status-failed", "Scan failed"],
    expired: ["vision-scan-status-expired", "No longer available"],
    read_failed: ["vision-scan-status-read-failed", "Status unavailable"],
    waiting: ["vision-scan-status-waiting", "Waiting for the job"],
    submitting: ["vision-scan-status-submitting", "Submitting…"],
    submit_failed: ["vision-scan-status-submit-failed", "Submission failed"],
    submit_unknown: ["vision-scan-status-submit-unknown", "Submission not confirmed"],
    invalid_id: ["vision-scan-status-invalid-id", "Invalid job ID"],
    idle: ["vision-scan-status-unknown", "Not recorded"],
    unknown: ["vision-scan-status-unknown", "Not recorded"]
  };
  var PAGE_LABELS = {
    completed: ["vision-scan-page-status-completed", "Text layer"],
    ocr_completed: ["vision-scan-page-status-ocr-completed", "OCR"],
    failed: ["vision-scan-page-status-failed", "Failed"],
    unknown: ["vision-scan-status-unknown", "Not recorded"]
  };
  var OUTPUT_KEYS = {
    text: ["vision-scan-output-text", "Text"],
    markdown: ["vision-scan-output-markdown", "Markdown"],
    json: ["vision-scan-output-json", "JSON"]
  };

  function label(table, status) {
    var entry = table[status] || table.unknown;
    return t(entry[0], entry[1]);
  }

  function tone(status) {
    if (status === "completed") return "success";
    if (status === "completed_with_failures" || status === "running" ||
        status === "waiting" || status === "submitting") return "warn";
    if (status === "failed" || status === "expired" || status === "read_failed" ||
        status === "submit_failed" || status === "invalid_id") return "danger";
    return "idle";
  }

  function statusOf(state) {
    if (state.job) return model.summaryStatus(state.job);
    return LABELS[state.status] ? state.status : "unknown";
  }

  function pill(status) {
    return '<span class="status-pill ' + tone(status) + '">' + label(LABELS, status) + "</span>";
  }

  function formatTime(value) {
    if (!value) return "";
    var date = new Date(value);
    if (isNaN(date.getTime())) return String(value);
    try { return date.toLocaleString(); } catch (error) { return value; }
  }

  function copyText(text, announce) {
    if (global.navigator && global.navigator.clipboard &&
        typeof global.navigator.clipboard.writeText === "function") {
      global.navigator.clipboard.writeText(text)
        .then(function () { announce(true); })
        .catch(function () { announce(false); });
      return;
    }
    var helper = global.document.createElement("textarea");
    helper.value = text;
    helper.setAttribute("readonly", "true");
    helper.style.position = "fixed";
    helper.style.opacity = "0";
    global.document.body.appendChild(helper);
    helper.select();
    var copied = false;
    try { copied = global.document.execCommand("copy"); } catch (error) { copied = false; }
    global.document.body.removeChild(helper);
    announce(copied);
  }

  function renderPages(job) {
    var pages = job.pages || [];
    var progress = model.progress(job);
    var html = '<div class="scan-progress"><span>' +
      t("vision-scan-pages", "{reported} of {total} pages", progress) + "</span>";
    if (job.failedPages > 0) {
      html += ' <span class="scan-failed-count">' + t(
        "vision-scan-failed-pages",
        "Failed pages: {pages}",
        { pages: job.failedPageNumbers.join(", ") }
      ) + "</span>";
    }
    html += "</div>";
    if (!pages.length) return html;
    html += '<ul class="scan-page-list" aria-label="' +
      model.escapeText(t("vision-scan-pages-heading", "Pages")) + '">';
    pages.forEach(function (page) {
      var pageStatus = PAGE_LABELS[page.status] ? page.status : "unknown";
      html += '<li class="scan-page" data-page="' + page.page + '">' +
        '<span class="scan-page-number">' + t("vision-scan-page", "Page {page}", { page: page.page }) + "</span>" +
        '<span class="status-pill ' + tone(pageStatus) + '">' + label(PAGE_LABELS, pageStatus) + "</span>" +
        '<span class="scan-page-blocks">' +
        t("vision-scan-page-blocks", "{count} block(s)", { count: page.blocks }) + "</span>" +
        (page.error ? '<span class="scan-page-error">' + model.escapeText(page.error) + "</span>" : "") +
        "</li>";
    });
    return html + "</ul>";
  }

  function renderOutputs(job) {
    var names = job.availableOutputs || [];
    if (!names.length) {
      return '<p class="scan-outputs-empty">' +
        t("vision-scan-no-outputs", "No text, Markdown or JSON was returned for this job yet.") + "</p>";
    }
    return '<div class="scan-outputs">' +
      '<div class="scan-output-tabs" role="tablist">' +
      names.map(function (name, index) {
        return '<button type="button" role="tab" class="tab scan-output-tab' +
          (index === 0 ? " active" : "") + '" data-output="' + name + '" aria-selected="' +
          (index === 0 ? "true" : "false") + '">' + label(OUTPUT_KEYS, name) + "</button>";
      }).join("") + "</div>" +
      names.map(function (name, index) {
        return '<pre class="scan-output" data-output="' + name + '" role="tabpanel"' +
          (index === 0 ? "" : " hidden") + ">" + model.escapeText(job.outputs[name]) + "</pre>";
      }).join("") +
      '<div class="scan-output-actions"><button type="button" class="btn btn-sm" id="visionScanCopy">' +
      t("vision-scan-copy", "Copy") + "</button></div></div>";
  }

  function renderJob(state) {
    var status = statusOf(state);
    var job = state.job;
    var html = "";
    if (job) {
      html += '<div class="scan-head"><strong class="scan-file">' +
        model.escapeText(job.fileName || t("vision-scan-untitled", "Document")) + "</strong>" +
        pill(status) + "</div>";
      html += '<p class="scan-job-id"><code>' +
        t("vision-scan-job-id", "Job {id}", { id: model.escapeText(job.id) }) + "</code></p>";
      html += renderPages(job);
      if (job.partial) {
        html += '<p class="scan-warning" role="status" aria-live="polite">' +
          t("vision-scan-partial", "Some pages failed. The outputs below cover only the pages that succeeded; this document is not complete.") +
          "</p>";
      }
      if (job.error) {
        html += '<p class="scan-error" role="status" aria-live="polite">' +
          model.escapeText(job.error) + "</p>";
      }
      if (job.status === "completed") html += renderOutputs(job);
      return html;
    }
    if (state.status === "expired") {
      var expiredKey = state.activeJobId ? "vision-scan-expired" : "vision-scan-status-expired";
      html += '<p class="scan-error" role="status" aria-live="polite">' +
        (state.activeJobId
          ? t(expiredKey, "Job {id} is no longer available.", { id: model.escapeText(state.activeJobId) })
          : t(expiredKey, "No longer available")) + "</p>" +
        '<p class="scan-hint">' + t("vision-scan-expired-hint",
          "The server keeps a bounded number of document jobs in memory and drops them on restart or when the queue fills. Nothing was reprocessed automatically; choose New scan to upload the document again.") + "</p>";
      return html;
    }
    if (state.status === "read_failed") {
      return '<p class="scan-error" role="status" aria-live="polite">' +
        t("vision-scan-read-failed", "The job status could not be read. No new submission was made.") + "</p>";
    }
    if (state.status === "waiting") {
      return '<p class="scan-hint">' + t("vision-scan-waiting-hint",
        "The submission is still being confirmed. This page keeps checking the job list without uploading the file again.") + "</p>";
    }
    if (state.status === "submit_unknown") {
      return '<p class="scan-error" role="status" aria-live="polite">' +
        t("vision-scan-submit-unknown-hint",
          "The network dropped before the server confirmed the job. It may still be running; Retry status checks the recent jobs without uploading again.") + "</p>";
    }
    if (state.status === "submit_failed" || state.status === "invalid_id") {
      return '<p class="scan-error" role="status" aria-live="polite">' + label(LABELS, state.status) + "</p>";
    }
    return "";
  }

  function renderEntries(state) {
    var entries = state.entries || [];
    if (state.entriesStatus === "failed") {
      return '<p class="scan-error">' + t("vision-scan-recent-failed", "Could not load recent document jobs.") + "</p>";
    }
    if (!entries.length) {
      return '<p class="scan-hint">' + t("vision-scan-empty", "No document scans recorded.") + "</p>";
    }
    return '<ul class="scan-job-list" role="list">' + entries.map(function (entry) {
      var selected = state.activeJobId && String(entry.id) === String(state.activeJobId);
      var status = model.summaryStatus(entry);
      return '<li class="scan-job-row">' +
        '<button type="button" class="scan-job-button' + (selected ? " selected" : "") +
        '" data-job-id="' + model.escapeText(entry.id) + '" aria-pressed="' +
        (selected ? "true" : "false") + '">' +
        '<span class="scan-job-name">' + model.escapeText(entry.fileName || entry.id) + "</span>" +
        '<span class="scan-job-meta">' + pill(status) + " · " +
        t("vision-scan-total-pages", "{count} page(s)", { count: Math.max(entry.pageCount, entry.pages.length) }) +
        (entry.failedPages ? " · " + t("vision-scan-failed-count", "{count} failed", { count: entry.failedPages }) : "") +
        (entry.createdAt ? " · " + formatTime(entry.createdAt) : "") +
        "</span></button></li>";
    }).join("") + "</ul>";
  }

  function mount(options) {
    var settings = options || {};
    var doc = settings.document || global.document;
    if (!doc) return null;
    var panel = doc.getElementById("visionScanPanel");
    if (!panel) return null;
    if (global.__visionScanController &&
        typeof global.__visionScanController.stop === "function") {
      global.__visionScanController.stop();
    }
    var els = {
      panel: panel,
      button: doc.getElementById("btnScanDocument"),
      input: doc.getElementById("visionScanInput"),
      newButton: doc.getElementById("btnScanNew"),
      status: doc.getElementById("visionScanStatus"),
      result: doc.getElementById("visionScanResult"),
      entries: doc.getElementById("visionScanJobs"),
      reopen: doc.getElementById("visionScanReopen"),
      reopenInput: doc.getElementById("visionScanJobInput"),
      retry: doc.getElementById("visionScanRetry")
    };
    var selectedOutput = "";
    var lastJobId = "";
    var lastEntriesHtml = "";
    var controller = factory.createController({
      fetch: settings.fetch || (global.fetch ? global.fetch.bind(global) : null),
      storage: settings.storage || global.sessionStorage,
      document: doc,
      random: settings.random,
      now: settings.now,
      request: settings.request,
      timer: settings.timer
    });

    function toast(message, type) {
      if (typeof settings.toast === "function") {
        settings.toast(message, type || "success");
        return;
      }
      var host = doc.getElementById("toast");
      if (!host) return;
      host.textContent = message;
      host.className = "toast " + (type || "success") + " show";
      global.setTimeout(function () { host.classList.remove("show"); }, 3000);
    }

    function render(state) {
      if (String(state.activeJobId || "") !== lastJobId) {
        lastJobId = String(state.activeJobId || "");
        selectedOutput = "";
      }
      var status = statusOf(state);
      if (els.status) {
        els.status.textContent = state.job
          ? label(LABELS, status)
          : (state.status === "idle" ? "" : label(LABELS, status));
      }
      if (els.result) {
        els.result.innerHTML = renderJob(state);
        els.result.hidden = !els.result.innerHTML;
        var tabs = els.result.querySelectorAll(".scan-output-tab");
        Array.prototype.forEach.call(tabs, function (tab) {
          tab.addEventListener("click", function () {
            selectedOutput = tab.getAttribute("data-output") || "";
            Array.prototype.forEach.call(tabs, function (other) {
              var on = other === tab;
              other.classList.toggle("active", on);
              other.setAttribute("aria-selected", on ? "true" : "false");
            });
            Array.prototype.forEach.call(els.result.querySelectorAll(".scan-output"), function (pane) {
              pane.hidden = pane.getAttribute("data-output") !== selectedOutput;
            });
          });
        });
        var copy = doc.getElementById("visionScanCopy");
        if (copy) copy.addEventListener("click", function () {
          var job = state.job;
          var name = selectedOutput || (job && job.availableOutputs[0]);
          if (!job || !name) return;
          copyText(job.outputs[name] || "", function (ok) {
            toast(ok ? t("vision-scan-copied", "Copied to clipboard")
              : t("vision-scan-copy-failed", "Could not copy the output"));
          });
        });
      }
      if (els.entries) {
        var entriesHtml = renderEntries(state);
        if (entriesHtml !== lastEntriesHtml) {
          lastEntriesHtml = entriesHtml;
          var active = doc.activeElement;
          var focusedJobId = active && active.getAttribute ? active.getAttribute("data-job-id") : "";
          els.entries.innerHTML = entriesHtml;
          Array.prototype.forEach.call(els.entries.querySelectorAll("[data-job-id]"), function (row) {
            row.addEventListener("click", function () {
              controller.reattach(row.getAttribute("data-job-id"));
            });
          });
          if (focusedJobId) {
            var restored = els.entries.querySelector('[data-job-id="' + focusedJobId + '"]');
            if (restored) restored.focus({ preventScroll: true });
          }
        }
      }
      if (els.retry) {
        els.retry.hidden = !(state.status === "expired" || state.status === "read_failed" ||
          state.status === "submit_unknown" || state.status === "waiting");
      }
      if (els.newButton) {
        els.newButton.hidden = !(state.job || state.status === "expired" ||
          state.status === "waiting" || state.status === "submit_unknown" ||
          state.status === "submit_failed");
      }
    }

    controller.subscribe(render);

    if (els.button && els.input) {
      els.button.addEventListener("click", function () { els.input.click(); });
      els.input.addEventListener("change", function (event) {
        var file = event.target.files && event.target.files[0];
        if (!file) return;
        var declared = file.type || "";
        var named = /\.(pdf|png|jpe?g|gif|webp|tiff?)$/i.test(file.name || "");
        if (!/^(application\/pdf|image\/(png|jpeg|gif|webp|tiff?))$/.test(declared) && !named) {
          toast(t("vision-scan-file-type",
            "Choose a PDF or an image (PNG, JPEG, GIF, WEBP, TIFF)."), "error");
          return;
        }
        if (file.size > 32 * 1024 * 1024) {
          toast(t("vision-scan-file-size", "File too large (max. 32 MB)."), "error");
          return;
        }
        if (els.status) els.status.textContent = t("vision-scan-reading", "Reading the file…");
        var reader = new global.FileReader();
        reader.onload = function () {
          var url = String(reader.result || "");
          var comma = url.indexOf(",");
          controller.submit({
            file_name: file.name,
            mime_type: file.type,
            data_base64: comma >= 0 ? url.slice(comma + 1) : url
          });
        };
        reader.onerror = function () {
          if (els.status) els.status.textContent = "";
          toast(t("vision-scan-file-read-failed", "Could not read the file."), "error");
        };
        reader.readAsDataURL(file);
        if (els.input) els.input.value = "";
      });
    }
    if (els.newButton) els.newButton.addEventListener("click", function () {
      controller.newScan();
      if (els.button) els.button.focus();
    });
    if (els.reopen && els.reopenInput) {
      els.reopen.addEventListener("click", function () {
        var id = els.reopenInput.value || "";
        if (!model.isValidJobId(id)) {
          toast(t("vision-scan-invalid-id", "Invalid job ID"), "error");
          return;
        }
        controller.reattach(id);
      });
      els.reopenInput.addEventListener("keydown", function (event) {
        if (event.key === "Enter") {
          event.preventDefault();
          els.reopen.click();
        }
      });
    }
    if (els.retry) els.retry.addEventListener("click", function () { controller.retryStatus(); });
    if (doc.addEventListener) {
      if (global.__visionScanVisibility) {
        doc.removeEventListener("visibilitychange", global.__visionScanVisibility);
      }
      global.__visionScanVisibility = function () { controller.onVisible(); };
      doc.addEventListener("visibilitychange", global.__visionScanVisibility);
    }

    var params = new global.URLSearchParams(global.location ? global.location.search : "");
    var initial = params.get("job") || "";
    if (!initial && global.location && /(?:^|[#&])job=/.test(global.location.hash || "")) {
      initial = decodeURIComponent((global.location.hash.split("job=")[1] || "").split("&")[0]);
    }
    controller.resume(initial);
    controller.loadRecent();
    global.__visionScanController = controller;
    return controller;
  }

  if (global.document) {
    if (global.document.readyState === "loading") {
      global.document.addEventListener("DOMContentLoaded", function () { mount(); });
    } else {
      mount();
    }
  }

  global.GBVisionScanJobs = { mount: mount, renderJob: renderJob, renderEntries: renderEntries };
})(typeof window !== "undefined" ? window : this);
