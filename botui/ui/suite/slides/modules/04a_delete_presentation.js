"use strict";
/*
 * #3799 — deleting a deck is a task, not a generic confirmation.
 *
 * The dialog names the presentation, says that its slides go with it, uses an
 * explicit destructive verb and starts focused on Cancel. The shared Office
 * task shell supplies the top layer, 44 px actions, the phone layout and the
 * duplicate-submit guard; a failed delete keeps the dialog open with a plain
 * message instead of raw HTTP text.
 */
(function () {
  var IN_FLIGHT = Object.create(null);

  function t(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function slidesScope() {
    var host = null;
    try {
      host = document.querySelector('[id^="window-body-slides"]');
    } catch (error) {
      host = null;
    }
    return host || document;
  }

  function deckName(id) {
    var cards = document.querySelectorAll ? document.querySelectorAll("[data-slides-deck-id]") : [];
    for (var i = 0; i < cards.length; i += 1) {
      var card = cards[i];
      if (!card.dataset || String(card.dataset.slidesDeckId) !== String(id)) continue;
      var head = card.children && card.children[0];
      var name = head && head.textContent ? head.textContent.trim() : "";
      if (name) return name;
    }
    var input = document.getElementById("presTitle");
    var current = typeof window.getSlidesPresentationId === "function"
      ? window.getSlidesPresentationId()
      : "";
    if (input && input.value && String(current) === String(id)) {
      return input.value.trim();
    }
    return t("slides-delete-untitled", "Untitled presentation");
  }

  function taskOptions(id) {
    return {
      id: "slides-delete-" + id,
      title: t("slides-delete-title", "Delete presentation?"),
      description: deckName(id) + " — " + t(
        "slides-delete-body",
        "The presentation and all its slides will be deleted permanently. This cannot be undone."
      ),
      confirmLabel: t("slides-delete-action", "Delete presentation"),
      cancelLabel: t("slides-delete-cancel", "Keep presentation"),
      destructive: true
    };
  }

  function authHeaders() {
    return (window.GBSidebarConvos && window.GBSidebarConvos.authHeaders)
      ? window.GBSidebarConvos.authHeaders()
      : {};
  }

  function announce(message) {
    var scope = slidesScope();
    var status = scope.querySelector ? scope.querySelector("#saveStatus") : null;
    if (!status) return;
    status.textContent = message;
    status.hidden = false;
  }

  function afterDelete(id) {
    var scope = slidesScope();
    var list = null;
    if (scope.querySelector) {
      list = scope.querySelector("#slides-sidebar-files") ||
        scope.querySelector('[data-sidebar-content="files"]') ||
        scope.querySelector("#sidebar-files");
    }
    if (window.htmx && list) {
      window.htmx.ajax("GET", "/suite/slides/fragments/presentation-list", {
        target: list,
        swap: "innerHTML"
      });
    }
    if (window.__SLIDES_PRESENTATION_ID === id) {
      window.__SLIDES_PRESENTATION_ID = null;
    }
    announce(t("slides-deleted", "Presentation deleted"));
  }

  function remove(id) {
    return fetch("/api/slides/delete", {
      method: "POST",
      headers: Object.assign({ "Content-Type": "application/json" }, authHeaders()),
      body: JSON.stringify({ id: id })
    }).then(function (response) {
      if (!response.ok) throw new Error("HTTP " + response.status);
      return response.json();
    }).then(function () {
      afterDelete(id);
    }, function () {
      throw new Error(t(
        "slides-delete-error",
        "The presentation could not be deleted. Please try again."
      ));
    });
  }

  function confirmDelete(id) {
    var options = taskOptions(id);
    if (window.GBOfficeTaskDialog && typeof window.GBOfficeTaskDialog.open === "function") {
      options.onConfirm = function () { return remove(id); };
      options.errorMessage = t(
        "slides-delete-error",
        "The presentation could not be deleted. Please try again."
      );
      return window.GBOfficeTaskDialog.open(options).then(function (result) {
        return !!(result && result.confirmed);
      });
    }
    if (window.GBModal && typeof window.GBModal.confirm === "function") {
      return window.GBModal.confirm(options.description, {
        title: options.title,
        confirmLabel: options.confirmLabel,
        cancelLabel: options.cancelLabel,
        destructive: true
      }).then(function (confirmed) {
        if (confirmed !== true) return false;
        return remove(id).then(function () { return true; }, function (error) {
          announce(error && error.message ? error.message : options.errorMessage);
          return false;
        });
      });
    }
    return Promise.resolve(false);
  }

  function deletePresentation(id) {
    if (!id) return Promise.resolve(false);
    if (IN_FLIGHT[id]) return IN_FLIGHT[id];
    var pending = confirmDelete(id);
    IN_FLIGHT[id] = pending;
    pending.then(function () { delete IN_FLIGHT[id]; }, function () { delete IN_FLIGHT[id]; });
    return pending;
  }

  window.deletePresentation = deletePresentation;
})();
