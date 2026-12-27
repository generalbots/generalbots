"use strict";
(function (window) {
  "use strict";
  var NS = window.GBEvents;
  if (!NS || !NS.contract) return;
  var contract = NS.contract;

  var SUBSCRIPTION = {
    id: "sub_suite_automation",
    bot_id: "default",
    event_type: contract.canonical("sheet.exported")
  };

  var state = {
    mode: "loading",
    publishing: false
  };

  function reactionCount() {
    var list = document.getElementById("events-automation-log");
    return list ? list.children.length : 0;
  }

  function setResult(text) {
    var status = document.getElementById("events-automation-result");
    if (status) status.textContent = text || "";
  }

  function logReaction(envelope) {
    var list = document.getElementById("events-automation-log");
    if (!list) return;
    var item = document.createElement("li");
    item.textContent = contract.tr("events-automation-log-line",
      "{type} handled by native subscription ({id})",
      {
        event: envelope.event_type,
        type: envelope.event_type,
        id: envelope.event_id
      });
    list.appendChild(item);
    setResult(contract.tr("events-automation-reacted",
      "Native subscription reacted to {type} ({id}).",
      { type: envelope.event_type, id: envelope.event_id }));
    setStatus();
  }

  function modeMessage() {
    if (state.mode === "denied") {
      return contract.tr("events-automation-denied",
        "Publishing requires an administrator account.");
    }
    if (state.mode === "unavailable") {
      return contract.tr("events-automation-unavailable",
        "Publishing stays disabled until the events service returns.");
    }
    if (state.mode === "live") {
      return contract.tr("events-automation-status",
        "Reactions: {count}", { count: reactionCount() });
    }
    return contract.tr("events-automation-loading", "Loading the event queue…");
  }

  function setStatus() {
    var button = document.getElementById("events-export-btn");
    if (button) {
      button.disabled = state.mode !== "live" || state.publishing;
    }
    var status = document.getElementById("events-automation-status");
    if (status) status.textContent = modeMessage();
    var poll = document.getElementById("events-poll-count");
    if (poll) {
      poll.textContent = contract.tr("events-poll-label", "Polls: {count} (event-driven)",
        { count: NS.queue ? NS.queue.pollCount : 0 });
    }
  }

  function setMode(mode) {
    state.mode = mode || "loading";
    if (state.mode !== "live") state.publishing = false;
    setStatus();
  }

  function setQueueStatus(status) {
    if (state.mode === "denied" || state.mode === "unavailable") return;
    setMode(status === "live" ? "live" : "unavailable");
  }

  function publishTestEvent() {
    if (!NS.queue || typeof NS.queue.publish !== "function") {
      setResult(contract.tr("events-automation-publish-unavailable",
        "The event service is unavailable. The test event was not published."));
      return;
    }
    var event = contract.makeEvent("sheet.exported", {
      doc_id: "sheet_456",
      metadata: { title: "Quarterly report" }
    });
    state.publishing = true;
    setResult(contract.tr("events-automation-publishing", "Publishing {type}…",
      { type: event.type }));
    setStatus();
    Promise.resolve(NS.queue.publish(event)).then(function (result) {
      state.publishing = false;
      var id = result && result.event_id ? result.event_id : "";
      var type = result && result.event_type ? result.event_type : event.type;
      setResult(contract.tr("events-automation-published",
        "Published {type} — event {id}. Waiting for the native subscription reaction…",
        { type: type, id: id }));
      setStatus();
    }).catch(function (error) {
      state.publishing = false;
      var code = error && error.status;
      if (code === 401 || code === 403) {
        setResult(contract.tr("events-automation-publish-denied",
          "Not authorized to publish events. Ask an administrator."));
      } else if (code === 0) {
        setResult(contract.tr("events-automation-publish-uncertain",
          "The publish acknowledgment was lost. Refresh before publishing again."));
      } else {
        setResult(contract.tr("events-automation-publish-unavailable",
          "The event service is unavailable. The test event was not published."));
      }
      setStatus();
    });
  }

  function bind() {
    var button = document.getElementById("events-export-btn");
    if (!button || button.dataset.gbBound === "1") return;
    button.dataset.gbBound = "1";
    button.addEventListener("click", function () {
      if (state.mode !== "live" || state.publishing) return;
      publishTestEvent();
    });
  }

  var subscription = {
    id: SUBSCRIPTION.id,
    bot_id: SUBSCRIPTION.bot_id,
    event_type: SUBSCRIPTION.event_type,
    onEnvelope: logReaction
  };
  function init() {
    bind();
    setStatus();
  }

  function subscribeQueue() {
    NS.queue.subscribe(subscription);
  }

  NS.automation = {
    init: init,
    setMode: setMode,
    setQueueStatus: setQueueStatus,
    setResult: setResult,
    // #3363 — the queue is replaced when the live API answers; re-attach the
    // same subscription to the new queue instead of stacking listeners.
    resubscribe: function () {
      subscribeQueue();
      setStatus();
    },
    state: state
  };
})(window);
