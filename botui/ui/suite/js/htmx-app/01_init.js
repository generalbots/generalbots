(function (window, document) {
  "use strict";
  var N = (document.__gb_mod_htmx_app = {});
  var S = (N.s = { reconnectAttempts: 0 });
  const config = {
    wsUrl: "/ws",
    apiBase: "/api",
    reconnectDelay: 3000,
    maxReconnectAttempts: 5,
  };

  let wsConnection = null;

  function initHTMX() {
    htmx.config.defaultSwapStyle = "innerHTML";
    htmx.config.defaultSettleDelay = 100;
    htmx.config.timeout = 10000;

    document.body.addEventListener("htmx:responseError", (event) => {
      console.error("HTMX Error:", event.detail);
    });

    document.body.addEventListener("htmx:beforeSwap", (event) => {
      const target = event.detail.target;
      const status = event.detail.xhr?.status;
      const response = event.detail.serverResponse;
      const swapStyle = event.detail.swapStyle || "innerHTML";

      if (!target || status === 404) {
        event.detail.shouldSwap = false;
        console.warn("HTMX swap prevented: target not found or 404 response");
        return;
      }

      if (!document.body.contains(target)) {
        event.detail.shouldSwap = false;
        console.warn("HTMX swap prevented: target not in DOM");
        return;
      }

      if (!target.parentNode) {
        event.detail.shouldSwap = false;
        console.warn("HTMX swap prevented: target has no parent");
        return;
      }

      if (
        !document.body.contains(target.parentNode) &&
        target.parentNode !== document.body &&
        target.parentNode !== document.documentElement
      ) {
        event.detail.shouldSwap = false;
        console.warn("HTMX swap prevented: target parent not in DOM");
        return;
      }

      const insertBasedSwaps = [
        "outerHTML",
        "beforebegin",
        "afterbegin",
        "beforeend",
        "afterend",
      ];
      if (insertBasedSwaps.includes(swapStyle)) {
        try {
          if (
            swapStyle === "outerHTML" &&
            (!target.parentNode || !target.parentNode.contains(target))
          ) {
            event.detail.shouldSwap = false;
            console.warn(
              "HTMX swap prevented: outerHTML target detached from parent",
            );
            return;
          }
        } catch (e) {
          event.detail.shouldSwap = false;
          console.warn("HTMX swap prevented: DOM access error", e);
          return;
        }
      }

      if (!response || response.trim() === "") {
        event.detail.serverResponse = "<!-- empty -->";
        return;
      }

      try {
        const trimmedResponse = response.trim();

        if (
          trimmedResponse.startsWith("<!--") &&
          trimmedResponse.endsWith("-->")
        ) {
          return;
        }

        const parser = new DOMParser();
        const doc = parser.parseFromString(response, "text/html");

        const parseError = doc.querySelector("parsererror");
        if (parseError) {
          console.warn(
            "HTMX swap: Response contains invalid HTML, wrapping in div",
          );
          event.detail.serverResponse = "<div>" + response + "</div>";
        }

        if (
          doc.body &&
          doc.body.children.length === 0 &&
          doc.body.textContent.trim() === ""
        ) {
          if (trimmedResponse.length > 0) {
            console.warn(
              "HTMX swap: Response produced empty DOM, preserving as text",
            );
            event.detail.serverResponse = "<div>" + response + "</div>";
          }
        }
      } catch (e) {
        console.warn("HTMX swap: Error validating response HTML:", e);
        event.detail.serverResponse = "<div>" + response + "</div>";
      }
    });

    document.body.addEventListener("htmx:swapError", (event) => {
      console.error("HTMX swap error:", event.detail);
      event.preventDefault();
    });

    document.body.addEventListener("htmx:afterRequest", (event) => {
      const target = event.detail.target;
      if (target && !document.body.contains(target)) {
        console.warn(
          "HTMX afterRequest: target no longer in DOM, cleanup performed",
        );
      }
    });

    document.body.addEventListener("htmx:onLoadError", (event) => {
      console.error("HTMX load error:", event.detail);
    });

    document.body.addEventListener("htmx:afterSwap", (event) => {
      const messages = document.getElementById("messages");
      if (messages && event.detail.target === messages) {
        messages.scrollTop = messages.scrollHeight;
      }
    });

    document.body.addEventListener("htmx:wsMessage", (event) => {
      handleWebSocketMessage(JSON.parse(event.detail.message));
    });

    document.body.addEventListener("htmx:wsConnecting", () => {
      updateConnectionStatus("connecting");
    });

    document.body.addEventListener("htmx:wsOpen", () => {
      updateConnectionStatus("connected");
    });

    document.body.addEventListener("htmx:wsClose", () => {
      updateConnectionStatus("disconnected");
      attemptReconnect();
    });
  }

  function handleWebSocketMessage(message) {
    const messageType = message.type || message.event;

    if (messageType === "connected") {
      S.reconnectAttempts = 0;
    }

    gbLog.debug("handleWebSocketMessage called with:", { messageType, message });

    if (window.hideLoadingOverlay) {
      setTimeout(window.hideLoadingOverlay, 300);
    }

    if (message.suggestions && Array.isArray(message.suggestions) && message.suggestions.length > 0) {
      clearSuggestions();
      message.suggestions.forEach(suggestion => {
        addSuggestionButton(suggestion.text, suggestion.value || suggestion.text);
      });
    }

    switch (messageType) {
      case "message":
        appendMessage(message);
        break;
      case "notification":
        showNotification(message.text, message.severity);
        break;
      case "status":
        updateStatus(message);
        break;
      case "suggestion":
        addSuggestion(message.text);
        break;
      case "change_theme":
        gbLog.debug("Processing change_theme event, not appending to chat");
        if (message.data) {
          ThemeManager.setThemeFromServer(message.data);
        }
        return;  
      default:
        if (message.text || message.content) {
          gbLog.debug("Unknown message type, treating as chat message:", messageType);
          appendMessage(message);
        } else {
          gbLog.debug("Unknown message type:", messageType, message);
        }
    }
  }

  function clearSuggestions() {
    const suggestionsEl = document.getElementById("suggestions");
    if (suggestionsEl) {
      suggestionsEl.innerHTML = '';
      suggestionsEl.classList.remove('has-bot-suggestions');
    }
  }

  function addSuggestionButton(text, value) {
    const suggestionsEl = document.getElementById("suggestions");
    if (!suggestionsEl) return;

    const chip = document.createElement("button");
    chip.className = "suggestion-chip";
    chip.textContent = text;
    chip.setAttribute("hx-post", "/api/sessions/current/message");
    chip.setAttribute("hx-vals", JSON.stringify({ content: value }));
    chip.setAttribute("hx-target", "#messages");
    chip.setAttribute("hx-swap", "beforeend");

    suggestionsEl.appendChild(chip);
    suggestionsEl.classList.add('has-bot-suggestions');
    htmx.process(chip);
  }

  function appendMessage(message) {
    const messagesEl = document.getElementById("messages");
    if (!messagesEl) return;

    const messageEl = document.createElement("div");
    messageEl.className = `message ${message.sender === "user" ? "user" : "bot"}`;
    
    const isHtml = /<[a-z][\s\S]*>/i.test(message.text);
    const content = isHtml ? message.text : escapeHtml(message.text);
    
    messageEl.innerHTML = `
            <div class="message-content">
                <span class="sender">${message.sender}</span>
                <span class="text">${content}</span>
                <span class="time">${formatTime(message.timestamp)}</span>
            </div>
        `;

    messagesEl.appendChild(messageEl);
    messagesEl.scrollTop = messagesEl.scrollHeight;
  }

  function addSuggestion(text) {
    const suggestionsEl = document.getElementById("suggestions");
    if (!suggestionsEl) return;

    const chip = document.createElement("button");
    chip.className = "suggestion-chip";
    chip.textContent = text;
    chip.setAttribute("hx-post", "/api/sessions/current/message");
    chip.setAttribute("hx-vals", JSON.stringify({ content: text }));
    chip.setAttribute("hx-target", "#messages");
    chip.setAttribute("hx-swap", "beforeend");

    suggestionsEl.appendChild(chip);
    htmx.process(chip);
  }

  function updateConnectionStatus(status) {
    const statusEl = document.getElementById("connectionStatus");
    if (!statusEl) return;

    statusEl.className = `connection-status ${status}`;
    statusEl.textContent = status.charAt(0).toUpperCase() + status.slice(1);
  }

  function updateStatus(message) {
    const statusEl = document.getElementById("status-" + message.id);
    if (statusEl) {
      statusEl.textContent = message.text;
      statusEl.className = `status ${message.severity}`;
    }
  }

  function showNotification(text, type = "info") {
    const notification = document.createElement("div");
    notification.className = `notification ${type}`;
    notification.textContent = text;

    const container = document.getElementById("notifications") || document.body;
    container.appendChild(notification);

    setTimeout(() => {
      notification.classList.add("fade-out");
      setTimeout(() => notification.remove(), 300);
    }, 3000);
  }

  function attemptReconnect() {
    if (S.reconnectAttempts >= config.maxReconnectAttempts) {
      showNotification("Connection lost. Please refresh the page.", "error");
      return;
    }

    S.reconnectAttempts++;
    setTimeout(() => {
      gbLog.debug(`Reconnection attempt ${S.reconnectAttempts}...`);
      htmx.trigger(document.body, "htmx:wsReconnect");
    }, config.reconnectDelay);
  }

  function escapeHtml(value) {
    if (window.GBShared && window.GBShared.html) return window.GBShared.html.escape(value);
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function formatTime(timestamp) {
    if (!timestamp) return "";
    const date = new Date(timestamp);
    return gbFormatTime(date, { locale: "en-US",
      hour: "numeric",
      minute: "2-digit",
      hour12: true,
    });
  }


  N.config = config;
  N.initHTMX = initHTMX;
  N.handleWebSocketMessage = handleWebSocketMessage;
  N.clearSuggestions = clearSuggestions;
  N.addSuggestionButton = addSuggestionButton;
  N.appendMessage = appendMessage;
  N.addSuggestion = addSuggestion;
  N.updateConnectionStatus = updateConnectionStatus;
  N.updateStatus = updateStatus;
  N.showNotification = showNotification;
  N.attemptReconnect = attemptReconnect;
  N.escapeHtml = escapeHtml;
  N.formatTime = formatTime;
})(window, document);
