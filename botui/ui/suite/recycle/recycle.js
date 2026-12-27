"use strict";

(function () {
  if (window.GBRecycle) return window.GBRecycle.mount();

  var CONFIRM_SECONDS = 6;
  var currentItems = [];
  var previews = Object.create(null);
  var pending = null;
  var running = false;
  var cancelRequested = false;
  var loading = false;
  var loadSeq = 0;

  var helpers = window.GBRecycleHelpers;
  if (!helpers) {
    console.error("[recycle] helper module missing; the app cannot start.");
    return;
  }
  var t = helpers.t;
  var escapeHtml = helpers.escapeHtml;
  var escapeAttr = helpers.escapeAttr;
  var toast = helpers.toast;
  var postJson = helpers.postJson;
  var itemName = helpers.itemName;
  var setStatus = helpers.setStatus;
  var hideStatus = helpers.hideStatus;
  var confirmDialog = helpers.confirmDialog;

  function render(items) {
    var list = document.getElementById("recycleList");
    if (!list) return;
    if (!items.length) {
      list.innerHTML =
        '<div class="recycle-empty">' + escapeHtml(t("recycle-empty-state", "Trash is empty. 🎉")) + "</div>";
      return;
    }
    var deletedPrefix = t("recycle-deleted-at", "Deleted");
    list.innerHTML = items
      .map(function (item) {
        var name = itemName(item);
        var destination = item.original_path || item.path;
        return (
          '<div class="recycle-item" data-id="' + escapeAttr(item.id) + '">' +
          '<span class="recycle-icon" aria-hidden="true">' +
          (window.GBIcons ? window.GBIcons.html("trash", 16) : "") +
          "</span>" +
          '<div class="recycle-main">' +
          '<span class="recycle-name" title="' + escapeAttr(destination) + '">' + escapeHtml(name) + "</span>" +
          '<span class="recycle-dest" data-dest="' + escapeAttr(item.id) + '">' +
          escapeHtml(t("recycle-restore-to", "Returns to: {path}", { path: destination })) +
          "</span>" +
          "</div>" +
          '<span class="recycle-time">' +
          (item.deleted_at ? escapeHtml(deletedPrefix + " " + item.deleted_at) : "") +
          "</span>" +
          '<button class="recycle-restore" type="button" data-id="' + escapeAttr(item.id) + '">' +
          (window.GBIcons ? window.GBIcons.html("undo", 14) : "") +
          " " + escapeHtml(t("recycle-restore", "Restore")) +
          "</button>" +
          "</div>"
        );
      })
      .join("");
    Array.from(list.querySelectorAll(".recycle-restore")).forEach(function (button) {
      button.addEventListener("click", function () {
        restore(button.dataset.id, button);
      });
    });
  }

  function setEmptyDisabled(disabled) {
    var emptyButton = document.getElementById("recycleEmpty");
    if (emptyButton) emptyButton.disabled = !!disabled;
  }

  function invalidateItems() {
    currentItems = [];
    previews = Object.create(null);
  }

  function denied(error) {
    return error && (error.status === 401 || error.status === 403);
  }

  function accessMessage() {
    return t("error-permission-denied", "You don't have permission to perform this action.");
  }

  function showLoadFailure(error) {
    var message = denied(error) ? accessMessage() : t("recycle-load-failed", "Could not load trash.");
    var list = document.getElementById("recycleList");
    clearPending();
    invalidateItems();
    setEmptyDisabled(true);
    if (list) {
      list.innerHTML =
        '<div class="recycle-empty">' + escapeHtml(message) + "</div>";
    }
    setStatus(message, [
      { label: t("recycle-retry-load", "Retry"), run: load },
    ]);
    if (error && error.message) console.debug("[recycle] load failed", error.message);
  }

  function updatePreviewDom() {
    var list = document.getElementById("recycleList");
    if (!list) return;
    Array.from(list.querySelectorAll(".recycle-dest")).forEach(function (node) {
      var preview = previews[node.dataset.dest];
      if (!preview) return;
      node.textContent = t("recycle-restore-to", "Returns to: {path}", { path: preview.destination });
      node.title = preview.destination;
      if (preview.conflict) {
        var badge = document.createElement("span");
        badge.className = "recycle-conflict";
        badge.textContent = t("recycle-restore-conflict-badge", "Replaces existing");
        node.appendChild(badge);
      }
    });
  }

  function previewFailure(error) {
    setStatus(denied(error) ? accessMessage() :
      t("recycle-preview-failed", "Could not check the restore destination. Refresh and try again."),
      [{ label: t("recycle-retry-load", "Retry"), run: load }]);
  }

  async function loadPreviews(ids) {
    var cache = previews;
    try {
      await helpers.fetchPreviews(ids, cache);
    } catch (error) {
      if (cache === previews && !pending && !running) previewFailure(error);
      return;
    }
    if (cache === previews) updatePreviewDom();
  }

  function load() {
    var list = document.getElementById("recycleList");
    if (!list) return Promise.resolve();
    if (running) return Promise.resolve();
    var seq = ++loadSeq;
    loading = true;
    // A refresh may return a changed list, so an armed countdown must stop
    // before its old ids can be sent to the empty endpoint.
    clearPending();
    hideStatus();
    invalidateItems();
    setEmptyDisabled(true);
    list.innerHTML = '<div class="recycle-empty">' + escapeHtml(t("label-loading", "Loading…")) + "</div>";
    return helpers.listTrash()
      .then(function (items) {
        if (seq !== loadSeq || !list.isConnected) return;
        loading = false;
        if (!Array.isArray(items)) {
          showLoadFailure();
          return;
        }
        currentItems = items;
        previews = Object.create(null);
        render(items);
        setEmptyDisabled(!items.length);
        if (items.length) loadPreviews(items.map(function (item) { return item.id; }));
      })
      .catch(function (err) {
        if (seq !== loadSeq || !list.isConnected) return;
        loading = false;
        showLoadFailure(err);
      });
  }

  async function ensurePreview(id) {
    // Another Drive edit may have occupied this path since listing.
    var cache = Object.create(null);
    await helpers.fetchPreviews([id], cache);
    return cache[id] || null;
  }

  function restore(id, button) {
    var seq = loadSeq;
    if (pending || running || loading) return;
    var item = currentItems.filter(function (candidate) {
      return candidate.id === id;
    })[0];
    if (!item) return;
    ensurePreview(id).then(function (preview) {
      if (seq !== loadSeq || running || pending || !mounted?.isConnected) return;
      var destination = preview ? preview.destination : item.original_path || item.path;
      var name = preview ? preview.name : itemName(item);
      var message;
      if (preview && preview.conflict) {
        message = preview.is_dir
          ? t(
              "recycle-restore-conflict-folder",
              'Restoring "{name}" into {path} will replace files with the same names. The replaced versions stay in file history.',
              { name: name, path: destination },
            )
          : t(
              "recycle-restore-conflict",
              'Restoring "{name}" will replace the current item at {path}. The replaced version stays in file history.',
              { name: name, path: destination },
            );
      } else {
        message = t("recycle-restore-confirm", 'Restore "{name}" to {path}?', { name: name, path: destination });
      }
      confirmDialog(message).then(function (ok) {
        if (seq !== loadSeq || running || pending || !mounted?.isConnected) return;
        if (ok) doRestore(id, button);
      });
    }).catch(function (error) {
      if (seq === loadSeq && !running && !pending && mounted?.isConnected) previewFailure(error);
    });
  }

  function doRestore(id, button) {
    var seq = loadSeq;
    if (button) button.disabled = true;
    postJson("/api/files/trash/restore", { id: id })
      .then(function (result) {
        if (seq !== loadSeq) return;
        if (!result || result.success !== true) throw new Error("Restore not acknowledged");
        toast("recycle-restored", "File restored.", "success");
        load();
      })
      .catch(function (err) {
        if (seq !== loadSeq) return;
        setStatus(denied(err) ? accessMessage() : t("recycle-restore-failed", "Restore failed."),
          [{ label: t("recycle-retry-load", "Retry"), run: load }]);
      })
      .then(function () {
        if (button) button.disabled = false;
      });
  }

  function clearPending() {
    if (pending && pending.timer) window.clearInterval(pending.timer);
    pending = null;
  }

  function cancelEmpty() {
    var wasPending = !!pending;
    clearPending();
    hideStatus();
    setEmptyDisabled(loading || !currentItems.length);
    if (wasPending) {
      document.getElementById("recycleEmpty")?.focus();
      toast("recycle-empty-cancelled", "Empty Trash cancelled. Nothing was deleted.", "info");
    }
  }

  function renderCountdown() {
    if (!pending) return;
    setStatus(
      t("recycle-empty-countdown", "Nothing has been deleted. Emptying in {seconds} s…", {
        seconds: pending.seconds,
      }),
      [
        { label: t("recycle-empty-cancel", "Cancel"), run: cancelEmpty },
        {
          label: t("recycle-empty-now", "Delete now"),
          run: function () {
            var ids = pending ? pending.ids.slice() : [];
            clearPending();
            runEmpty(ids);
          },
        },
      ],
      pending,
    );
  }

  function beginEmptyCountdown() {
    if (running || pending || loading || !currentItems.length) return;
    clearPending();
    var ids = currentItems.map(function (item) { return item.id; });
    if (!ids.length) return;
    var emptyButton = document.getElementById("recycleEmpty");
    if (emptyButton) emptyButton.disabled = true;
    pending = { ids: ids, seconds: CONFIRM_SECONDS - 1 };
    renderCountdown();
    pending.timer = window.setInterval(function () {
      if (!pending) return;
      if (!emptyButton?.isConnected) {
        clearPending();
        return;
      }
      pending.seconds -= 1;
      if (pending.seconds <= 0) {
        var ids = pending.ids.slice();
        clearPending();
        runEmpty(ids);
        return;
      }
      renderCountdown();
    }, 1000);
  }

  function empty() {
    if (running || pending || loading) return;
    if (!currentItems.length) {
      toast("recycle-empty-nothing", "There is nothing to delete.", "info");
      return;
    }
    var confirmedItems = currentItems;
    var origin = document.getElementById("recycleList");
    var count = currentItems.length;
    var question = count === 1
      ? t("recycle-empty-confirm-one", "Permanently delete this item? Nothing is deleted until the countdown ends.")
      : t(
          "recycle-empty-confirm-many",
          "Permanently delete {count} item(s) from the Recycle Bin? Nothing is deleted until the countdown ends.",
          { count: count },
        );
    confirmDialog(question).then(function (ok) {
      if (ok && origin?.isConnected && currentItems === confirmedItems) beginEmptyCountdown();
    });
  }

  function runEmpty(ids) {
    if (running || !ids || !ids.length) return;
    var seq = loadSeq;
    running = true;
    cancelRequested = false;
    var total = ids.length;
    var processed = 0;
    var removed = 0;
    var failures = [];
    var emptyButton = document.getElementById("recycleEmpty");
    if (emptyButton) emptyButton.disabled = true;

    function progress() {
      setStatus(
        t("recycle-empty-progress", "Deleting {done} of {total}…", { done: processed, total: total }),
        [
          {
            label: t("recycle-empty-cancel", "Cancel"),
            run: function () {
              cancelRequested = true;
            },
          },
        ],
        ids,
      );
    }

    function finish() {
      running = false;
      if (emptyButton) emptyButton.disabled = !currentItems.length;
      if (cancelRequested) {
        hideStatus();
        var remaining = Math.max(total - removed, 0);
        toast(
          "recycle-empty-stopped",
          "Stopped. {remaining} item(s) remain in the Recycle Bin.",
          "info",
          { remaining: remaining },
        );
        load();
        return;
      }
      if (failures.length) {
        var failedSet = {};
        failures.forEach(function (id) {
          failedSet[id] = true;
        });
        currentItems = currentItems.filter(function (item) {
          return failedSet[item.id];
        });
        render(currentItems);
        setStatus(
          t("recycle-empty-partial", "{count} item(s) could not be deleted and remain in the Recycle Bin.", {
            count: failures.length,
          }),
          [
            {
              label: t("recycle-empty-retry", "Retry {count} failed", { count: failures.length }),
              run: function () {
                if (seq === loadSeq) runEmpty(failures.slice());
              },
            },
            { label: t("recycle-empty-dismiss", "Dismiss"), run: hideStatus },
          ],
        );
        toast(
          "recycle-empty-partial",
          "{count} item(s) could not be deleted and remain in the Recycle Bin.",
          "warning",
          { count: failures.length },
        );
        return;
      }
      hideStatus();
      toast("recycle-empty-done", "{count} item(s) permanently deleted.", "success", { count: removed });
      load();
    }

    function step(index) {
      if (seq !== loadSeq) return;
      if (!mounted?.isConnected) { running = false; return; }
      if (cancelRequested || index >= total) {
        finish();
        return;
      }
      progress();
      postJson("/api/files/trash/empty", { ids: [ids[index]] })
        .then(function (result) {
          if (result && result.success === true && result.emptied === 1 && !result.failed) removed++;
          else failures.push(ids[index]);
        })
        .catch(function (error) {
          if (seq !== loadSeq) return;
          if (denied(error)) {
            running = false;
            ++loadSeq;
            showLoadFailure(error);
            return;
          }
          failures.push(ids[index]);
        })
        .then(function () {
          processed += 1;
          step(index + 1);
        });
    }

    step(0);
  }

  var mounted;
  function resetView() {
    ++loadSeq;
    clearPending();
    invalidateItems();
    running = loading = false;
    hideStatus();
    setEmptyDisabled(true);
    mounted?.querySelector("#recycleList")?.replaceChildren();
    mounted?.querySelector("#recycleStatus")?.replaceChildren();
  }

  function bootRecycle() {
    var root = document.getElementById("gb-recycle");
    if (!root || mounted === root) return;
    mounted = root;
    resetView();
    var emptyButton = document.getElementById("recycleEmpty");
    if (emptyButton) emptyButton.addEventListener("click", empty);
    var refresh = document.getElementById("recycleRefresh");
    if (refresh) refresh.addEventListener("click", load);
    load();
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", bootRecycle, { once: true });
  } else {
    bootRecycle();
  }

  window.addEventListener("localeChanged", load);
  window.addEventListener("gb:session:cleared", resetView);
  window.addEventListener("gb:session:ready", load);

  window.GBRecycle = { load: load, restore: restore, empty: empty };
  window.GBRecycle.mount = bootRecycle;
})();
