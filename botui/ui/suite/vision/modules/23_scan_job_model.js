/* #4001 — layout scan job model.
 *
 * Normalises what `GET /api/vision/layout/jobs/{id}` returns and answers the
 * questions the UI needs: is the job terminal, is it a partial document, which
 * outputs did the server actually return, and which storage record describes
 * the one accepted submission. No DOM and no network here.
 */
(function (global) {
  "use strict";

  var STORAGE_KEY = "gbVisionScanJob";
  var INTENT_TTL_MS = 15 * 60 * 1000;
  var POLL_DELAYS = [600, 1200, 2000, 3200, 4000];

  function isTerminal(status) {
    var value = String(status || "").toLowerCase();
    return value === "completed" || value === "failed";
  }

  function isValidJobId(value) {
    return /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i
      .test(String(value || "").trim());
  }

  function summaryStatus(job) {
    var status = String(job && job.status || "").toLowerCase();
    if (status === "completed" && job.failedPages > 0) return "completed_with_failures";
    if (status === "failed") return "failed";
    if (status === "completed") return "completed";
    if (status === "running") return "running";
    if (status === "queued") return "queued";
    if (status === "expired") return "expired";
    if (status === "read_failed") return "read_failed";
    return "unknown";
  }

  function pageRecord(raw) {
    var source = raw || {};
    var page = Number(source.page);
    return {
      page: Number.isFinite(page) && page > 0 ? page : 0,
      status: String(source.status || "unknown").toLowerCase(),
      blocks: Number(source.blocks) || 0,
      error: source.error ? String(source.error) : ""
    };
  }

  function outputText(value) {
    if (typeof value === "string") return value.trim() ? value : "";
    if (value == null) return "";
    try {
      return JSON.stringify(value, null, 2);
    } catch (error) {
      return "";
    }
  }

  function normalizeJob(raw) {
    var source = raw || {};
    var pages = (Array.isArray(source.pages) ? source.pages : [])
      .map(pageRecord)
      .filter(function (page) { return page.page > 0; })
      .sort(function (a, b) { return a.page - b.page; });
    var failed = pages.filter(function (page) { return page.status === "failed"; });
    var summarisedFailures = Number(source.failed_pages);
    var failedPages = failed.length ||
      (Number.isFinite(summarisedFailures) && summarisedFailures > 0 ? summarisedFailures : 0);
    var outputs = source.outputs && typeof source.outputs === "object" ? source.outputs : {};
    var job = {
      id: source.id ? String(source.id) : "",
      documentId: source.document_id ? String(source.document_id) : "",
      fileName: source.file_name ? String(source.file_name) : "",
      status: String(source.status || "unknown").toLowerCase(),
      pageCount: Number(source.page_count) || pages.length,
      pages: pages,
      failedPages: failedPages,
      failedPageNumbers: failed.map(function (page) { return page.page; }),
      error: source.error ? String(source.error) : "",
      createdAt: source.created_at ? String(source.created_at) : "",
      updatedAt: source.updated_at ? String(source.updated_at) : "",
      outputs: {
        text: outputText(outputs.searchable_text),
        markdown: outputText(outputs.markdown),
        json: outputText(outputs.json)
      }
    };
    job.availableOutputs = ["text", "markdown", "json"].filter(function (name) {
      return Boolean(job.outputs[name]);
    });
    job.complete = job.status === "completed" && job.failedPages === 0;
    job.partial = job.status === "completed" && job.failedPages > 0;
    return job;
  }

  function progress(job) {
    if (!job) return { reported: 0, total: 0 };
    var reported = job.pages.length;
    return { reported: reported, total: Math.max(job.pageCount, reported) };
  }

  function readRecord(storage) {
    if (!storage) return null;
    try {
      var raw = storage.getItem(STORAGE_KEY);
      if (!raw) return null;
      var record = JSON.parse(raw);
      if (!record || typeof record !== "object") return null;
      return record;
    } catch (error) {
      return null;
    }
  }

  function writeRecord(storage, record) {
    if (!storage) return;
    try { storage.setItem(STORAGE_KEY, JSON.stringify(record)); }
    catch (error) { void error; }
  }

  function clearRecord(storage) {
    if (!storage) return;
    try { storage.removeItem(STORAGE_KEY); } catch (error) { void error; }
  }

  function newDocumentId(random) {
    var next = random || Math.random;
    var hex = "";
    for (var index = 0; index < 32; index += 1) {
      hex += Math.floor(next() * 16).toString(16);
    }
    return "scan-" + hex;
  }

  function escapeText(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  global.GBVisionScanJobModel = {
    STORAGE_KEY: STORAGE_KEY,
    INTENT_TTL_MS: INTENT_TTL_MS,
    POLL_DELAYS: POLL_DELAYS,
    isTerminal: isTerminal,
    isValidJobId: isValidJobId,
    summaryStatus: summaryStatus,
    normalizeJob: normalizeJob,
    progress: progress,
    readRecord: readRecord,
    writeRecord: writeRecord,
    clearRecord: clearRecord,
    newDocumentId: newDocumentId,
    escapeText: escapeText
  };
})(typeof window !== "undefined" ? window : this);
