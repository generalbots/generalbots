"use strict";

/*
 * #3487 — one Send email action for a photo.
 *
 * The photo is shared as a revocable Drive link, never as a public file URL.
 * The link is minted only after the person enters a recipient and clicks the
 * action, and Mail still asks for Send. The lightbox itself never navigates.
 */
(function (window) {
  if (window.__gbPhotosEmail) return;
  window.__gbPhotosEmail = true;

  var TO_ID = "photos-email-to";
  var BUTTON_ID = "photos-email-send";
  var current = { path: "", name: "" };
  var busy = false;

  function t(key, fallback, params) {
    return window.gbT ? window.gbT(key, fallback, params || {}) : fallback;
  }

  function status(message, isError) {
    var node = document.getElementById("photosLbStatus");
    if (!node) return;
    node.textContent = message || "";
    node.classList.toggle("is-error", !!isError);
  }

  function authHeaders() {
    try {
      if (window.GBSession && typeof window.GBSession.headers === "function") {
        return window.GBSession.headers();
      }
    } catch (error) {
      /* cookie sessions still authenticate the request */
    }
    return {};
  }

  function absolute(url) {
    var value = String(url || "").trim();
    if (!value) return "";
    return /^https?:\/\//i.test(value) ? value : window.location.origin + value;
  }

  function sendEmail() {
    var input = document.getElementById(TO_ID);
    var to = input ? input.value.trim() : "";
    if (!to) {
      status(t("share-enter-email", "Enter an email"), true);
      return;
    }
    if (!current.path || busy) return;
    if (!window.GBSendEmail || typeof window.GBSendEmail.compose !== "function") return;
    busy = true;
    status(t("photos-lb-preview-hint",
      "Preview only. The desktop stays unchanged until you choose Set as background."));
    var headers = authHeaders();
    headers["Content-Type"] = "application/json";
    fetch("/api/files/share-link", {
      method: "POST",
      credentials: "same-origin",
      headers: headers,
      body: JSON.stringify({ path: current.path, scope: "user" })
    })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      })
      .then(function (link) {
        var url = absolute(link && link.url);
        if (!url) throw new Error("no link");
        var label = current.name || current.path;
        window.GBSendEmail.compose({
          to: to,
          subject: label,
          body: t("mail-record-context", "Regarding { $label }", { label: label }) +
            "\r\n\r\n" + url,
          record: {
            app: "photos",
            entity: "photo",
            id: current.path,
            label: label
          }
        });
        status("");
      })
      .catch(function () {
        status(t("gb-state-error-desc",
          "The request failed. Check your connection and try again."), true);
      })
      .then(function () {
        busy = false;
      });
  }

  function mount() {
    var tools = document.querySelector("#photosLightbox .photos-lb-tools");
    if (!tools || tools.querySelector("#" + BUTTON_ID)) return;
    var input = document.createElement("input");
    input.type = "email";
    input.id = TO_ID;
    input.autocomplete = "off";
    input.placeholder = t("mail-placeholder-recipients", "Recipients");
    input.style.cssText =
      "min-width:150px;padding:6px 8px;border-radius:var(--id-radius-sm);" +
      "border:1px solid var(--id-line);background:var(--id-paper);color:var(--id-ink);";
    var button = document.createElement("button");
    button.type = "button";
    button.id = BUTTON_ID;
    button.className = "photos-retry";
    button.textContent = t("contacts-action-send-email", "Send Email");
    button.addEventListener("click", sendEmail);
    var anchor = document.getElementById("photosLbApply");
    if (anchor && anchor.parentNode) {
      anchor.parentNode.insertBefore(input, anchor.nextSibling);
      anchor.parentNode.insertBefore(button, input.nextSibling);
    } else {
      tools.appendChild(input);
      tools.appendChild(button);
    }
  }

  document.addEventListener("click", function (event) {
    var target = event.target;
    if (!target || typeof target.closest !== "function") return;
    var tile = target.closest(".photo-tile");
    if (!tile) return;
    current.path = tile.getAttribute("data-path") || "";
    current.name = tile.getAttribute("title") || current.path;
  }, true);

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", mount);
  } else {
    mount();
  }
})(window);
