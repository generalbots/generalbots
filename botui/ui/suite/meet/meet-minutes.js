"use strict";

(function (window) {
  var UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

  function tr(key, fallback) {
    return window.gbT ? window.gbT(key, fallback) : fallback;
  }

  function roomMeetingId() {
    var input = document.getElementById("room-id-input");
    var id = input ? String(input.value || "").trim() : "";
    if (UUID_RE.test(id)) return id;
    var params = window.__gbAppParams__;
    var fromParams = params && params.meeting_id ? String(params.meeting_id).trim() : "";
    return UUID_RE.test(fromParams) ? fromParams : "";
  }

  function show(message) {
    var body = document.getElementById("meet-minutes-body");
    if (!body) return;
    body.textContent = message;
  }

  // #3377 — Minutes is embedded in the meeting details. The same
  // /suite/minutes/fragments/meeting/:id fragment the Minutes cards use also
  // renders inside the active room, bound to this meeting only.
  window.loadMeetMinutes = function () {
    var body = document.getElementById("meet-minutes-body");
    if (!body) return;
    var id = roomMeetingId();
    if (!id) {
      body.textContent = tr("meet-minutes-empty", "Open a meeting to see its minutes.");
      return;
    }
    var url = "/suite/minutes/fragments/meeting/" + encodeURIComponent(id);
    if (window.htmx && typeof window.htmx.ajax === "function") {
      window.htmx.ajax("GET", url, { target: "#meet-minutes-body", swap: "innerHTML" });
      return;
    }
    fetch(url, { credentials: "same-origin" })
      .then(function (r) { return r.ok ? r.text() : null; })
      .then(function (html) {
        if (html === null) {
          show(tr("meet-minutes-unavailable", "Minutes are unavailable for this meeting."));
          return;
        }
        body.innerHTML = html;
      })
      .catch(function () {
        show(tr("meet-minutes-unavailable", "Minutes are unavailable for this meeting."));
      });
  };

  // #3377 — the meeting details panel follows the meeting the room is bound to.
  document.addEventListener("gb-meet-joined", function (event) {
    var detail = event && event.detail;
    var input = document.getElementById("room-id-input");
    if (input && detail && detail.room_id) input.value = String(detail.room_id);
    if (window.loadMeetMinutes) window.loadMeetMinutes();
  });
})(window);
