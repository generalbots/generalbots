"use strict";

(function () {
  if (window.GBRecycle) return;

  var CONFIRM_SECONDS = 6;
  var currentItems = [];
  var previews = {};
  var pending = null;
  var running = false;
  var cancelRequested = false;

  function t(key, fallback, params) {
    if (window.gbT) return window.gbT(key, fallback, params);
    if (!params) return fallback;
    return String(fallback).replace(/\{\s*\$?([^{}]+?)\s*\}/g, function (token, name) {
      return Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token;
    });
  }

  function escapeHtml(value) {
    if (window.GBShared && window.GBShared.html) return window.GBShared.html.escape(value);
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function escapeAttr(value) {
    return escapeHtml(value);
  }

  function toast(key, fallback, kind, params) {
    if (window.GBToasts && window.GBToasts.show) {
      window.GBToasts.show(t("recycle-title", "Recycle Bin"), t(key, fallback, params), kind);
    }
  }

  function postJson(url, body) {
    return fetch(url, {
      method: "POST",
      headers: { "Content-Type": "application/json", Accept: "application/json" },
      credentials: "same-origin",
      body: JSON.stringify(body || {}),
    }).then(function (response) {
      return response
        .json()
        .catch(function () {
          return {};
        })
        .then(function (data) {
          if (response.ok) return data;
          var message =
            data && (data.error || data.message)
              ? String(data.error || data.message)
              : "HTTP " + response.status;
          var error = new Error(message);
          error.status = response.status;
          error.data = data;
          throw error;
        });
    });
  }

  function itemName(item) {
    var path = item.original_path || item.path || "";
    var parts = path.replace(/\/+$/, "").split("/");
    return parts[parts.length - 1] || path;
  }

  function setStatus(text, actions) {
    var region = document.getElementById("recycleStatus");
    if (!region) return;
    region.hidden = false;
    region.textContent = "";
    var label = document.createElement("span");
    label.className = "recycle-status-text";
    label.textContent = text;
    region.appendChild(label);
    (actions || []).forEach(function (action) {
      var button = document.createElement("button");
      button.type = "button";
      button.className = "recycle-status-action";
      button.textContent = action.label;
      button.addEventListener("click", action.run);
      region.appendChild(button);
    });
  }

  function hideStatus() {
    var region = document.getElementById("recycleStatus");
    if (!region) return;
    region.hidden = true;
    region.textContent = "";
  }

  function confirmDialog(message) {
    return new Promise(function (resolve) {
      if (window.GBModal && typeof window.GBModal.confirm === "function") {
        try {
          window.GBModal.confirm(
            message,
            t("recycle-title", "Recycle Bin"),
            function () {
              resolve(true);
            },
            function () {
              resolve(false);
            },
          );
          return;
        } catch (err) {
          console.debug("[recycle] modal unavailable", err);
        }
      }
      resolve(window.confirm ? window.confirm(message) : false);
    });
  }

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

  function loadPreviews(ids) {
    if (!ids.length) return Promise.resolve();
    return postJson("/api/files/trash/preview", { ids: ids })
      .then(function (rows) {
        if (!Array.isArray(rows)) return;
        rows.forEach(function (row) {
          if (row && row.id) previews[row.id] = row;
        });
        updatePreviewDom();
      })
      .catch(function (err) {
        console.debug("[recycle] restore preview unavailable", err);
      });
  }

  function load() {
    var list = document.getElementById("recycleList");
    if (!list) return Promise.resolve();
    if (!running && !pending) hideStatus();
    list.innerHTML = '<div class="recycle-empty">' + escapeHtml(t("label-loading", "Loading…")) + "</div>";
    return fetch("/api/files/trash?scope=user&_=" + Date.now(), {
      headers: { Accept: "application/json" },
      credentials: "same-origin",
    })
      .then(function (response) {
        if (response.ok) return response.json();
        return response
          .json()
          .catch(function () {
            return {};
          })
          .then(function (body) {
            var message =
              body && (body.error || body.message)
                ? String(body.error || body.message)
                : t("recycle-load-failed", "Could not load trash.") + " (HTTP " + response.status + ")";
            throw new Error(message);
          });
      })
      .then(function (items) {
        if (!Array.isArray(items)) {
          list.innerHTML =
            '<div class="recycle-empty">' + escapeHtml(t("recycle-load-failed", "Could not load trash.")) + "</div>";
          return;
        }
        currentItems = items;
        previews = {};
        render(items);
        if (items.length) loadPreviews(items.map(function (item) { return item.id; }));
      })
      .catch(function (err) {
        list.innerHTML =
          '<div class="recycle-empty">' + escapeHtml(t("recycle-load-failed", "Could not load trash.")) + "</div>";
        if (err && err.message) console.debug("[recycle] load failed", err.message);
      });
  }

  function ensurePreview(id) {
    if (previews[id]) return Promise.resolve(previews[id]);
    return postJson("/api/files/trash/preview", { ids: [id] })
      .then(function (rows) {
        if (Array.isArray(rows) && rows[0]) previews[id] = rows[0];
        return previews[id] || null;
      })
      .catch(function () {
        return null;
      });
  }

  function restore(id, button) {
    var item = currentItems.filter(function (candidate) {
      return candidate.id === id;
    })[0];
    if (!item) return;
    ensurePreview(id).then(function (preview) {
      var destination = preview ? preview.destination : item.original_path || item.path;
      var name = preview ? preview.name : itemName(item);
      var message = preview && preview.conflict
        ? t(
            "recycle-restore-conflict",
            'Restoring "{name}" will replace the current item at {path}. The replaced version stays in file history.',
            { name: name, path: destination },
          )
        : t("recycle-restore-confirm", 'Restore "{name}" to {path}?', { name: name, path: destination });
      confirmDialog(message).then(function (ok) {
        if (ok) doRestore(id, button);
      });
    });
  }

  function doRestore(id, button) {
    if (button) button.disabled = true;
    postJson("/api/files/trash/restore", { id: id })
      .then(function () {
        toast("recycle-restored", "File restored.", "success");
        load();
      })
      .catch(function (err) {
        toast("recycle-restore-failed", (err && err.message) || t("recycle-restore-failed", "Restore failed."), "error");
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
    var emptyButton = document.getElementById("recycleEmpty");
    if (emptyButton) emptyButton.disabled = false;
    if (wasPending) {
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
    );
  }

  function beginEmptyCountdown() {
    if (running || pending) return;
    clearPending();
    var emptyButton = document.getElementById("recycleEmpty");
    if (emptyButton) emptyButton.disabled = true;
    pending = { ids: currentItems.map(function (item) { return item.id; }), seconds: CONFIRM_SECONDS - 1 };
    renderCountdown();
    pending.timer = window.setInterval(function () {
      if (!pending) return;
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
    if (running) return;
    if (!currentItems.length) {
      toast("recycle-empty-nothing", "There is nothing to delete.", "info");
      return;
    }
    var count = currentItems.length;
    var question = count === 1
      ? t("recycle-empty-confirm-one", "Permanently delete this item? Nothing is deleted until the countdown ends.")
      : t(
          "recycle-empty-confirm-many",
          "Permanently delete {count} item(s) from the Recycle Bin? Nothing is deleted until the countdown ends.",
          { count: count },
        );
    confirmDialog(question).then(function (ok) {
      if (ok) beginEmptyCountdown();
    });
  }

  function runEmpty(ids) {
    if (running || !ids || !ids.length) return;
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
      );
    }

    function finish() {
      running = false;
      if (emptyButton) emptyButton.disabled = false;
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
                runEmpty(failures.slice());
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
      if (cancelRequested || index >= total) {
        finish();
        return;
      }
      progress();
      postJson("/api/files/trash/empty", { ids: [ids[index]] })
        .then(function (result) {
          if (result && result.emptied) removed += result.emptied;
          if (result && result.failed) failures.push(ids[index]);
        })
        .catch(function () {
          failures.push(ids[index]);
        })
        .then(function () {
          processed += 1;
          step(index + 1);
        });
    }

    step(0);
  }

  function bootRecycle() {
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

  window.GBRecycle = { load: load, restore: restore, empty: empty };
})();
