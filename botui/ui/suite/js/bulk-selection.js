/* #3604 — shared selection scope for table bulk actions.
 *
 * The service accepts explicit ids only, so the UI never invents a set: the
 * user selects rows, sees how many are on this page and how many live on other
 * pages, and a filter change clears the selection until the result is reviewed
 * again. Successful rows leave the selection; denied rows are reported as
 * skipped and failed network chunks stay available for retry. */
"use strict";
(function () {
  if (window.GBBulkSelection) return;

  var DEFAULT_CHUNK = 500;
  var registry = {};

  function t(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    return String(fallback || key).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
      return params && Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    });
  }

  function create(options) {
    var cfg = options || {};
    var selected = new Set();
    var pageIds = [];
    var retryIds = [];
    var lastSubmit = null;
    var body = null;
    var bar = null;
    var countEl = null;
    var selectAllEl = null;

    function byId(id) { return id ? document.getElementById(id) : null; }

    function idFor(checkbox) {
      if (!checkbox) return "";
      var row = checkbox.closest(cfg.row || "tr");
      return (row && row.dataset && row.dataset.id) || checkbox.dataset.id || "";
    }

    function checkboxes() {
      if (!body) return [];
      return Array.prototype.slice.call(body.querySelectorAll(cfg.checkbox || "input.opp-select"));
    }

    function control(name) {
      return bar ? bar.querySelector("[data-bulk-" + name + "]") : null;
    }

    function setText(el, text) {
      if (el) el.textContent = text;
    }

    function visibleSelected() {
      return checkboxes().filter(function (cb) { return cb.checked; }).length;
    }

    function offPageCount() {
      return Math.max(0, selected.size - visibleSelected());
    }

    function updateCount() {
      var off = offPageCount();
      if (!selected.size) {
        setText(countEl, t("bulk-scope-none", "No rows selected"));
      } else if (!off) {
        setText(countEl, t("bulk-scope-page", "{$count} selected on this page", { count: selected.size }));
      } else {
        setText(countEl, t("bulk-scope-mixed", "{$count} selected, {$offPage} outside this page", {
          count: selected.size,
          offPage: off
        }));
      }
    }

    function updateRetry() {
      var retry = control("retry");
      if (!retry) return;
      retry.hidden = retryIds.length === 0;
      retry.disabled = retryIds.length === 0;
      setText(retry, t("bulk-retry-failed", "Retry {$count} failed", { count: retryIds.length }));
    }

    function syncPage() {
      if (!body) return;
      var boxes = checkboxes();
      pageIds = [];
      boxes.forEach(function (cb) {
        var id = idFor(cb);
        if (!id) return;
        pageIds.push(id);
        cb.checked = selected.has(id);
      });
      var checked = visibleSelected();
      if (selectAllEl) {
        selectAllEl.checked = boxes.length > 0 && checked === boxes.length;
        selectAllEl.indeterminate = checked > 0 && checked < boxes.length;
      }
      var selectPageBtn = control("select-page");
      if (selectPageBtn) selectPageBtn.disabled = boxes.length === 0;
      var clearBtn = control("clear");
      if (clearBtn) clearBtn.disabled = selected.size === 0;
      updateCount();
    }

    function announce(text) {
      if (typeof cfg.notice === "function") cfg.notice(text);
    }

    function selectPage() {
      var added = 0;
      checkboxes().forEach(function (cb) {
        var id = idFor(cb);
        if (!id) return;
        if (!selected.has(id)) added++;
        selected.add(id);
      });
      retryIds = [];
      updateRetry();
      syncPage();
      if (added) {
        announce(t("bulk-selected-page", "Selected {$count} rows on this page", { count: added }));
      }
    }

    function clear() {
      var had = selected.size;
      selected.clear();
      retryIds = [];
      updateRetry();
      syncPage();
      if (had) announce(t("bulk-cleared", "Selection cleared"));
    }

    function togglePage(checked) {
      checkboxes().forEach(function (cb) {
        var id = idFor(cb);
        if (!id) return;
        if (checked) selected.add(id);
        else selected.delete(id);
      });
      retryIds = [];
      updateRetry();
      syncPage();
    }

    function onBodyChange(event) {
      var cb = event.target;
      if (!cb || cb.type !== "checkbox" || typeof cb.matches !== "function") return;
      if (!cb.matches(cfg.checkbox || "input.opp-select")) return;
      var id = idFor(cb);
      if (!id) return;
      if (cb.checked) selected.add(id);
      else selected.delete(id);
      syncPage();
    }

    function onBarClick(event) {
      var target = event.target.closest("[data-bulk-select-page], [data-bulk-clear], [data-bulk-retry]");
      if (!target || !bar || !bar.contains(target)) return;
      if (target.hasAttribute("data-bulk-select-page")) selectPage();
      else if (target.hasAttribute("data-bulk-clear")) clear();
      else if (target.hasAttribute("data-bulk-retry")) retry();
    }

    function previewDelete() {
      return t(
        "bulk-preview-delete",
        "Delete {$count} selected records? {$offPage} are outside the current page. This cannot be undone.",
        { count: selected.size, offPage: offPageCount() }
      );
    }

    function summary(result) {
      return t(
        "bulk-result-summary",
        "Succeeded {$succeeded}, skipped {$skipped}, failed {$failed}.",
        {
          succeeded: result.succeeded || 0,
          skipped: result.skipped || 0,
          failed: result.failed || 0
        }
      );
    }

    function runBatched(ids, submit, chunkSize) {
      var queue = (ids || []).slice();
      var size = chunkSize || cfg.chunkSize || DEFAULT_CHUNK;
      var result = { succeeded: 0, skipped: 0, failed: 0, failedIds: [], skippedIds: [] };
      lastSubmit = submit;
      retryIds = [];

      function next() {
        if (!queue.length) return Promise.resolve(result);
        var chunk = queue.splice(0, size);
        return Promise.resolve()
          .then(function () { return submit(chunk); })
          .then(function (res) {
            res = res || {};
            var failed = Array.isArray(res.failed) ? res.failed : [];
            var skipped = Array.isArray(res.skipped) ? res.skipped : [];
            result.succeeded += (Number(res.updated) || 0) + (Number(res.deleted) || 0);
            result.skipped += skipped.length;
            result.failed += failed.length;
            skipped.forEach(function (id) { result.skippedIds.push(id); });
            failed.forEach(function (id) { result.failedIds.push(id); });
            var resolved = new Set(skipped.concat(failed));
            chunk.forEach(function (id) {
              if (!resolved.has(id)) selected.delete(id);
            });
            syncPage();
            return next();
          }, function () {
            result.failed += chunk.length;
            chunk.forEach(function (id) { result.failedIds.push(id); });
            syncPage();
            return next();
          });
      }

      return next().then(function (finalResult) {
        retryIds = finalResult.failedIds.slice();
        updateRetry();
        if (typeof cfg.onResult === "function") cfg.onResult(finalResult);
        return finalResult;
      });
    }

    function retry() {
      if (!retryIds.length || !lastSubmit) return Promise.resolve(null);
      var ids = retryIds.slice();
      return runBatched(ids, lastSubmit);
    }

    function filtersChanged() {
      var had = selected.size;
      selected.clear();
      retryIds = [];
      updateRetry();
      syncPage();
      if (had) {
        announce(t(
          "bulk-scope-filter-cleared",
          "Filters changed. Selection cleared — review the new rows before acting."
        ));
      }
    }

    function bind() {
      body = byId(cfg.body);
      bar = byId(cfg.bar);
      countEl = byId(cfg.count);
      selectAllEl = byId(cfg.selectAll);
      if (body) {
        body.addEventListener("change", onBodyChange);
        if (window.MutationObserver) {
          new MutationObserver(syncPage).observe(body, { childList: true, subtree: true });
        }
      }
      if (bar) bar.addEventListener("click", onBarClick);
      if (selectAllEl) {
        selectAllEl.addEventListener("change", function () {
          togglePage(!!selectAllEl.checked);
        });
      }
      document.addEventListener("htmx:afterSwap", function (event) {
        if (!body || !event.target) return;
        if (event.target === body || event.target.contains(body)) syncPage();
      });
      syncPage();
      updateRetry();
    }

    var api = {
      ids: function () { return Array.from(selected); },
      has: function (id) { return selected.has(id); },
      count: function () { return selected.size; },
      pageIds: function () { return pageIds.slice(); },
      selectPage: selectPage,
      clear: clear,
      filtersChanged: filtersChanged,
      previewDelete: previewDelete,
      summary: summary,
      runBatched: runBatched,
      retry: retry,
      sync: syncPage
    };

    bind();
    return api;
  }

  function get(grid) { return registry[grid] || null; }

  function register(grid, options) {
    var selection = create(Object.assign({}, options, { grid: grid }));
    registry[grid] = selection;
    return selection;
  }

  function filtersChanged(grid) {
    var selection = get(grid);
    if (selection) selection.filtersChanged();
  }

  function clear(grid) {
    var selection = get(grid);
    if (selection) selection.clear();
  }

  window.GBBulkSelection = {
    create: create,
    register: register,
    get: get,
    filtersChanged: filtersChanged,
    clear: clear
  };
})();
