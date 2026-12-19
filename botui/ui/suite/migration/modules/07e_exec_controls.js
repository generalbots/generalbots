"use strict";

/* Execution console — controls (#3135 "Control").
 *
 * Every control sends one request and then re-reads the job: the console never
 * keeps an optimistic state after a failure, because an operator who believes
 * a job is paused when it is not will make the wrong decision.
 *
 *   pause   graceful: the engine finishes the current item, writes the
 *           checkpoint and stops; resume starts from that checkpoint.
 *   cancel  typed confirmation (the job id), resumable target, no data deleted.
 *   retry   bounded per surface/error class, idempotent by item key.
 *   throttle live rate change; the worker applies it within one page.
 *   priority optional surface order (identity first, then mail/files). */

(function (namespace) {
  var M = namespace;
  var exec = M.exec;
  var util = M.execUtil;

  var ACTIVE = ["seeding", "delta", "cutover", "verifying"];
  var PAUSABLE = ACTIVE;
  var throttleTimer = null;

  function q(selector) {
    return document.querySelector(selector);
  }

  function t(key, fallback, params) {
    return M.t(key, fallback, params);
  }

  function busy(name, value) {
    exec.busy[name] = value === true;
    render();
  }

  function isBusy(name) {
    return exec.busy[name] === true;
  }

  /* One paint for every region after a server answer: the shared status line is
   * not the only place the operator looks, and a control that changed state must
   * never be shown with the previous state. */
  function paint() {
    if (M.execRender) M.execRender.render();
    if (M.execControls) M.execControls.render();
    if (M.execErrors) M.execErrors.render();
    if (M.execReport) M.execReport.render();
  }

  function state() {
    return util.jobState();
  }

  function draRunReady() {
    if (M.state.source === "preview") return true;
    if (exec.job && exec.job.bundle_worker === true && exec.job.id === M.state.jobId) {
      return state() === "draft";
    }
    var status = M.state.dryRun && M.state.dryRun.status;
    return status === "ready";
  }

  /* One place that knows how a control failure is reported: the transport
   * described it (02_api.js), the console shows it in the shared status line
   * and re-reads the job so the buttons match reality again. */
  function fail(name, error) {
    busy(name, false);
    if (M.execApi && typeof M.execApi.isStale === "function" && M.execApi.isStale(error)) {
      return Promise.resolve(null);
    }
    M.status(M.execApi.describe(error), "error");
    return M.execStream.reconcile().then(function () {
      paint();
      return null;
    });
  }

  function settle(name, payload, okKey, okFallback, okParams) {
    var job = payload && (payload.job || payload);
    if (job && job.surfaces) {
      util.applySnapshot(job);
      busy(name, false);
      paint();
    } else {
      busy(name, false);
      M.execStream.reconcile().then(paint);
    }
    M.status(t(okKey, okFallback, okParams), "ok");
    return payload;
  }

  function start() {
    if (!draRunReady()) {
      M.status(t("migration-exec-start-blocked",
        "A dry run must pass before the job can start. Open the Dry run tab and run it."), "error");
      return Promise.resolve(null);
    }
    busy("start", true);
    return M.execApi.start({}).then(function (payload) {
      return settle("start", payload, "migration-exec-started", "The job is starting. Progress appears as the worker reports it.");
    }).catch(function (error) { return fail("start", error); });
  }

  function pause() {
    var reasonInput = q("[data-exec-pause-reason]");
    var reason = reasonInput && reasonInput.value ? reasonInput.value.trim() : "";
    busy("pause", true);
    return M.execApi.pause(reason ? { reason: reason } : {}).then(function (payload) {
      return settle("pause", payload, "migration-exec-paused",
        "Pause requested: the worker finishes the current item, writes the checkpoint and stops.");
    }).catch(function (error) { return fail("pause", error); });
  }

  function resume(reviewed) {
    busy("resume", true);
    return M.execApi.resume(reviewed).then(function (payload) {
      return settle("resume", payload, "migration-exec-resumed", "Resume requested from the last checkpoint.");
    }).catch(function (error) { return fail("resume", error); });
  }

  function cancel() {
    var input = q("[data-exec-cancel-confirm]");
    var typed = input && input.value ? input.value.trim() : "";
    var expected = String(M.state.jobId || "");
    if (!typed || typed !== expected) {
      M.status(t("migration-exec-cancel-mismatch",
        "Type the job id ({job}) to confirm the cancel.", { job: expected || "—" }), "error");
      return Promise.resolve(null);
    }
    busy("cancel", true);
    return M.execApi.cancel({ confirm: typed, reason: "" }).then(function (payload) {
      if (input) input.value = "";
      return settle("cancel", payload, "migration-exec-cancelled",
        "Cancel requested. Completed data stays; the job remains resumable.");
    }).catch(function (error) { return fail("cancel", error); });
  }

  function retry() {
    if (exec.job && exec.job.bundle_worker === true) {
      var jobId = M.state.jobId;
      var reviewed = exec.job.retry_review;
      if (exec.job.id !== jobId || !reviewed || isBusy("retry")) return Promise.resolve(null);
      busy("retry", true);
      return M.execApi.retry({ error_classes: ["store-failed"], reviewed: reviewed }).then(function (payload) {
        busy("retry", false);
        if (jobId !== M.state.jobId) return null;
        M.status(t("migration-bundle-retry-staged",
          "{count} items added to the resume review.", { count: M.fmtInt(payload.queued_for_review) }), "ok");
        return M.execStream.connect().then(function () {
          if (jobId === M.state.jobId && M.resumeReview) return M.resumeReview.open();
          return null;
        });
      }).catch(function (error) { return fail("retry", error); });
    }
    var surfaceFilter = exec.filter.surface;
    var surfaces = surfaceFilter === "all" ? null : [surfaceFilter];
    busy("retry", true);
    return M.execApi.retry({ surfaces: surfaces, error_classes: null }).then(function (payload) {
      return settle("retry", payload, "migration-exec-retried",
        "Retry scheduled with the engine backoff. Items are retried by id, so nothing is duplicated.");
    }).catch(function (error) { return fail("retry", error); });
  }

  function clampRate(value) {
    var number = Number(value);
    if (!isFinite(number) || number <= 0) return null;
    var min = exec.throttle.min;
    var max = exec.throttle.max;
    if (min !== null && number < min) number = min;
    if (max !== null && number > max) number = max;
    return Math.round(number);
  }

  function applyThrottle() {
    var input = q("[data-exec-throttle-input]");
    var unit = q("[data-exec-throttle-unit]");
    if (!input) return Promise.resolve(null);
    if (throttleTimer) { clearTimeout(throttleTimer); throttleTimer = null; }
    var rate = clampRate(input.value);
    if (rate === null) {
      M.status(t("migration-exec-throttle-invalid", "Enter a rate greater than zero."), "error");
      return Promise.resolve(null);
    }
    var body = unit && unit.value === "mb" ? { mb_per_second: rate } : { items_per_second: rate };
    busy("throttle", true);
    return M.execApi.throttle(body).then(function (payload) {
      var applied = payload && payload.job && payload.job.throttle ? payload.job.throttle : null;
      if (applied) {
        return settle("throttle", payload, "migration-exec-throttle-applied-rate",
          "Rate limit set to {rate}. The worker applies it within one page.", { rate: rate });
      }
      return settle("throttle", payload, "migration-exec-throttle-applied-generic",
        "Rate limit sent. The worker applies it within one page.");
    }).catch(function (error) { return fail("throttle", error); });
  }

  /* Changing the number is a live action, so the console applies it after a
   * short idle instead of on every keystroke (one request, not one per digit). */
  function throttleChanged() {
    if (throttleTimer) clearTimeout(throttleTimer);
    var scope = M.execApi && typeof M.execApi.scopeKey === "function"
      ? M.execApi.scopeKey()
      : null;
    throttleTimer = setTimeout(function () {
      throttleTimer = null;
      if (scope !== null && M.execApi.scopeKey() !== scope) return;
      applyThrottle();
    }, 600);
  }

  function priorityOrder() {
    var list = q("[data-exec-priority]");
    if (!list) return [];
    var rows = list.querySelectorAll("[data-priority-surface]");
    return Array.prototype.map.call(rows, function (row) {
      return row.getAttribute("data-priority-surface");
    });
  }

  function movePriority(surface, delta) {
    var list = q("[data-exec-priority]");
    if (!list) return;
    var row = list.querySelector('[data-priority-surface="' + surface + '"]');
    if (!row) return;
    var sibling = delta < 0 ? row.previousElementSibling : row.nextElementSibling;
    if (!sibling) return;
    if (delta < 0) list.insertBefore(row, sibling);
    else list.insertBefore(sibling, row);
    renderPriority();
  }

  function applyPriority() {
    busy("priority", true);
    return M.execApi.priority({ order: priorityOrder() }).then(function (payload) {
      return settle("priority", payload, "migration-exec-priority-saved",
        "Surface order saved. The worker picks the next surface from this order.");
    }).catch(function (error) { return fail("priority", error); });
  }

  /* --- rendering ------------------------------------------------------- */

  function setDisabled(selector, disabled, reasonKey, reasonFallback) {
    var button = q(selector);
    if (!button) return;
    button.disabled = disabled;
    if (disabled && reasonKey) button.setAttribute("title", t(reasonKey, reasonFallback));
    else button.removeAttribute("title");
  }

  function renderThrottle() {
    var input = q("[data-exec-throttle-input]");
    var unit = q("[data-exec-throttle-unit]");
    var applied = q("[data-exec-throttle-applied]");
    var throttle = exec.throttle;
    if (input && document.activeElement !== input) {
      var current = throttle.itemsPerSecond;
      if (unit && unit.value === "mb") current = throttle.mbPerSecond;
      if (current !== null && current !== undefined) input.value = String(current);
      if (throttle.min !== null) input.setAttribute("min", String(throttle.min));
      if (throttle.max !== null) input.setAttribute("max", String(throttle.max));
    }
    if (applied) {
      var value = unit && unit.value === "mb" ? throttle.mbPerSecond : throttle.itemsPerSecond;
      applied.textContent = value === null || value === undefined
        ? t("migration-exec-throttle-unset", "No rate limit reported by the engine.")
        : t("migration-exec-throttle-current", "Applied {rate} at {at}", {
          rate: util.fmtRate(value, unit && unit.value === "mb" ? "MB/s" : "items/s"),
          at: util.fmtClock(throttle.appliedAt)
        });
    }
  }

  function renderPriority() {
    var list = q("[data-exec-priority]");
    if (!list) return;
    var order = (exec.job && exec.job.priority) || M.SURFACES;
    var existing = list.querySelectorAll("[data-priority-surface]").length;
    if (existing !== order.length) {
      list.textContent = "";
      order.forEach(function (name) {
        var row = M.el("li", "gb-mig-exec-priority-row");
        row.setAttribute("data-priority-surface", name);
        var label = M.el("span", "", M.surfaceLabel(name));
        var up = M.el("button", "gb-mig-btn", t("migration-exec-priority-up", "Up"));
        up.type = "button";
        up.setAttribute("data-exec-move", name);
        up.setAttribute("data-exec-delta", "-1");
        up.setAttribute("aria-label", t("migration-exec-priority-up-aria", "Move {surface} up", { surface: M.surfaceLabel(name) }));
        var down = M.el("button", "gb-mig-btn", t("migration-exec-priority-down", "Down"));
        down.type = "button";
        down.setAttribute("data-exec-move", name);
        down.setAttribute("data-exec-delta", "1");
        down.setAttribute("aria-label", t("migration-exec-priority-down-aria", "Move {surface} down", { surface: M.surfaceLabel(name) }));
        row.appendChild(label);
        row.appendChild(up);
        row.appendChild(down);
        list.appendChild(row);
      });
    }
  }

  function cancelConfirmValue() {
    var input = q("[data-exec-cancel-confirm]");
    return input && input.value ? input.value.trim() : "";
  }

  function render() {
    var current = state();
    var running = ACTIVE.indexOf(current) !== -1;
    var paused = current === "paused" || current === "pause_requested";
    setDisabled("[data-exec-action=start]", isBusy("start") || running || paused || !draRunReady(),
      "migration-exec-start-blocked",
      "A dry run must pass before the job can start.");
    setDisabled("[data-exec-action=pause]", isBusy("pause") || PAUSABLE.indexOf(current) === -1,
      "migration-exec-pause-unavailable", "Only a running job can be paused.");
    setDisabled("[data-exec-action=resume]", isBusy("resume") || (M.state.source === "preview" ? !paused : !M.state.jobId),
      "migration-exec-resume-unavailable", "Only a paused job can be resumed.");
    var bundleRetry = exec.job && exec.job.bundle_worker === true;
    var canRetry = bundleRetry
      ? (current === "paused" || current === "done") && exec.job.id === M.state.jobId &&
        !!exec.job.retry_review && exec.job.retryable > 0
      : exec.errors.length > 0;
    setDisabled("[data-exec-action=retry]", isBusy("retry") || !canRetry,
      "migration-exec-retry-unavailable", "There is no failed item to retry.");
    setDisabled("[data-exec-throttle-apply]", isBusy("throttle") || !running,
      "migration-exec-throttle-unavailable", "The rate limit can only change while the job runs.");
    var cancelButton = q("[data-exec-action=cancel]");
    if (cancelButton) {
      var mismatch = cancelConfirmValue() !== String(M.state.jobId || "");
      cancelButton.disabled = isBusy("cancel") || (!running && !paused) || mismatch || !M.state.jobId;
    }
    renderThrottle();
    renderPriority();
    if (M.resumeReview) M.resumeReview.reconcile();
  }

  M.execControls = {
    start: start,
    pause: pause,
    resume: resume,
    cancel: cancel,
    retry: retry,
    applyThrottle: applyThrottle,
    throttleChanged: throttleChanged,
    applyPriority: applyPriority,
    movePriority: movePriority,
    render: render,
    isBusy: isBusy,
    dryRunReady: draRunReady
  };
})(window.GBMigration = window.GBMigration || {});
