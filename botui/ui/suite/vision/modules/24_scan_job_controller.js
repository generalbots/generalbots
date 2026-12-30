/* #4001 — submission, reattachment and polling for layout scan jobs.
 *
 * One accepted submission per document: the intent (document id) is written
 * before the POST so a reopen, a Refresh or a temporary disconnect adopts the
 * existing job instead of uploading again. A stored job id is read with GET
 * only. Every read carries a generation so a slow answer for a job the user
 * switched away from cannot overwrite the job now selected.
 */
(function (global) {
  "use strict";

  var model = global.GBVisionScanJobModel;
  if (!model) return;

  function createController(env) {
    var settings = env || {};
    var now = settings.now || function () { return Date.now(); };
    var random = settings.random || Math.random;
    var storage = settings.storage || null;
    var doc = settings.document || null;
    var request = settings.request || function (method, url, body) {
      var init = { method: method, headers: { "Content-Type": "application/json" } };
      if (body != null) init.body = JSON.stringify(body);
      return (settings.fetch || global.fetch)(url, init).then(function (response) {
        return response.json().catch(function () { return {}; }).then(function (data) {
          return { ok: response.ok, status: response.status, data: data };
        });
      });
    };
    var timer = settings.timer || {
      set: function (fn, delay) { return global.setTimeout(fn, delay); },
      clear: function (handle) { global.clearTimeout(handle); }
    };
    var state = {
      generation: 0,
      activeJobId: "",
      job: null,
      record: model.readRecord(storage),
      entries: [],
      entriesStatus: "idle",
      status: "idle",
      error: "",
      submittedAt: 0,
      pollHandle: null,
      pollAttempt: 0,
      entriesRequest: 0,
      stopped: false
    };
    var pendingSubmit = null;
    var listeners = [];

    function snapshot() {
      return {
        generation: state.generation,
        activeJobId: state.activeJobId,
        job: state.job,
        record: state.record,
        entries: state.entries.slice(),
        entriesStatus: state.entriesStatus,
        status: state.status,
        error: state.error,
        submittedAt: state.submittedAt
      };
    }

    function emit() {
      listeners.slice().forEach(function (listener) {
        try { listener(snapshot()); } catch (error) { void error; }
      });
    }

    function subscribe(listener) {
      if (typeof listener !== "function") return function () {};
      listeners.push(listener);
      return function () {
        var index = listeners.indexOf(listener);
        if (index !== -1) listeners.splice(index, 1);
      };
    }

    function stopPolling() {
      if (state.pollHandle != null) {
        timer.clear(state.pollHandle);
        state.pollHandle = null;
      }
    }

    function hidden() {
      return Boolean(doc && doc.hidden);
    }

    function schedulePoll() {
      stopPolling();
      if (state.stopped || !state.activeJobId || model.isTerminal(state.status) || hidden()) return;
      if (state.status === "expired" || state.status === "read_failed") return;
      var delay = model.POLL_DELAYS[Math.min(state.pollAttempt, model.POLL_DELAYS.length - 1)];
      state.pollAttempt += 1;
      state.pollHandle = timer.set(function () {
        state.pollHandle = null;
        readActive();
      }, delay);
    }

    function applyJob(raw) {
      var job = model.normalizeJob(raw);
      state.job = job;
      state.status = job.status;
      state.error = "";
      if (!model.isTerminal(job.status)) schedulePoll();
      else {
        stopPolling();
        // A job can finish after the initial history request returned empty.
        listJobs();
      }
      emit();
      return job;
    }

    function readActive() {
      var id = state.activeJobId;
      if (!id || state.stopped) return Promise.resolve(null);
      var generation = ++state.generation;
      return request("GET", "/api/vision/layout/jobs/" + encodeURIComponent(id))
        .then(function (answer) {
          if (generation !== state.generation || id !== state.activeJobId) return null;
          if (answer.status === 404) {
            state.status = "expired";
            state.job = null;
            state.error = "";
            stopPolling();
            emit();
            return null;
          }
          if (!answer.ok) {
            state.status = "read_failed";
            state.job = null;
            stopPolling();
            emit();
            return null;
          }
          return applyJob(answer.data);
        })
        .catch(function () {
          if (generation !== state.generation || id !== state.activeJobId) return null;
          state.status = "read_failed";
          state.job = null;
          stopPolling();
          emit();
          return null;
        });
    }

    function listJobs() {
      var token = ++state.entriesRequest;
      state.entriesStatus = "loading";
      emit();
      return request("GET", "/api/vision/layout/jobs")
        .then(function (answer) {
          if (token !== state.entriesRequest) return null;
          if (!answer.ok) {
            state.entriesStatus = "failed";
            emit();
            return null;
          }
          var items = Array.isArray(answer.data) ? answer.data : (answer.data.items || []);
          state.entries = Array.isArray(items) ? items.map(model.normalizeJob) : [];
          state.entriesStatus = "ready";
          emit();
          return state.entries;
        })
        .catch(function () {
          if (token !== state.entriesRequest) return null;
          state.entriesStatus = "failed";
          emit();
          return null;
        });
    }

    function adoptByDocumentId() {
      var record = state.record;
      if (!record || !record.document_id || record.job_id) return Promise.resolve(false);
      var generation = state.generation;
      return listJobs().then(function (entries) {
        if (generation !== state.generation || state.record !== record) return false;
        if (!entries) return false;
        var match = entries.filter(function (entry) {
          return entry.documentId === record.document_id;
        })[0];
        if (!match) return false;
        record.job_id = match.id;
        record.file_name = record.file_name || match.fileName;
        state.record = record;
        model.writeRecord(storage, record);
        state.activeJobId = match.id;
        state.pollAttempt = 0;
        applyJob(match);
        // The list carries a summary only: read the detail so a job that
        // finished while the page was away still returns its outputs.
        return readActive().then(function () { return true; });
      });
    }

    function startSubmission(prepared) {
      if (!prepared) return Promise.resolve(null);
      stopPolling();
      state.activeJobId = "";
      state.job = null;
      var documentId = model.newDocumentId(random);
      var record = {
        document_id: documentId,
        file_name: prepared.file_name || "",
        submitted_at: now()
      };
      state.record = record;
      state.submittedAt = record.submitted_at;
      state.status = "submitting";
      model.writeRecord(storage, record);
      emit();
      var body = {
        file_name: prepared.file_name || "vision-document",
        mime_type: prepared.mime_type || "application/octet-stream",
        data_base64: prepared.data_base64 || "",
        document_id: documentId,
        options: prepared.options || { ocr: true, tables: true, formulas: false, max_pages: 20 }
      };
      pendingSubmit = request("POST", "/api/vision/layout", body)
        .then(function (answer) {
          pendingSubmit = null;
          if (!answer.ok || !answer.data || !answer.data.job_id) {
            state.status = "submit_failed";
            state.error = "submit_failed";
            emit();
            return { ok: false, status: answer.status };
          }
          record.job_id = String(answer.data.job_id);
          state.record = record;
          model.writeRecord(storage, record);
          state.activeJobId = record.job_id;
          state.status = "queued";
          emit();
          return readActive().then(function () {
            return { ok: true, jobId: record.job_id };
          });
        })
        .catch(function () {
          pendingSubmit = null;
          state.status = "submit_unknown";
          state.error = "submit_unknown";
          emit();
          return { ok: false, status: 0 };
        });
      return pendingSubmit;
    }

    function submit(prepared) {
      if (pendingSubmit) return pendingSubmit;
      var generation = state.generation;
      // An unconfirmed intent (the POST was sent but the answer was lost) is
      // matched against the recent list first, so a retry of the same action
      // cannot create a second job. A stored *accepted* job is deliberately
      // not reused here: choosing a file is an explicit new scan.
      if (state.record && state.record.document_id && !state.record.job_id) {
        return adoptByDocumentId().then(function (adopted) {
          if (generation !== state.generation) return null;
          if (adopted) return { adopted: true, job: state.job };
          return startSubmission(prepared);
        });
      }
      return startSubmission(prepared);
    }

    function reattach(jobId) {
      var id = String(jobId || "").trim();
      if (!model.isValidJobId(id)) {
        state.status = "invalid_id";
        state.error = "invalid_id";
        emit();
        return Promise.resolve(null);
      }
      stopPolling();
      state.activeJobId = id;
      state.job = null;
      state.status = "queued";
      state.error = "";
      state.pollAttempt = 0;
      var record = state.record || {};
      record.job_id = id;
      record.submitted_at = record.submitted_at || now();
      state.record = record;
      model.writeRecord(storage, record);
      emit();
      return readActive();
    }

    function resume(initialJobId) {
      var record = model.readRecord(storage) || state.record;
      state.record = record;
      if (initialJobId && model.isValidJobId(initialJobId)) return reattach(initialJobId);
      if (record && record.job_id) return reattach(record.job_id);
      if (record && record.document_id) {
        state.submittedAt = Number(record.submitted_at) || 0;
        state.status = "waiting";
        emit();
        return adoptByDocumentId().then(function (adopted) {
          if (adopted) return state.job;
          if (state.submittedAt && now() - state.submittedAt > model.INTENT_TTL_MS) {
            state.status = "expired";
            emit();
          }
          return null;
        });
      }
      return Promise.resolve(null);
    }

    function retryStatus() {
      if (!state.activeJobId) {
        if (state.record && state.record.document_id && !state.record.job_id) {
          state.status = "waiting";
          emit();
          return adoptByDocumentId().then(function (adopted) {
            return adopted ? state.job : null;
          });
        }
        return Promise.resolve(null);
      }
      state.pollAttempt = 0;
      state.status = "queued";
      emit();
      return readActive();
    }

    function newScan() {
      stopPolling();
      model.clearRecord(storage);
      state.activeJobId = "";
      state.job = null;
      state.record = null;
      state.status = "idle";
      state.error = "";
      state.submittedAt = 0;
      state.pollAttempt = 0;
      state.generation += 1;
      emit();
    }

    function onVisible() {
      if (state.stopped) return;
      if (hidden()) {
        stopPolling();
        return;
      }
      if ((state.status === "waiting" || state.status === "submit_unknown") &&
          state.record && state.record.document_id && !state.record.job_id) {
        adoptByDocumentId();
        return;
      }
      if (state.activeJobId && !model.isTerminal(state.status) &&
          state.status !== "expired" && state.status !== "read_failed") {
        state.pollAttempt = 0;
        readActive();
      }
    }

    return {
      state: snapshot,
      subscribe: subscribe,
      submit: submit,
      resume: resume,
      reattach: reattach,
      retryStatus: retryStatus,
      newScan: newScan,
      refresh: readActive,
      loadRecent: listJobs,
      onVisible: onVisible,
      stop: function () {
        state.stopped = true;
        stopPolling();
      }
    };
  }

  global.GBVisionScanJob = { createController: createController };
})(typeof window !== "undefined" ? window : this);
