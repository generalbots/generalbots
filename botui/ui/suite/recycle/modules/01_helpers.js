"use strict";

(function () {
  if (window.GBRecycleHelpers) return;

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

  // Preserve the live Cancel button through ticks of the same operation.
  // A new operation must install fresh actions, even if the labels match.
  var statusOwner = new WeakMap();

  function setStatus(text, actions, operation) {
    var region = document.getElementById("recycleStatus");
    if (!region) return;
    if (operation && statusOwner.get(region) === operation && region.firstElementChild) {
      region.firstElementChild.textContent = text;
      return;
    }
    var restoreFocus = region.contains(document.activeElement);
    statusOwner.set(region, operation);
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
    if (operation || restoreFocus) {
      var first = region.querySelector("button");
      if (first) first.focus();
    }
  }

  function hideStatus() {
    var region = document.getElementById("recycleStatus");
    if (!region) return;
    statusOwner.delete(region);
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
            function () { resolve(true); },
            function () { resolve(false); },
          );
          return;
        } catch (err) {
          console.debug("[recycle] modal unavailable", err);
        }
      }
      // No blocking browser fallback: a host without the themed dialog keeps
      // the data and reports the failure instead of asking a native prompt.
      if (window.gbLogError) window.gbLogError(new Error("GBModal unavailable"), "recycle-confirm");
      resolve(false);
    });
  }

  async function fetchPreviews(ids, cache) {
    if (!ids.length) return;
    var requested = new Set(ids);
    var rows = await postJson("/api/files/trash/preview", { ids: ids });
    if (!Array.isArray(rows)) throw new Error("Invalid preview");
    rows.forEach(function (row) {
      if (row && requested.has(row.id) && typeof row.conflict === "boolean" &&
          typeof row.destination === "string" && row.destination) {
        requested.delete(row.id);
        cache[row.id] = row;
      }
    });
    if (requested.size) throw new Error("Incomplete preview");
  }

  async function listTrash() {
    var response = await fetch("/api/files/trash?scope=user&_=" + Date.now(), {
      headers: { Accept: "application/json" },
      credentials: "same-origin",
      cache: "no-store",
      redirect: "error"
    });
    if (!response.ok) {
      var error = new Error("HTTP " + response.status);
      error.status = response.status;
      throw error;
    }
    return response.json();
  }

  window.GBRecycleHelpers = {
    fetchPreviews: fetchPreviews,
    listTrash: listTrash,
    t: t,
    escapeHtml: escapeHtml,
    escapeAttr: escapeAttr,
    toast: toast,
    postJson: postJson,
    itemName: itemName,
    setStatus: setStatus,
    hideStatus: hideStatus,
    confirmDialog: confirmDialog,
  };
})();
