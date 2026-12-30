"use strict";

// Each edit reads and rewrites the deck on Drive. Serialize canvas edits so a
// slow style response cannot overwrite a later text edit or explicit save.
(function () {
  var root = document.getElementById("slides-app");
  if (!root || root.dataset.persistenceBound) return;
  root.dataset.persistenceBound = "true";

  function q(selector) {
    return root && typeof root.querySelector === "function" ? root.querySelector(selector) : null;
  }

  var title = q("#presTitle");
  var status = q("#saveStatus") || q("#slides-tools-status");
  var saveButton = q("#slidesSaveBtn");
  var tail = Promise.resolve();
  var pending = 0;
  var saveFailed = false;
  var failed = new Set();
  var renamed = false;

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function defaultTitle() {
    return t("slides-default-title", "Untitled Presentation");
  }

  function setStatus(text) {
    if (status) status.textContent = text;
  }

  function requestFetch(url, options) {
    var fn = typeof fetch === "function" ? fetch : (window && window.fetch);
    if (typeof fn !== "function") {
      return Promise.reject(new Error(t(
        "slides-persistence-save-failed",
        "Save failed. Retry before closing."
      )));
    }
    return fn(url, options);
  }

  function csrfHeaders(base) {
    var headers = Object.assign({}, base || {});
    if (typeof slidesCsrfHeaders === "function") {
      headers = slidesCsrfHeaders(headers);
    } else if (!headers["X-CSRF-Token"] && !headers["x-csrf-token"]) {
      var cookie = typeof document !== "undefined" ? document.cookie : "";
      var match = String(cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
      if (match) headers["X-CSRF-Token"] = decodeURIComponent(match[1]);
    }
    return headers;
  }

  function persistenceAvailable() {
    return !!(root && title && (typeof fetch === "function" ||
      (window && typeof window.fetch === "function")));
  }

  function presentationId() {
    if (typeof window.getSlidesPresentationId !== "function") return "";
    var id = String(window.getSlidesPresentationId() || "").trim();
    return id && id !== "current" && id !== "new" ? id : "";
  }

  function queue(task) {
    pending++;
    setStatus(t("slides-persistence-saving", "Saving…"));
    var result = tail.then(task);
    tail = result.then(function () {
      pending--;
      if (!pending && !failed.size) setStatus(t("slides-persistence-saved", "Saved"));
    }, function () {
      pending--;
      setStatus(t("slides-persistence-save-failed", "Save failed. Retry before closing."));
    });
    return result;
  }

  async function send(url, options) {
    var response = await requestFetch(url, options);
    if (!response.ok) throw new Error("HTTP " + response.status);
    return response;
  }

  async function store(id, name) {
    var response = await send("/api/slides/save", {
      method: "POST",
      headers: csrfHeaders({ "Content-Type": "application/json" }),
      body: JSON.stringify({ id: id, name: name, new_blank: root.dataset.newDeck === id })
    });
    var result = await response.json();
    if (!result.success || result.id !== id) throw new Error("Invalid save response");
    if (root.dataset.newDeck === id) delete root.dataset.newDeck;
    if (window.GBOfficeSaveNotice && root.isConnected) {
      window.GBOfficeSaveNotice.show(result, { app: "slides" });
    }
    if (result.fidelity === "not_written" || result.reason === "text_patch_failed") {
      throw new Error("PowerPoint file not updated");
    }
    if (window.GBSlidesClose && typeof window.GBSlidesClose.rememberRevision === "function") {
      window.GBSlidesClose.rememberRevision(result);
    }
    if (window.htmx && root.isConnected) {
      htmx.trigger(q("#sidebar-files"), "slidesSaved");
    }
  }

  // When the current close/save layer is present it owns the durable save
  // (CSRF, full payload and PPTX write-back). Keep the legacy writer only for
  // standalone/cached contexts so two handlers never overwrite each other.
  if (!(window.GBSlidesClose && typeof window.gbSlidesWrite === "function")) {
    window.gbSlidesWrite = function (url, options) {
      if (!persistenceAvailable()) {
        return Promise.reject(new Error(t(
          "slides-persistence-save-failed",
          "Save failed. Retry before closing."
        )));
      }
      var payload = null;
      try { payload = JSON.parse(options.body); } catch (error) { payload = null; }
      var id = payload && payload.presentation_id;
      var name = title.value;
      return queue(async function () {
        try {
          if (root.dataset.newDeck === id) await store(id, name);
          return await send(url, options);
        } catch (error) {
          failed.add(id);
          throw error;
        }
      });
    };
  }

  function save() {
    if (window.GBSlidesClose && typeof window.GBSlidesClose.saveNow === "function") {
      renamed = false;
      return window.GBSlidesClose.saveNow({ purpose: "save" });
    }
    if (!persistenceAvailable()) {
      setStatus(t("slides-persistence-save-failed", "Save failed. Retry before closing."));
      return Promise.resolve(false);
    }
    var id = presentationId();
    if (!id) {
      setStatus(t("slides-persistence-save-failed", "Save failed. Retry before closing."));
      return Promise.resolve(false);
    }
    renamed = false;
    var name = title.value.trim() || defaultTitle();
    return queue(async function () {
      if (failed.has(id)) throw new Error("An edit failed. Reopen the deck and reapply it.");
      await store(id, name);
      saveFailed = false;
      if (window.__SLIDES_PRESENTATION_ID === id) {
        var heading = root.querySelector(".sl-view-header h2");
        if (heading) heading.textContent = name;
      }
    }).catch(function (error) {
      saveFailed = true;
      if (window.GBToasts) window.GBToasts.show("Slides", error.message, "error");
      return false;
    });
  }

  // A failed fragment must not replace the last editable canvas or retarget
  // its Save button. A successful explicit reopen discards failed local edits.
  if (typeof root.addEventListener === "function") root.addEventListener("htmx:beforeSwap", function (event) {
    var detail = event.detail;
    if (!detail.target || detail.target.id !== "slides-content") return;
    var response = detail.xhr && detail.xhr.responseText;
    if (!response) return;
    var template = document.createElement("template");
    template.innerHTML = response;
    var error = template.content.querySelector(".sl-error");
    if (error) {
      detail.shouldSwap = false;
      setStatus(error.textContent);
      return;
    }
    var view = template.content.querySelector(".sl-view[data-presentation-id]");
    if (view && detail.shouldSwap) {
      var id = view.dataset.presentationId;
      root.dataset.openingDeck = id;
      failed.delete(id);
      if (!pending) setStatus("");
    }
  });
  if (title && typeof title.addEventListener === "function") {
    title.addEventListener("input", function () { renamed = true; });
    title.addEventListener("blur", function (event) {
      if (renamed && (!event || event.relatedTarget !== saveButton)) save();
      renamed = false;
    });
  }
  if (saveButton && typeof saveButton.addEventListener === "function" && !saveButton.__gbSlidesSaveBound) {
    saveButton.__gbSlidesSaveBound = true;
    saveButton.addEventListener("click", function (event) {
      if (event && event.preventDefault) event.preventDefault();
      return save();
    });
  }
  if (typeof root.addEventListener === "function" && !root.__gbSlidesSaveShortcutBound) {
    root.__gbSlidesSaveShortcutBound = true;
    root.addEventListener("keydown", function (event) {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
      if (String(event.key || "").toLowerCase() !== "s") return;
      if (event.preventDefault) event.preventDefault();
      if (event.target && event.target.isContentEditable && event.target.blur) event.target.blur();
      save();
    });
  }
  root.gbBeforeClose = async function () {
    if (title && renamed && !(await save())) return false;
    await tail;
    return (!saveFailed && !failed.size) || window.confirm(t(
      "slides-persistence-discard-close",
      "Some slide edits failed. Discard them and close?"
    ));
  };
  function warn(event) {
    if (!pending && !(root.isConnected && (failed.size || document.activeElement === title ||
      root.querySelector('[contenteditable="true"]')))) return;
    event.preventDefault();
    event.returnValue = "";
  }
  window.addEventListener("beforeunload", warn);
  if (window.GBAppLifecycle) GBAppLifecycle.onCleanup("slides", function () {
    window.removeEventListener("beforeunload", warn);
  });
})();
