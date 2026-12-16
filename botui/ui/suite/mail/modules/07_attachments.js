"use strict";

(function () {
  if (window.__gbMailAttachmentsBound) return;
  window.__gbMailAttachmentsBound = true;

  function hasSession() {
    var session = window.GBSession;
    if (session && typeof session.isAuthenticated === "function") {
      return session.isAuthenticated();
    }
    var security = window.GBSecurity;
    return window.__GB_COOKIE_SESSION__ === true ||
      !!(security && typeof security.isAuthenticated === "function" && security.isAuthenticated());
  }

  function attachmentFetch(url, options) {
    var opts = Object.assign({ credentials: "same-origin" }, options || {});
    var session = window.GBSession;
    if (session && typeof session.fetch === "function") return session.fetch(url, opts);
    var security = window.GBSecurity;
    if (security && typeof security.buildAuthHeaders === "function") {
      opts.headers = security.buildAuthHeaders(Object.assign({}, opts.headers || {}));
    }
    return fetch(url, opts);
  }

  function reportFailure() {
    var translate = window.gbT || function (key, fallback) { return fallback; };
    var message = translate(
      "gb-state-error-desc",
      "The request failed. Check your connection and try again."
    );
    if (typeof window.showNotification === "function") {
      window.showNotification(message, "error");
    } else {
      console.warn("[gb-mail] attachment download failed");
    }
  }

  function save(blob, filename) {
    var url = URL.createObjectURL(blob);
    var link = document.createElement("a");
    link.href = url;
    link.download = filename || "attachment";
    document.body.appendChild(link);
    link.click();
    link.remove();
    setTimeout(function () { URL.revokeObjectURL(url); }, 10000);
  }

  function download(button) {
    if (button.dataset.busy === "1") return;
    var emailId = button.dataset.emailId || "";
    var index = button.dataset.attachmentIndex || "";
    if (!emailId || index === "") return;
    if (!hasSession()) {
      reportFailure();
      return;
    }
    button.dataset.busy = "1";
    var url =
      "/api/ui/email/" + encodeURIComponent(emailId) +
      "/attachment/" + encodeURIComponent(index);
    attachmentFetch(url)
      .then(function (response) {
        if (!response.ok) throw new Error("attachment request failed");
        return response.blob();
      })
      .then(function (blob) { save(blob, button.dataset.attachmentName || "attachment"); })
      .catch(function () { reportFailure(); })
      .then(function () { delete button.dataset.busy; });
  }

  document.addEventListener("click", function (event) {
    var target = event.target;
    var button = target && target.closest ? target.closest(".mail-attachment") : null;
    if (!button) return;
    event.preventDefault();
    event.stopPropagation();
    download(button);
  }, true);
})();
