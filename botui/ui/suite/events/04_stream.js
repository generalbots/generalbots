"use strict";
(function (window) {
  "use strict";
  var NS = window.GBEvents;
  if (!NS || !NS.contract) return;
  var contract = NS.contract;
  var MAX_EVENTS = 300;

  function tr(key, fallback, params) {
    return contract.tr(key, fallback, params);
  }

  // Defensive role lookup, same contract as 99_init.js: a missing helper is
  // "not an administrator", never a reason to abort the panel.
  function isAdmin() {
    try {
      if (window.AuthService && typeof window.AuthService.isAdmin === "function") {
        return !!window.AuthService.isAdmin();
      }
      if (window.GBAuth && typeof window.GBAuth.isAdmin === "function") {
        return !!window.GBAuth.isAdmin();
      }
    } catch (error) {
      console.warn("Events: role lookup failed", error);
    }
    return document.body.classList.contains("is-admin");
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
    filter: "",
    started: false,
    status: "idle",
    statusMessage: "",
    close: null,
    chat: null,
    chatEventId: ""
  };

  function icon(name) {
    var span = node("span", "events-icon");
    span.setAttribute("aria-hidden", "true");
    if (window.GBIcons && typeof window.GBIcons.html === "function" &&
        window.GBIcons.names.indexOf(name) !== -1) {
      span.innerHTML = window.GBIcons.html(name, 14);
    }
    return span;
  }

  function setButton(button, iconName, text) {
    if (!button) return;
    button.textContent = "";
    if (iconName) button.appendChild(icon(iconName));
    button.appendChild(document.createTextNode(text));
  }

  function normalize(envelope) {
    var payload = envelope.payload || {};
    var occurred = payload.occurred_at || envelope.enqueued_at || "";
    return {
      id: envelope.event_id || payload.event_id || "",
      type: envelope.event_type || payload.type || "event",
      correlation: payload.doc_id || payload.workspace_id || payload.event_id ||
        envelope.event_id || "",
      occurredAt: occurred,
      enqueuedAt: envelope.enqueued_at || "",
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
      setButton(pause, state.paused ? "play" : "pause",
        state.paused ? tr("events-resume", "Resume") : tr("events-pause", "Pause"));
      pause.setAttribute("aria-pressed", state.paused ? "true" : "false");
    }
    var retry = document.getElementById("events-stream-retry");
    if (retry) {
      retry.hidden = state.status !== "unavailable";
      setButton(retry, "refresh", tr("events-stream-retry", "Retry"));
      retry.setAttribute("aria-label", tr("events-stream-retry-aria", "Retry the event stream"));
      retry.title = tr("events-stream-retry-aria", "Retry the event stream");
    }
    var unread = document.getElementById("events-unread");
    if (unread) {
      unread.textContent = state.unread > 0
        ? tr("events-unread", "{count} new while paused", { count: state.unread })
        : "";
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
        ? tr("events-stream-unavailable",
          "The event stream is unavailable. Retry or publish an event to reconnect.")
        : state.status === "connecting"
          ? tr("events-stream-connecting", "Connecting to the event stream…")
          : tr("events-timeline-empty",
            "No events yet. Publish one or wait for a delivery to arrive.");
      list.appendChild(node("li", "events-timeline-empty", empty));
      return;
    }
    var groups = [];
    var index = {};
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
      header.appendChild(node("span", "events-group-label",
        tr("events-correlation", "Correlation reference")));
      header.appendChild(node("code", "events-group-ref", group.key));
      li.appendChild(header);
      var items = node("ol", "events-group-events");
      group.items.forEach(function (event) {
        var row = node("li", "events-event");
        row.dataset.eventId = event.id;
        if (state.selected && state.selected.id === event.id) row.classList.add("is-selected");
        var button = node("button", "events-event-open");
        button.type = "button";
        button.setAttribute("aria-pressed", state.selected && state.selected.id === event.id ? "true" : "false");
        button.appendChild(node("span", "events-event-type", event.type));
        button.appendChild(node("span", "events-event-occurred",
          tr("events-occurred", "Occurred {time}", {
            time: event.occurredAt ? String(event.occurredAt).replace("T", " ").slice(0, 19) : "—"
          })));
        button.appendChild(node("span", "events-event-status", deliveryStatus(event)));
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
    fact(tr("events-col-key", "Idempotency key"), (deadLetterFor(event.id) || {}).idempotency_key, true);
    fact(tr("events-subscription", "Subscription"), event.subscription, true);
    host.appendChild(table);

    var letter = deadLetterFor(event.id);
    var scope = node("div", "events-replay-scope");
    scope.appendChild(node("p", "", letter
      ? tr("events-replay-scope",
        "Replay scope: one dead letter for this tenant, delivered at most once. Selecting an event never replays it.")
      : tr("events-replay-scope-live",
        "This event is not dead-lettered, so there is nothing to replay.")));
    if (letter) {
      var button = node("button", "events-btn primary");
      button.type = "button";
      setButton(button, "refresh", tr("events-replay-now", "Replay this delivery"));
      button.addEventListener("click", function () { replay(letter, button); });
      scope.appendChild(button);
    }
    var status = node("p", "events-status");
    status.id = "events-inspector-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    scope.appendChild(status);
    host.appendChild(scope);
    updateChat(event);
  }

  function updateChat(event) {
    var host = document.getElementById("events-chat-context");
    if (!host || !window.GBEntityChat || typeof window.GBEntityChat.attach !== "function") return;
    if (!state.chat) {
      state.chat = window.GBEntityChat.attach(host, {
        id: "event",
        entity: { type: "event", id: "", name: "" },
        context: "",
        question: tr("events-chat-question",
          "Explain the delivery failure and safe next checks."),
        // #3475 — authorization is checked again when Chat resolves the
        // reference. The handoff carries only IDs and status, never a payload,
        // a header or a webhook address.
        recheck: function () {
          if (!isAdmin()) {
            return {
              allowed: false,
              message: tr("events-chat-denied",
                "Chat needs an administrator session for this event.")
            };
          }
          if (!state.selected || state.selected.id !== state.chatEventId) {
            return {
              allowed: false,
              message: tr("events-chat-gone",
                "This event is no longer in the timeline. Select it again to ask about it.")
            };
          }
          return { allowed: true };
        }
      });
    }
    if (!event) {
      state.chatEventId = "";
      state.chat.update({ context: "", entity: { type: "event", id: "", name: "" } });
      return;
    }
    state.chatEventId = event.id;
    state.chat.update({
      entity: { type: "event", id: event.id, name: event.type },
      context: tr("events-chat-context",
        "Event {type} ({id}), status {status}, correlation {correlation}, occurred {time}. No payload, headers or addresses.",
        {
          type: event.type, id: event.id, status: deliveryStatus(event),
          correlation: event.correlation,
          time: event.occurredAt ? String(event.occurredAt).slice(0, 19) : "—"
        }),
      question: tr("events-chat-question",
        "Explain the delivery failure and safe next checks.")
    });
  }

  function replay(letter, button) {
    var status = document.getElementById("events-inspector-status");
    if (!NS.delivery || typeof NS.delivery.replay !== "function") {
      if (status) status.textContent = tr("events-replay-unavailable",
        "The replay service did not answer. Nothing was delivered — try again.");
      return;
    }
    button.disabled = true;
    NS.delivery.replay(letter.idempotency_key).then(function (result) {
      if (status) {
        status.textContent = result.status === "delivered"
          ? tr("events-replay-delivered", "Delivered once for {key} (total {count}).",
            { key: result.key, count: result.count })
          : tr("events-replay-idempotent",
            "Already delivered for {key} — no second delivery (total {count}).",
            { key: result.key, count: result.count });
      }
      renderInspector();
      renderTimeline();
      focusInspectorAction();
      if (NS.admin && typeof NS.admin.render === "function") NS.admin.render();
    }).catch(function (error) {
      if (status) {
        status.textContent = error && (error.status === 401 || error.status === 403)
          ? tr("events-replay-denied", "Not authorized to replay events. Ask an administrator.")
          : tr("events-replay-unavailable",
            "The replay service did not answer. Nothing was delivered — try again.");
      }
      button.disabled = false;
      button.focus();
    });
  }

  function focusTimelineEvent(eventId) {
    var row = document.querySelector('.events-event[data-event-id="' + eventId + '"]');
    var button = row ? row.querySelector(".events-event-open") : null;
    if (button) button.focus({ preventScroll: true });
    return !!button;
  }

  function focusInspectorAction() {
    var button = document.querySelector(".events-inspector .events-btn");
    if (button) button.focus({ preventScroll: true });
    return !!button;
  }

  function select(event) {
    state.selected = event;
    renderTimeline();
    renderInspector();
    focusTimelineEvent(event.id);
  }

  function onEnvelope(envelope) {
    if (!envelope || !envelope.event_type) return;
    if (state.seenTypes.indexOf(envelope.event_type) === -1) {
      state.seenTypes.push(envelope.event_type);
      renderFilter();
    }
    var event = normalize(envelope);
    if (!event.id) return;
    state.events.unshift(event);
    if (state.events.length > MAX_EVENTS) state.events.length = MAX_EVENTS;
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
        focusTimelineEvent(selected.id);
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
        state.status = "live";
        state.statusMessage = "";
        renderToolbar();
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
