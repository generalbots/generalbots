"use strict";

// Each edit reads and rewrites the deck on Drive. Serialize canvas edits so a
// slow style response cannot overwrite a later text edit or explicit save.
(function () {
  var root = document.getElementById("slides-app");
  if (!root || root.dataset.persistenceBound) return;
  root.dataset.persistenceBound = "true";
  var title = root.querySelector("#presTitle");
  var status = root.querySelector("#saveStatus");
  var tail = Promise.resolve();
  var pending = 0;
  var saveFailed = false;
  var failed = new Set();

  function t(key, fallback) {
    return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
  }

  function defaultTitle() {
    return t("slides-default-title", "Untitled Presentation");
  }

  function queue(task) {
    pending++;
    status.textContent = t("slides-persistence-saving", "Saving…");
    var result = tail.then(task);
    tail = result.then(function () {
      pending--;
      if (!pending && !failed.size) status.textContent = t("slides-persistence-saved", "Saved");
    }, function () {
      pending--;
      status.textContent = t("slides-persistence-save-failed", "Save failed. Retry before closing.");
    });
    return result;
  }

  async function send(url, options) {
    var response = await fetch(url, options);
    if (!response.ok) throw new Error("HTTP " + response.status);
    return response;
  }

  async function store(id, name) {
    var response = await send("/api/slides/save", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: id, name: name, new_blank: root.dataset.newDeck === id })
    });
    var result = await response.json();
    if (!result.success || result.id !== id) throw new Error("Invalid save response");
    if (root.dataset.newDeck === id) delete root.dataset.newDeck;
    if (window.GBOfficeSaveNotice && root.isConnected) {
      window.GBOfficeSaveNotice.show(result, { app: "slides" });
    }
    if (result.fidelity === "not_written" || result.reason === "text_patch_failed") throw new Error("PowerPoint file not updated");
    if (window.GBSlidesClose && typeof window.GBSlidesClose.rememberRevision === "function") {
      window.GBSlidesClose.rememberRevision(result);
    }
    if (window.htmx && root.isConnected) {
      htmx.trigger(root.querySelector("#sidebar-files"), "slidesSaved");
    }
  }

  window.gbSlidesWrite = function (url, options) {
    var id = JSON.parse(options.body).presentation_id;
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

  function save() {
    var id = window.getSlidesPresentationId();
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
  root.addEventListener("htmx:beforeSwap", function (event) {
    var detail = event.detail;
    if (!detail.target || detail.target.id !== "slides-content") return;
    var response = detail.xhr && detail.xhr.responseText;
    if (!response) return;
    var template = document.createElement("template");
    template.innerHTML = response;
    var error = template.content.querySelector(".sl-error");
    if (error) {
      detail.shouldSwap = false;
      status.textContent = error.textContent;
      return;
    }
    var view = template.content.querySelector(".sl-view[data-presentation-id]");
    if (view && detail.shouldSwap) {
      var id = view.dataset.presentationId;
      root.dataset.openingDeck = id;
      failed.delete(id);
      if (!pending) status.textContent = "";
    }
  });
  var renamed = false;
  title.addEventListener("input", function () { renamed = true; });
  title.addEventListener("blur", function (event) {
    if (renamed && event.relatedTarget !== root.querySelector("#slidesSaveBtn")) save();
    renamed = false;
  });
  root.querySelector("#slidesSaveBtn").addEventListener("click", save);
  root.addEventListener("keydown", function (event) {
    if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "s") return;
    event.preventDefault();
    if (event.target.isContentEditable) event.target.blur();
    save();
  });
  root.addEventListener("htmx:confirm", function (event) {
    var detail = event.detail;
    var id = root.dataset.newDeck;
    if (!id || !/^\/api\/slides\/(slide|element|theme|transition)(\/|$)/.test(detail.path)) return;
    event.preventDefault();
    save().then(function (ok) {
      if (ok !== false && root.isConnected && id === window.__SLIDES_PRESENTATION_ID) {
        detail.issueRequest(true);
      }
    });
  });
  root.gbBeforeClose = async function () {
    if (renamed && !(await save())) return false;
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
