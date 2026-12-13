"use strict";
(function (window) {
  "use strict";
  var NS = window.GBEvents;
  if (!NS || !NS.contract) return;
  var contract = NS.contract;

  function tr(key, fallback, params) {
    return contract.tr(key, fallback, params);
  }

  function node(tag, className, text) {
    var el = document.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined) el.textContent = text;
    return el;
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

  // Contextual Chat handoff (#3464/#3475): only an authorized event reference
  // and its delivery status leave the inspector. The removable chip, editable
  // question and draft preservation live in the shared entity-chat helper.
  function updateChat(event, statusText) {
    var state = NS.stream && NS.stream.state;
    var host = document.getElementById("events-chat-context");
    if (!state || !host || !window.GBEntityChat ||
        typeof window.GBEntityChat.attach !== "function") return;
    if (!state.chat) {
      state.chat = window.GBEntityChat.attach(host, {
        id: "event",
        entity: { type: "event", id: "", name: "" },
        context: "",
        question: tr("events-chat-question",
          "Explain the delivery failure and safe next checks."),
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
        "Event {type} ({id}), status {status}. No payload, headers or addresses.",
        {
          type: event.type, id: event.id, status: statusText || ""
        }),
      question: tr("events-chat-question",
        "Explain the delivery failure and safe next checks.")
    });
  }

  NS.streamView = {
    isAdmin: isAdmin,
    setButton: setButton,
    focusTimelineEvent: focusTimelineEvent,
    focusInspectorAction: focusInspectorAction,
    updateChat: updateChat
  };
})(window);
