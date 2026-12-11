"use strict";

(function () {
  if (window.__gbMailAttachmentsBound) return;
  window.__gbMailAttachmentsBound = true;

  function accessToken() {
    if (typeof window.getGBAccessToken === "function") {
      var canonical = window.getGBAccessToken() || "";
      if (canonical) return canonical;
    }
    try {
      return (
        window.localStorage.getItem("gb-access-token") ||
        window.sessionStorage.getItem("gb-access-token") ||
        ""
      );
    } catch (error) {
      return "";
    }
  }

  function hasSession() {
    if (window.GBSession && typeof window.GBSession.isAuthenticated === "function" &&
        window.GBSession.isAuthenticated()) {
      return true;
    }
    return window.__GB_COOKIE_SESSION__ === true || !!accessToken();
  }

  function attachmentFetch(url, options) {
    var opts = Object.assign({}, options || {});
    var headers = Object.assign({}, opts.headers || {});
    var token = accessToken();
    if (token && !headers.Authorization) headers.Authorization = "Bearer " + token;
    opts.headers = headers;
    if (window.GBSession && typeof window.GBSession.fetch === "function") {
      return window.GBSession.fetch(url, opts);
    }
    opts.credentials = "same-origin";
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
