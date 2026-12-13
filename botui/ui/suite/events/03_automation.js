"use strict";
(function (window) {
  "use strict";
  var NS = window.GBEvents;
  if (!NS || !NS.contract) return;
  var contract = NS.contract;

  var SUBSCRIPTION = {
    id: "sub_native_audit_log",
    bot_id: "automation-bot",
    event_type: contract.canonical("sheet.exported")
  };

  function reactionCount() {
    var list = document.getElementById("events-automation-log");
    return list ? list.children.length : 0;
  }

  function logReaction(envelope) {
    var list = document.getElementById("events-automation-log");
    if (!list) return;
    var item = document.createElement("li");
    item.textContent = contract.tr("events-automation-log-line",
      "Automation reacted to {type} — event {id}",
      {
        event: envelope.event_type,
        type: envelope.event_type,
        id: envelope.event_id
      });
    list.appendChild(item);
    setStatus();
  }

  function setStatus() {
    var status = document.getElementById("events-automation-status");
    if (status) {
      status.textContent = contract.tr("events-automation-status",
        "Reactions: {count}", { count: reactionCount() });
    }
    var poll = document.getElementById("events-poll-count");
    if (poll) {
      poll.textContent = contract.tr("events-poll-label", "Polls: {count} (event-driven)",
        { count: NS.queue.pollCount });
    }
  }

  function bind() {
    var button = document.getElementById("events-export-btn");
    if (!button || button.dataset.gbBound === "1") return;
    button.dataset.gbBound = "1";
    button.addEventListener("click", function () {
      var event = contract.makeEvent("sheet.exported", {
        doc_id: "sheet_456",
        metadata: { title: "Quarterly report" }
      });
      NS.queue.publish(event);
      setStatus();
    });
  }

  var subscription = {
    id: SUBSCRIPTION.id,
    bot_id: SUBSCRIPTION.bot_id,
    event_type: SUBSCRIPTION.event_type,
    onEnvelope: logReaction
  };
  var subscribed = false;

  function subscribeQueue() {
    NS.queue.subscribe(subscription);
    subscribed = true;
  }

  function init() {
    bind();
    if (!subscribed) subscribeQueue();
    setStatus();
  }

  NS.automation = {
    init: init,
    // #3363 — the queue is replaced when the live API answers; re-attach the
    // same subscription to the new queue instead of stacking listeners.
    resubscribe: function () {
      subscribed = false;
      subscribeQueue();
      setStatus();
    }
  };
})(window);
