"use strict";
(function (window) {
  "use strict";
  var NS = window.GBEvents;
  if (!NS || !NS.contract) return;
  var contract = NS.contract;

  // #3363 — the panel had one lie for every outcome: a missing key, a denied
  // account and a dead service all said "No dead letter for that key", and a
  // service failure was papered over with a simulated dead letter. The state
  // below is explicit so unavailable, empty, denied and ready are four
  // different surfaces.
  var state = "loading";
  var stateMessage = "";
  var retryHandler = null;

  function cell(row, value) {
    var td = document.createElement("td");
    td.textContent = value;
    row.appendChild(td);
    return td;
  }

  function setButton(button, iconName, text) {
    if (!button) return;
    button.textContent = "";
    if (window.GBIcons && typeof window.GBIcons.html === "function" &&
        window.GBIcons.names.indexOf(iconName) !== -1) {
      var icon = document.createElement("span");
      icon.className = "events-icon";
      icon.setAttribute("aria-hidden", "true");
      icon.innerHTML = window.GBIcons.html(iconName, 14);
      button.appendChild(icon);
    }
    button.appendChild(document.createTextNode(text));
  }

  function stateRow(label, options) {
    var tbody = document.getElementById("events-dlq");
    if (!tbody) return;
    var row = document.createElement("tr");
    var td = document.createElement("td");
    td.colSpan = 4;
    td.setAttribute("role", "status");
    td.setAttribute("aria-live", "polite");
    td.textContent = label;
    var handler = options && options.handler ? options.handler : retryHandler;
    if (options && options.retry && typeof handler === "function") {
      var button = document.createElement("button");
      button.type = "button";
      button.className = "events-btn";
      button.style.marginLeft = "8px";
      setButton(button, "refresh", options.retryKey
        ? contract.tr(options.retryKey, options.retryFallback || "Try again")
        : contract.tr("action-retry", "Try again"));
      button.addEventListener("click", handler);
      td.appendChild(button);
    }
    row.appendChild(td);
    tbody.appendChild(row);
  }

  function staleText() {
    var status = NS.delivery && NS.delivery.refreshErrorStatus;
    if (status === 401 || status === 403) {
      return contract.tr("events-list-stale-denied",
        "The queue list could not be refreshed: administrator access is required. The last confirmed outcome is kept.");
    }
    return contract.tr("events-list-stale",
      "The queue list could not be refreshed. The last confirmed outcome is kept; retry the read without replaying.");
  }

  function retryRead() {
    if (!NS.delivery || typeof NS.delivery.refresh !== "function") return;
    Promise.resolve(NS.delivery.refresh()).then(function () {
      render();
      if (NS.stream && typeof NS.stream.render === "function") NS.stream.render();
    }).catch(function () {
      render();
    });
  }

  function render() {
    var tbody = document.getElementById("events-dlq");
    if (!tbody) return;
    tbody.textContent = "";
    var button = document.getElementById("events-replay-btn");
    if (button) {
      button.disabled = state !== "ready" || !keyToReplay();
      setButton(button, "repeat", contract.tr("events-replay-button", "Replay dead letter"));
    }

    if (state === "loading") {
      stateRow(contract.tr("events-state-loading", "Loading dead letters…"));
      return;
    }
    if (state === "denied") {
      stateRow(stateMessage || contract.tr("events-state-denied",
        "Replay requires an administrator account. Nothing can be delivered from here."));
      return;
    }
    if (state === "unavailable") {
      stateRow(stateMessage || contract.tr("events-state-unavailable",
        "The events service is unavailable. Replay stays disabled until it returns."), { retry: true });
      return;
    }

    var stale = !!(NS.delivery && typeof NS.delivery.isStale === "function" &&
      NS.delivery.isStale());
    if (stale) {
      stateRow(staleText(), {
        retry: true,
        handler: retryRead,
        retryKey: "events-list-retry",
        retryFallback: "Retry read"
      });
    }
    var letters = NS.delivery ? NS.delivery.list() : [];
    if (!letters.length) {
      if (!stale) stateRow(contract.tr("events-empty", "No dead letters."));
      return;
    }
    letters.forEach(function (letter) {
      var row = document.createElement("tr");
      row.dataset.key = letter.idempotency_key;
      cell(row, letter.event_type);
      cell(row, letter.idempotency_key);
      cell(row, String(letter.attempts));
      cell(row, contract.tr("events-status-dead", "Dead lettered"));
      tbody.appendChild(row);
    });
  }

  function setState(next, text, handler) {
    state = next;
    stateMessage = text || "";
    if (typeof handler === "function") retryHandler = handler;
    render();
    var status = document.getElementById("events-replay-status");
    if (status) {
      status.textContent = state === "denied" || state === "unavailable" ? stateMessage : "";
    }
  }

  function message(result) {
    var status = document.getElementById("events-replay-status");
    if (!status) return;
    var out;
    if (result.status === "delivered") {
      out = contract.tr("events-replay-delivered", "Delivered once for {key}.",
        { key: result.key });
    } else if (result.status === "idempotent") {
      out = contract.tr("events-replay-idempotent",
        "Already delivered for {key} — no second delivery.",
        { key: result.key });
    } else if (result.status === "uncertain") {
      out = contract.tr("events-replay-uncertain",
        "The replay acknowledgment was lost for {key}. Delivery may have occurred — refresh the queue before trying again.",
        { key: result.key });
    } else if (result.status === "empty") {
      out = contract.tr("events-replay-empty", "No dead letters to replay.");
    } else if (result.status === "denied") {
      out = contract.tr("events-replay-denied",
        "Not authorized to replay events. Ask an administrator.");
    } else if (result.status === "unavailable") {
      out = contract.tr("events-replay-unavailable",
        "The replay service is unavailable. Delivery was not confirmed — refresh the queue before trying again.");
    } else {
      out = contract.tr("events-replay-not-found", "No dead letter found for {key}",
        { key: result.key });
    }
    status.textContent = out;
  }

  function updateReceipt() {
    var el = document.getElementById("events-delivery-count");
    if (!el) return;
    var outcome = NS.delivery && NS.delivery.lastOutcome;
    if (!outcome || (outcome.status !== "delivered" && outcome.status !== "idempotent")) {
      el.textContent = "";
      return;
    }
    el.textContent = contract.tr("events-delivery-receipt",
      "Server receipt recorded for {key}", { key: outcome.key });
  }

  function failureKind(error) {
    var status = error && error.status;
    if (status === 404) return "not_found";
    if (status === 0) return "uncertain";
    return status === 401 || status === 403 ? "denied" : "unavailable";
  }

  function keyToReplay() {
    var letters = NS.delivery ? NS.delivery.list() : [];
    if (letters.length) return letters[0].idempotency_key;
    if (NS.delivery && NS.delivery.lastKey) return NS.delivery.lastKey;
    return "";
  }

  function bind() {
    var button = document.getElementById("events-replay-btn");
    if (!button || button.dataset.gbBound === "1") return;
    button.dataset.gbBound = "1";
    button.addEventListener("click", function () {
      if (state !== "ready") return;
      var key = keyToReplay();
      if (!key) {
        message({ status: "empty" });
        return;
      }
      button.disabled = true;
      Promise.resolve(NS.delivery.replay(key)).then(function (result) {
        message(result);
        updateReceipt();
        render();
        if (NS.stream && typeof NS.stream.render === "function") NS.stream.render();
      }).catch(function (error) {
        var kind = failureKind(error);
        if (kind === "denied") {
          NS.admin.setState("denied", contract.tr("events-state-denied",
            "Replay requires an administrator account. Nothing can be delivered from here."));
          return;
        }
        button.disabled = false;
        message({ status: kind, key: key });
        render();
      });
    });
  }

  NS.admin = {
    render: render,
    bind: bind,
    setState: setState,
    message: message,
    updateReceipt: updateReceipt,
    retryRead: retryRead,
    retry: function () { return typeof retryHandler === "function" ? retryHandler() : null; }
  };
})(window);
