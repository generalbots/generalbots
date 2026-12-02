"use strict";

/* #3075 D4 — attachment download for a stored message.
 *
 * The part is not kept in the database: the route streams it from the mailbox
 * by UID, authenticated with the same bearer token every other mail call uses.
 * A plain <a href> cannot carry that header, so the click becomes a fetch and
 * the bytes are saved through a local blob URL.
 */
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
    var token = accessToken();
    if (!token) {
      reportFailure();
      return;
    }
    button.dataset.busy = "1";
    var url =
      "/api/ui/email/" + encodeURIComponent(emailId) +
      "/attachment/" + encodeURIComponent(index);
    fetch(url, { headers: { Authorization: "Bearer " + token } })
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
