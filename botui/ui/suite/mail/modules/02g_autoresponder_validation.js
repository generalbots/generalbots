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
 *   GBMailAutoResponder.save(form) -> resolves true only after the server
 *   acknowledged a committed reply; a rejected or unconfirmed write keeps the
 *   dialog open with its values and shows a localized reason.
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

  /* #3888 — a save is acknowledged by the persisted reply, never by the
   * click. The dialog keeps every value while the request is in flight and
   * after a failure; only a response that repeated `persisted: true` closes
   * it and announces the save. */
  var requestSeq = 0;

  function statusNode(form) {
    var node = document.getElementById("autoresponder-status");
    if (node) return node;
    if (!form) return null;
    node = document.createElement("p");
    node.id = "autoresponder-status";
    node.className = "compose-status";
    node.setAttribute("role", "status");
    node.setAttribute("aria-live", "polite");
    form.appendChild(node);
    return node;
  }

  function setStatus(form, message, isError) {
    var node = statusNode(form);
    if (!node) return;
    node.textContent = message || "";
    node.className = "compose-status" + (isError ? " field-error" : "");
    if (message) node.removeAttribute("hidden");
    else node.setAttribute("hidden", "");
  }

  function setBusy(form, busy) {
    if (!form) return;
    if (busy) form.setAttribute("data-autoresponder-saving", "1");
    else form.removeAttribute("data-autoresponder-saving");
    form.setAttribute("aria-busy", busy ? "true" : "false");
  }

  function notify(message, kind) {
    if (typeof window.showNotification === "function") {
      window.showNotification(message, kind);
    }
  }

  function buildFormData(form) {
    if (typeof window.FormData !== "function") return null;
    try {
      return new window.FormData(form);
    } catch (e) {
      return null;
    }
  }

  function postForm(form) {
    var body = buildFormData(form);
    var send = typeof window.mailFetch === "function"
      ? window.mailFetch
      : typeof window.fetch === "function" ? window.fetch : null;
    if (!body || !send) return Promise.reject(new Error("request unavailable"));
    return send("/api/ui/email/auto-responder", {
      method: "POST",
      body: body,
      credentials: "same-origin"
    });
  }

  function readAck(response) {
    if (!response || response.ok === false || typeof response.json !== "function") {
      return Promise.reject(new Error("not acknowledged"));
    }
    return response.json().then(function (payload) {
      if (!payload || payload.success !== true || payload.persisted !== true ||
          !payload.responder) {
        throw new Error("not acknowledged");
      }
      return payload.responder;
    });
  }

  function isCurrent(form, token) {
    return !!form && form.getAttribute("data-autoresponder-token") === token;
  }

  function closeDialog() {
    if (typeof window.closeAutoResponder === "function") {
      window.closeAutoResponder();
      return;
    }
    var modal = document.getElementById("autoresponder-modal");
    if (modal && modal.close) modal.close();
  }

  function save(form) {
    var root = form || field("autoresponder-form");
    if (!root) return Promise.resolve(false);
    if (root.getAttribute("data-autoresponder-saving") === "1") {
      return Promise.resolve(false);
    }
    if (!validate(root)) return Promise.resolve(false);
    requestSeq += 1;
    var token = String(requestSeq) + ":" + String(Date.now());
    root.setAttribute("data-autoresponder-token", token);
    setBusy(root, true);
    setStatus(root, tr("mail-autoreply-saving", "Saving…"), false);
    return postForm(root).then(readAck).then(
      function () {
        if (!isCurrent(root, token)) return false;
        setBusy(root, false);
        var message = tr("mail-autoreply-saved", "Automatic reply settings saved.");
        setStatus(root, message, false);
        notify(message, "success");
        closeDialog();
        return true;
      },
      function () {
        if (!isCurrent(root, token)) return false;
        setBusy(root, false);
        var message = tr("mail-autoreply-save-failed",
          "Could not save the automatic reply. Try again.");
        setStatus(root, message, true);
        notify(message, "error");
        return false;
      }
    );
  }

  function bind() {
    var form = field("autoresponder-form");
    if (!form || form.getAttribute("data-autoresponder-validation") === "1") return;
    form.setAttribute("data-autoresponder-validation", "1");
    // Capture runs before htmx's own submit listener, so an invalid form never
    // reaches the network even when Enter submits it. A valid one is sent once
    // through `save`, which owns the acknowledgement.
    form.addEventListener(
      "submit",
      function (event) {
        if (!validate(form)) {
          if (event && typeof event.preventDefault === "function") event.preventDefault();
          if (event && typeof event.stopImmediatePropagation === "function") {
            event.stopImmediatePropagation();
          } else if (event && typeof event.stopPropagation === "function") {
            event.stopPropagation();
          }
          return;
        }
        if (event && typeof event.preventDefault === "function") event.preventDefault();
        if (event && typeof event.stopImmediatePropagation === "function") {
          event.stopImmediatePropagation();
        } else if (event && typeof event.stopPropagation === "function") {
          event.stopPropagation();
        }
        save(form);
      },
      true
    );
  }

  window.GBMailAutoResponder = { validate: validate, save: save };

  document.addEventListener("DOMContentLoaded", bind);
  document.addEventListener("htmx:afterSwap", bind);
  if (document.readyState !== "loading") bind();
})(window, document);
