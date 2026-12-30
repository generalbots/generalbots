"use strict";
/*
 * #4776 — boot the newest persisted deck instead of opening a blank local
 * deck when the editor starts without an explicit deck/file in the URL.
 *
 * A fresh sample tenant has a seeded four-slide presentation in the owner's
 * library. Fetching `/api/slides/list` first lets the editor open that deck;
 * an empty library still creates a blank local deck, and a failed list request
 * reports the localized unavailable/permission state before falling back to
 * the same honest local deck.
 */
(function (window) {
  var bootSeq = 0;

  function bootText(key, fallback) {
    if (typeof window.gbT === "function") {
      var translated = window.gbT(key, fallback);
      if (translated != null && translated !== key) return translated;
    }
    return fallback;
  }

  function authHeaders() {
    if (window.GBSidebarConvos && typeof window.GBSidebarConvos.authHeaders === "function") {
      return window.GBSidebarConvos.authHeaders();
    }
    return {};
  }

  function openBlank() {
    if (typeof window.loadNewBlankDeck === "function") {
      window.loadNewBlankDeck();
    }
  }

  function reportBootStatus(message) {
    if (typeof window.openedDeckStatus === "function") {
      window.openedDeckStatus(message);
    }
  }

  function latestDeckId(items) {
    if (!Array.isArray(items)) return "";
    for (var i = 0; i < items.length; i += 1) {
      var item = items[i];
      if (!item || typeof item.id !== "string") continue;
      var id = item.id.trim();
      if (!id || id === "current" || id === "new") continue;
      return id;
    }
    return "";
  }

  window.gbSlidesInvalidateBoot = function () {
    bootSeq += 1;
  };

  window.gbSlidesBootDefaultDeck = function () {
    var seq = ++bootSeq;
    if (typeof window.fetch !== "function" || typeof window.loadDeckById !== "function") {
      openBlank();
      return Promise.resolve({ ok: false, reason: "unavailable" });
    }
    return window.fetch("/api/slides/list", {
      headers: authHeaders(),
      credentials: "same-origin"
    })
      .then(function (response) {
        if (!response || !response.ok) {
          var failure = new Error("HTTP " + (response ? response.status : 0));
          failure.status = response ? response.status : 0;
          throw failure;
        }
        return response.json();
      })
      .then(function (items) {
        // #4776 — an explicit New/Open while the boot list was in flight wins:
        // never let the late list overwrite the deck the user just created.
        if (seq !== bootSeq) return { ok: false, reason: "superseded" };
        var id = latestDeckId(items);
        if (id) return window.loadDeckById(id);
        openBlank();
        return { ok: true, id: "", blank: true };
      })
      .catch(function (error) {
        if (seq !== bootSeq) return { ok: false, reason: "superseded" };
        var status = error && error.status ? error.status : 0;
        var message = (status === 401 || status === 403)
          ? bootText("slides-files-permission", "Sign in to see your presentations.")
          : bootText(
              "slides-files-unavailable",
              "Presentations are unavailable right now. Check your connection and try again."
            );
        reportBootStatus(message);
        openBlank();
        return {
          ok: false,
          reason: (error && (error.code || error.message)) || "list_failed"
        };
      });
  };
})(typeof window !== "undefined" ? window : globalThis);
