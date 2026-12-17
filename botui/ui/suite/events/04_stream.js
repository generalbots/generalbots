"use strict";
(function (window) {
  "use strict";
  var NS = window.GBEvents;
  if (!NS || !NS.contract) return;
  var contract = NS.contract;
  var MAX_EVENTS = 300;
  // Fields a re-delivered envelope may refresh; key/seq/order stay put so the
  // row is never duplicated or reordered by a repeat delivery.
  var FIELDS = ["id", "type", "correlation", "occurredAt", "enqueuedAt", "subscription", "workspace", "actor", "rawId"];

  function tr(key, fallback, params) {
    return contract.tr(key, fallback, params);
  }

  function node(tag, className, text) {
    var el = document.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined) el.textContent = text;
    return el;
  }

  var state = {
    events: [],
    seenTypes: [],
    paused: false,
    unread: 0,
    selected: null,
    markedId: "",
    markNotice: "",
    markHidden: false,
    filter: "",
    started: false,
    status: "idle",
    statusMessage: "",
    close: null,
    chat: null,
    chatEventId: "",
    sequence: 0,
    local: 0
  };

  // Newest-first timeline order: the delivery time leads, occurrence breaks
  // ties; an envelope without a timestamp sorts above dated ones.
  function rank(value) {
    var stamp = typeof value === "number" ? value : /^\d+$/.test(String(value || "")) ? Number(value) : Date.parse(value || "");
    return isFinite(stamp) ? stamp : Infinity;
  }

  function normalize(envelope) {
    var payload = envelope.payload || {};
    var occurred = payload.occurred_at || envelope.enqueued_at || "";
    var id = envelope.event_id || payload.event_id || "";
    return {
      key: id || envelope.id || "",
      id: id,
      type: envelope.event_type || payload.type || "event",
      correlation: payload.doc_id || payload.workspace_id || payload.event_id ||
        envelope.event_id || "",
      occurredAt: occurred,
      enqueuedAt: envelope.enqueued_at || "",
      order: rank(envelope.enqueued_at || occurred),
      subscription: envelope.subscription_id || "",
      workspace: payload.workspace_id || "",
      actor: payload.actor_id || "",
      rawId: envelope.id || ""
    };
  }

  function deadLetterFor(eventId) {
    var letters = NS.delivery && typeof NS.delivery.list === "function" ? NS.delivery.list() : [];
    for (var i = 0; i < letters.length; i += 1) {
      if (letters[i].event_id === eventId) return letters[i];
    }
    return null;
  }

  function deliveryStatus(event) {
    if (!event) return "";
    if (NS.delivery && typeof NS.delivery.isDelivered === "function" && NS.delivery.isDelivered(event.id)) {
      return tr("events-delivery-delivered", "Delivered");
    }
    return deadLetterFor(event.id)
      ? tr("events-delivery-dead", "Dead-lettered")
      : tr("events-delivery-queued", "Queued for subscribers");
  }

  function matches(event) {
    if (!state.filter) return true;
    return event.type === state.filter;
  }

  function renderFilter() {
    var select = document.getElementById("events-filter");
    if (!select) return;
    var current = state.filter;
    select.textContent = "";
    var all = node("option", "", tr("events-filter-all", "All events"));
    all.value = "";
    select.appendChild(all);
    var names = contract.EVENT_NAMES.slice();
    state.seenTypes.forEach(function (name) {
      if (names.indexOf(name) === -1) names.push(name);
    });
    names.sort().forEach(function (name) {
      var option = node("option", "", name);
      option.value = name;
      select.appendChild(option);
    });
    select.value = current;
  }

  function renderToolbar() {
    var pause = document.getElementById("events-pause-btn");
    if (pause) {
      var pauseLabel = state.paused ? tr("events-resume", "Resume") : tr("events-pause", "Pause");
      if (NS.streamView) {
        NS.streamView.setButton(pause, state.paused ? "play" : "pause", pauseLabel);
      } else {
        pause.textContent = pauseLabel;
      }
      pause.setAttribute("aria-pressed", state.paused ? "true" : "false");
    }
    var retry = document.getElementById("events-stream-retry");
    if (retry) {
      retry.hidden = state.status !== "unavailable";
      if (NS.streamView) {
        NS.streamView.setButton(retry, "refresh", tr("events-stream-retry", "Retry"));
      } else {
        retry.textContent = tr("events-stream-retry", "Retry");
      }
      retry.setAttribute("aria-label", tr("events-stream-retry-aria", "Retry the event stream"));
      retry.title = tr("events-stream-retry-aria", "Retry the event stream");
    }
    var unread = document.getElementById("events-unread");
    if (unread) {
      unread.textContent = state.unread > 0
        ? tr("events-unread", "{count} new while paused", { count: state.unread }) : "";
      unread.hidden = state.unread === 0;
    }
    var status = document.getElementById("events-stream-status");
    if (status) {
      var message = "";
      if (state.status === "connecting") {
        message = tr("events-stream-connecting", "Connecting to the event stream…");
      } else if (state.status === "unavailable") {
        message = state.statusMessage || tr("events-stream-unavailable",
          "The event stream is unavailable. Retry or publish an event to reconnect.");
      }
      status.textContent = message;
      status.hidden = !message;
    }
  }

  function renderTimeline() {
    var list = document.getElementById("events-timeline");
    if (!list) return;
    var visible = state.events.filter(matches);
    list.textContent = "";
    if (!visible.length) {
      var empty = state.status === "unavailable"
        ? tr("events-stream-unavailable", "The event stream is unavailable. Retry or publish an event to reconnect.")
        : state.status === "connecting"
          ? tr("events-stream-connecting", "Connecting to the event stream…")
          : tr("events-timeline-empty", "No events yet. Publish one or wait for a delivery to arrive.");
      list.appendChild(node("li", "events-timeline-empty", empty));
      return;
    }
    var groups = [], index = {};
    visible.forEach(function (event) {
      var key = event.correlation || "—";
      if (!index[key]) {
        index[key] = { key: key, items: [] };
        groups.push(index[key]);
      }
      index[key].items.push(event);
    });
    groups.forEach(function (group) {
      var li = node("li", "events-group");
      var header = node("div", "events-group-head");
      header.appendChild(node("span", "events-group-label", tr("events-correlation", "Correlation reference")));
      header.appendChild(node("code", "events-group-ref", group.key));
      li.appendChild(header);
      var items = node("ol", "events-group-events");
      group.items.forEach(function (event) {
        var row = node("li", "events-event");
        row.dataset.eventId = event.id;
        if (state.selected && state.selected.id === event.id) row.classList.add("is-selected");
        if (state.markedId && state.markedId === event.id) row.classList.add("is-marked");
        var button = node("button", "events-event-open");
        button.type = "button";
        button.setAttribute("aria-pressed", state.selected && state.selected.id === event.id ? "true" : "false");
        button.appendChild(node("span", "events-event-type", event.type));
        var when = event.occurredAt ? String(event.occurredAt).replace("T", " ").slice(0, 19) : "—";
        button.appendChild(node("span", "events-event-occurred",
          tr("events-occurred", "Occurred {time}", { time: when })));
        button.appendChild(node("span", "events-event-status", deliveryStatus(event)));
        if (state.markedId && state.markedId === event.id) {
          button.appendChild(node("span", "events-event-mark", tr("events-marked", "Marked")));
        }
        button.addEventListener("click", function () { select(event); });
        row.appendChild(button);
        items.appendChild(row);
      });
      li.appendChild(items);
      list.appendChild(li);
    });
  }

  function renderInspector() {
    var host = document.getElementById("events-inspector");
    if (!host) return;
    host.textContent = "";
    var event = state.selected;
    if (!event) {
      host.appendChild(node("p", "events-inspector-empty",
        tr("events-inspector-empty", "Select an event to inspect it.")));
      return;
    }
    host.appendChild(node("h4", "events-inspector-title", event.type));
    var table = node("dl", "events-inspector-facts");
    function fact(label, value, mono) {
      var dt = node("dt", "", label);
      var dd = node("dd", mono ? "events-mono" : "", value || "—");
      table.append(dt, dd);
    }
    fact(tr("events-correlation", "Correlation reference"), event.correlation, true);
    fact(tr("events-occurs", "Occurred at"), event.occurredAt, true);
    fact(tr("events-enqueued", "Delivered to queue at"), event.enqueuedAt, true);
    fact(tr("events-col-event", "Event"), event.id, true);
    fact(tr("events-col-status", "Delivery status"), deliveryStatus(event));
    fact(tr("events-col-attempts", "Attempts"), String((deadLetterFor(event.id) || {}).attempts || 0));
    var deliveredKey = NS.delivery && typeof NS.delivery.deliveredKeyFor === "function"
      ? NS.delivery.deliveredKeyFor(event.id) : "";
    fact(tr("events-col-key", "Idempotency key"),
      (deadLetterFor(event.id) || {}).idempotency_key || deliveredKey, true);
    fact(tr("events-subscription", "Subscription"), event.subscription, true);
    host.appendChild(table);

    var markActions = node("div", "events-mark-actions");
    var markButton = node("button", "events-btn");
    markButton.type = "button";
    if (state.markedId === event.id) {
      markButton.textContent = tr("events-clear-mark", "Clear mark");
      markButton.addEventListener("click", function () {
        state.markedId = "";
        state.markNotice = "";
        state.markHidden = false;
        renderTimeline();
        renderInspector();
      });
    } else {
      markButton.textContent = tr("events-mark-review", "Mark for review");
      markButton.addEventListener("click", function () {
        state.markedId = event.id;
        state.markNotice = "";
        state.markHidden = false;
        renderTimeline();
        renderInspector();
      });
    }
    markActions.appendChild(markButton);
    if (state.markedId && state.markedId !== event.id) {
      var returnButton = node("button", "events-btn");
      returnButton.type = "button";
      returnButton.textContent = tr("events-return-to-mark", "Return to mark");
      returnButton.addEventListener("click", returnToMark);
      markActions.appendChild(returnButton);
    }
    host.appendChild(markActions);
    if (state.markNotice) {
      var markStatus = node("p", "events-status", state.markNotice);
      markStatus.setAttribute("role", "status");
      host.appendChild(markStatus);
      if (state.markHidden && state.markedId) {
        var reveal = node("button", "events-btn");
        reveal.type = "button";
        reveal.textContent = tr("events-reveal-mark", "Reveal marked event");
        reveal.addEventListener("click", function () {
          state.filter = "";
          state.markNotice = "";
          state.markHidden = false;
          renderFilter();
          returnToMark();
        });
        host.appendChild(reveal);
      }
    }

    var letter = deadLetterFor(event.id);
    var scope = node("div", "events-replay-scope");
    scope.appendChild(node("p", "", letter
      ? tr("events-replay-scope", "Replay scope: one dead letter for this tenant, delivered at most once. Selecting an event never replays it.")
      : tr("events-replay-scope-live", "This event is not dead-lettered, so there is nothing to replay.")));
    if (letter) {
      var button = node("button", "events-btn primary");
      button.type = "button";
      var replayLabel = tr("events-replay-now", "Replay this delivery");
      if (NS.streamView) {
        NS.streamView.setButton(button, "refresh", replayLabel);
      } else {
        button.textContent = replayLabel;
      }
      button.addEventListener("click", function () { replay(letter, button); });
      scope.appendChild(button);
    }
    var status = node("p", "events-status");
    status.id = "events-inspector-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    scope.appendChild(status);
    host.appendChild(scope);
    if (NS.streamView) NS.streamView.updateChat(event, deliveryStatus(event));
  }

  function replay(letter, button) {
    var status = document.getElementById("events-inspector-status");
    if (!NS.delivery || typeof NS.delivery.replay !== "function") {
      if (status) status.textContent = tr("events-replay-unavailable",
        "The replay service is unavailable. Delivery was not confirmed — refresh the queue before trying again.");
      return;
    }
    button.disabled = true;
    NS.delivery.replay(letter.idempotency_key).then(function (result) {
      var text = result.status === "delivered"
        ? tr("events-replay-delivered", "Delivered once for {key}.", { key: result.key })
        : tr("events-replay-idempotent", "Already delivered for {key} — no second delivery.", { key: result.key });
      if (status) status.textContent = text;
      renderInspector();
      renderTimeline();
      var nextStatus = document.getElementById("events-inspector-status");
      if (nextStatus) nextStatus.textContent = text;
      if (NS.streamView) NS.streamView.focusInspectorAction();
      if (NS.admin && typeof NS.admin.render === "function") NS.admin.render();
      if (NS.admin && typeof NS.admin.updateReceipt === "function") NS.admin.updateReceipt();
    }).catch(function (error) {
      if (status) {
        var code = error && error.status;
        if (code === 401 || code === 403) {
          status.textContent = tr("events-replay-denied", "Not authorized to replay events. Ask an administrator.");
        } else if (code === 404) {
          status.textContent = tr("events-replay-not-found", "No dead letter found for {key}",
            { key: letter.idempotency_key });
        } else if (code === 0) {
          status.textContent = tr("events-replay-uncertain",
            "The replay acknowledgment was lost for {key}. Delivery may have occurred — refresh the queue before trying again.",
            { key: letter.idempotency_key });
        } else {
          status.textContent = tr("events-replay-unavailable",
            "The replay service is unavailable. Delivery was not confirmed — refresh the queue before trying again.");
        }
      }
      button.disabled = false;
      button.focus();
    });
  }

  function select(event) {
    state.selected = event;
    renderTimeline();
    renderInspector();
    if (NS.streamView) NS.streamView.focusTimelineEvent(event.id);
  }

  function returnToMark() {
    if (!state.markedId) return;
    var event = state.events.filter(function (item) { return item.id === state.markedId; })[0];
    if (!event) {
      state.markHidden = false;
      state.markNotice = tr("events-mark-evicted", "The marked event is no longer in the retained timeline.");
      renderInspector();
      return;
    }
    if (!matches(event)) {
      state.markHidden = true;
      state.markNotice = tr("events-mark-hidden", "The marked event is hidden by the current filter.");
      renderInspector();
      return;
    }
    state.markNotice = "";
    state.markHidden = false;
    state.selected = event;
    renderTimeline();
    renderInspector();
    if (NS.streamView) NS.streamView.focusTimelineEvent(event.id);
  }

  function onEnvelope(envelope) {
    if (!envelope || !envelope.event_type) return;
    if (state.seenTypes.indexOf(envelope.event_type) === -1) {
      state.seenTypes.push(envelope.event_type);
      renderFilter();
    }
    var event = normalize(envelope);
    if (!event.key) event.key = "local:" + (state.local += 1);
    if (!event.id) event.id = event.key;
    var duplicate = null;
    for (var d = 0; d < state.events.length && !duplicate; d += 1) {
      if (state.events[d].key === event.key) duplicate = state.events[d];
    }
    if (duplicate) {
      // A repeat delivery refreshes the newest payload in place: never a second
      // row, never a jump, and never a second unread announcement.
      if (duplicate.order <= event.order) {
        FIELDS.forEach(function (name) { duplicate[name] = event[name]; });
      }
      if (state.selected && state.selected.key === duplicate.key) renderInspector();
      if (!state.paused) renderTimeline();
      return;
    }
    event.seq = state.sequence += 1;
    var at = state.events.length;
    for (var i = 0; i < state.events.length; i += 1) {
      var row = state.events[i];
      if (row.order < event.order || (row.order === event.order && row.seq < event.seq)) {
        at = i; break;
      }
    }
    state.events.splice(at, 0, event);
    if (state.events.length > MAX_EVENTS) state.events.length = MAX_EVENTS;
    if (state.markedId && !state.events.some(function (item) { return item.id === state.markedId; })) {
      state.markNotice = tr("events-mark-evicted", "The marked event is no longer in the retained timeline.");
    }
    if (state.paused) {
      state.unread += 1;
      renderToolbar();
      return;
    }
    renderTimeline();
    if (state.selected) renderInspector();
  }

  function togglePause() {
    state.paused = !state.paused;
    if (!state.paused) {
      state.unread = 0;
      renderToolbar();
      renderTimeline();
      var selected = state.selected;
      if (selected) {
        var row = document.querySelector('.events-event[data-event-id="' + selected.id + '"]');
        if (row && row.scrollIntoView) row.scrollIntoView({ block: "nearest" });
        renderInspector();
        if (NS.streamView) NS.streamView.focusTimelineEvent(selected.id);
      }
    } else {
      renderToolbar();
    }
  }

  function bind() {
    var pause = document.getElementById("events-pause-btn");
    if (pause && pause.dataset.gbBound !== "1") {
      pause.dataset.gbBound = "1";
      pause.addEventListener("click", togglePause);
    }
    var filter = document.getElementById("events-filter");
    if (filter && filter.dataset.gbBound !== "1") {
      filter.dataset.gbBound = "1";
      filter.addEventListener("change", function () {
        state.filter = filter.value;
        renderTimeline();
      });
    }
    var retry = document.getElementById("events-stream-retry");
    if (retry && retry.dataset.gbBound !== "1") {
      retry.dataset.gbBound = "1";
      retry.addEventListener("click", retryStream);
    }
    renderFilter();
    renderToolbar();
    if (!document.body.dataset.gbEventsKeys) {
      document.body.dataset.gbEventsKeys = "1";
      document.addEventListener("keydown", function (event) {
        if (!document.getElementById("events-app") || event.target.matches("input, textarea, select")) return;
        if (event.key === "p" || event.key === "P") {
          event.preventDefault();
          togglePause();
          var button = document.getElementById("events-pause-btn");
          if (button) button.focus();
        } else if (event.key === "/") {
          event.preventDefault();
          var filterEl = document.getElementById("events-filter");
          if (filterEl) filterEl.focus();
        } else if ((event.key === "r" || event.key === "R") && state.selected) {
          var action = document.querySelector(".events-inspector .events-btn");
          if (action && !action.disabled) {
            event.preventDefault();
            action.click();
          }
        } else if (event.key === "Escape" && state.selected) {
          state.selected = null;
          renderTimeline();
          renderInspector();
        }
      });
    }
  }

  function setStatus(status, message) {
    state.status = status;
    state.statusMessage = message || "";
    if (status === "unavailable") {
      state.started = false;
      state.close = null;
    }
    renderToolbar();
    renderTimeline();
  }

  function start() {
    if (!document.getElementById("events-app")) return;
    if (state.started || !NS.api || typeof NS.api.openAllStream !== "function") return;
    state.started = true;
    setStatus("connecting");
    state.close = NS.api.openAllStream(onEnvelope, function (status) {
      if (status === "live") {
        setStatus("live");
        return;
      }
      setStatus("unavailable");
    });
  }

  function stop() {
    if (typeof state.close === "function") state.close();
    state.started = false;
    state.close = null;
    if (state.status !== "unavailable") setStatus("idle");
  }

  function retryStream() {
    stop();
    setStatus("connecting");
    start();
  }

  function init() {
    if (!document.getElementById("events-app")) return;
    bind();
    renderTimeline();
    renderInspector();
  }

  NS.stream = {
    init: init,
    start: start,
    stop: stop,
    retry: retryStream,
    render: function () { renderTimeline(); renderInspector(); renderToolbar(); },
    state: state
  };
})(window);
