"use strict";

/*
 * #3889 — Automatic Replies validation.
 *
 * The dialog handed whatever the reader typed straight to htmx, so an enabled
 * responder could be saved with an end before its start or with no message.
 * This module owns the pre-submit check: it marks the offending field, writes
 * a localized reason next to it, focuses it and stops the request. Both dates
 * empty means an indefinite absence and stays valid; supplying only one date
 * does not. Disabling a responder with an expired schedule is always allowed.
 *
 * Contract:
 *   GBMailAutoResponder.validate(form) -> true when the form may be sent.
 */
(function (window, document) {
  function tr(key, fallback) {
    return typeof window.gbT === "function"
      ? window.gbT(key, fallback)
      : fallback;
  }

  function field(id) {
    return document.getElementById(id);
  }

  function rawValue(input) {
    return input ? String(input.value == null ? "" : input.value).trim() : "";
  }

  function inputTime(input) {
    var raw = rawValue(input);
    if (!raw) return NaN;
    if (typeof input.valueAsNumber === "number" && isFinite(input.valueAsNumber)) {
      return input.valueAsNumber;
    }
    var parsed = Date.parse(raw);
    return isNaN(parsed) ? NaN : parsed;
  }

  function errorFor(input) {
    if (!input || !input.id) return null;
    var id = input.id + "-error";
    var node = document.getElementById(id);
    if (!node) {
      node = document.createElement("p");
      node.id = id;
      node.className = "field-error";
      node.setAttribute("role", "alert");
      if (input.parentNode) input.parentNode.appendChild(node);
    }
    return node;
  }

  function clear(input) {
    if (!input) return;
    var node = document.getElementById(input.id + "-error");
    if (node) {
      node.textContent = "";
      node.hidden = true;
    }
    input.removeAttribute("aria-invalid");
  }

  function reject(input, key, fallback) {
    if (!input) return false;
    var node = errorFor(input);
    if (node) {
      node.textContent = tr(key, fallback);
      node.hidden = false;
      input.setAttribute("aria-describedby", node.id);
    }
    input.setAttribute("aria-invalid", "true");
    if (typeof input.focus === "function") input.focus();
    return false;
  }

  function validate(form) {
    var root = form || field("autoresponder-form");
    var enabled = field("autoresponder-enabled");
    var start = field("autoresponder-start");
    var end = field("autoresponder-end");
    var body = field("autoresponder-body");
    if (!root) return true;
    clear(start);
    clear(end);
    clear(body);
    if (!enabled || !enabled.checked) return true;

    var startRaw = rawValue(start);
    var endRaw = rawValue(end);
    var startAt = inputTime(start);
    var endAt = inputTime(end);
    var invalidKey = "mail-autoreply-error-date-invalid";
    var invalidText = "Enter a valid start and end date.";

    if ((startRaw && isNaN(startAt)) || (!startRaw && endRaw)) {
      return reject(start, invalidKey, invalidText);
    }
    if ((endRaw && isNaN(endAt)) || (startRaw && !endRaw)) {
      return reject(end, invalidKey, invalidText);
    }
    if (startRaw && endRaw && endAt <= startAt) {
      return reject(
        end,
        "mail-autoreply-error-end-before-start",
        "Choose an end date after the start date."
      );
    }
    if (!rawValue(body)) {
      return reject(
        body,
        "mail-autoreply-error-body",
        "Write the reply people will receive."
      );
    }
    return true;
  }

  function bind() {
    var form = field("autoresponder-form");
    if (!form || form.getAttribute("data-autoresponder-validation") === "1") return;
    form.setAttribute("data-autoresponder-validation", "1");
    // Capture runs before htmx's own submit listener, so an invalid form never
    // reaches the network even when Enter submits it.
    form.addEventListener(
      "submit",
      function (event) {
        if (validate(form)) return;
        if (event && typeof event.preventDefault === "function") event.preventDefault();
        if (event && typeof event.stopImmediatePropagation === "function") {
          event.stopImmediatePropagation();
        } else if (event && typeof event.stopPropagation === "function") {
          event.stopPropagation();
        }
      },
      true
    );
  }

  window.GBMailAutoResponder = { validate: validate };

  document.addEventListener("DOMContentLoaded", bind);
  document.addEventListener("htmx:afterSwap", bind);
  if (document.readyState !== "loading") bind();
})(window, document);
