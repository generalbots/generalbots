"use strict";

// #3882 — a Reuse-from-deck load outlives the category that started it. Every
// reply is bound to the request object that asked for the deck: a reply for a
// closed or superseded load is dropped, and a failure is stored on the Reuse
// state instead of the status of whichever category happens to be active when
// the reply lands. Switching categories therefore never leaks another tab's
// progress or error.

SlidesInsertHub.resetReuse = function () {
  this.reuseItems = [];
  this.reuseRequest = null;
  this.reuseStatus = "idle";
  this.reuseError = "";
};

SlidesInsertHub.reuseUnavailable = function () {
  return siT("slides-insert-reuse-failed", "Deck unavailable: {error}", { error: this.reuseError });
};

SlidesInsertHub.categoryStatus = function () {
  if (this.category !== "reuse") return siT("slides-insert-status-ready", "Choose an item to preview");
  if (this.reuseStatus === "loading") return siT("slides-insert-reuse-loading", "Loading deck…");
  if (this.reuseStatus === "error") return this.reuseUnavailable();
  if (this.reuseStatus === "empty") return siT("slides-insert-reuse-empty", "No reusable elements found.");
  return siT("slides-insert-status-ready", "Choose an item to preview");
};

SlidesInsertHub.ensureReuse = function () {
  if (this.reuseStatus !== "idle") return;
  var self = this;
  var request = {};
  this.reuseRequest = request;
  this.reuseStatus = "loading";
  this.reuseError = "";
  var pending;
  try {
    pending = SlidesInsertPlace.reuseItems();
  } catch (error) {
    this.finishReuse(request, { error: error });
    return;
  }
  pending.then(function (items) {
    self.finishReuse(request, { items: items });
  }, function (error) {
    self.finishReuse(request, { error: error });
  });
};

SlidesInsertHub.finishReuse = function (request, result) {
  if (this.reuseRequest !== request) return;
  this.reuseRequest = null;
  if (result.error) {
    this.reuseStatus = "error";
    this.reuseError = (result.error && result.error.message) || String(result.error || "");
  } else {
    this.reuseItems = result.items || [];
    this.reuseStatus = this.reuseItems.length ? "ready" : "empty";
    this.reuseError = "";
  }
  if (this.category === "reuse") {
    this.setStatus(this.categoryStatus());
    this.renderGrid();
  }
};

SlidesInsertHub.retryReuse = function () {
  if (this.reuseRequest) return;
  this.reuseStatus = "idle";
  this.reuseError = "";
  this.ensureReuse();
  this.setStatus(this.categoryStatus());
  this.renderGrid();
};

SlidesInsertHub.renderReuseState = function () {
  var self = this;
  if (this.reuseStatus === "loading") {
    this.grid.appendChild(this.el("p", "sl-insert-empty",
      siT("slides-insert-reuse-loading", "Loading deck…")));
    return;
  }
  if (this.reuseStatus !== "error") {
    this.grid.appendChild(this.el("p", "sl-insert-empty",
      siT("slides-insert-reuse-empty", "No reusable elements found.")));
    return;
  }
  var message = this.el("p", "sl-insert-empty", this.reuseUnavailable());
  var retry = this.el("button", "sl-insert-resolve sl-insert-retry",
    siT("slides-insert-reuse-retry", "Retry"));
  retry.type = "button";
  retry.setAttribute("aria-label", siT("slides-insert-reuse-retry", "Retry"));
  retry.addEventListener("click", function () { self.retryReuse(); });
  message.appendChild(retry);
  this.grid.appendChild(message);
};
