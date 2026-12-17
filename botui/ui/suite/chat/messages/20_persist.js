
function formatRelativeTime(ts) {
  var then = typeof ts === "number" ? ts : Date.parse(ts);
  if (!then || isNaN(then)) return "";
  var seconds = Math.max(0, Math.floor((Date.now() - then) / 1000));
  if (seconds < 10) return "just now";
  if (seconds < 60) return seconds + "s ago";
  var minutes = Math.floor(seconds / 60);
  if (minutes < 60) return minutes + "m ago";
  var hours = Math.floor(minutes / 60);
  if (hours < 24) return hours + "h ago";
  var days = Math.floor(hours / 24);
  if (days < 7) return days + "d ago";
  try {
    return gbFormatDate(new Date(then));
  } catch (e) {
    return "";
  }
}

function attachMessageTimestamp(message, ts) {
  if (!message) return;
  var then = typeof ts === "number" ? ts : Date.parse(ts);
  if (!then || isNaN(then)) return;
  message.setAttribute("data-ts", String(then));
  try {
    message.dataset.time = gbFormatTime(new Date(then), {
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch (e) {   }
  var stamp = message.querySelector(":scope > .gb-message-time");
  if (!stamp) {
    stamp = document.createElement("span");
    stamp.className = "gb-message-time";
    stamp.setAttribute("aria-hidden", "true");
    message.appendChild(stamp);
    message.addEventListener("mouseenter", function () {
      stamp.textContent = formatRelativeTime(then);
      stamp.title = gbFormatDateTime(new Date(then));
    });
  }
  stamp.textContent = formatRelativeTime(then);
  stamp.title = gbFormatDateTime(new Date(then));
}

function persistLocalMessage(sender, content) {
  try {
    var key = "gb_chat_history_" + (ChatState.currentSessionId || "default");
    var history = gbStoreGet(key, []);
    history.push({ sender: sender, content: content, ts: Date.now() });
    if (history.length > 500) history = history.slice(-500);
    localStorage.setItem(key, JSON.stringify(history));
  } catch (e) { window.gbLogError ? gbLogError(e, "persistLocalMessage") : console.error("persistLocalMessage", e); }
}

function loadLocalHistory() {
  try {
    var key = "gb_chat_history_" + (ChatState.currentSessionId || "default");
    return gbStoreGet(key, []);
  } catch (e) { return []; }
}

function listLocalSessions() {
  var sessions = [];
  try {
    for (var i = 0; i < localStorage.length; i++) {
      var k = localStorage.key(i);
      if (k && k.indexOf("gb_chat_history_") === 0) {
        var id = k.replace("gb_chat_history_", "");
        var msgs = gbStoreGet(k, []);
        if (msgs.length > 0) {
          sessions.push({ id: id, last_message: msgs[msgs.length - 1].content || "", ts: msgs[msgs.length - 1].ts || 0, count: msgs.length });
        }
      }
    }
    sessions.sort(function (a, b) { return b.ts - a.ts; });
  } catch (e) { window.gbLogError ? gbLogError(e, "listLocalSessions") : console.error("listLocalSessions", e); }
  return sessions;
}

function setChatStatus(text) {
  var messages = document.getElementById("messages");
  var stock = document.querySelector
    ? document.querySelector("[data-mc-stock][data-chat-messages]")
    : null;
  if (stock && (!messages || messages.classList.contains("chat-pane-messages"))) {
    messages = stock;
  }
  if (!messages) return;
  var box = messages.querySelector
    ? messages.querySelector("#gbChatStatus")
    : document.getElementById("gbChatStatus");
  if (!text) {
    if (box) box.remove();
    return;
  }
  if (!box) {
    box = document.createElement("div");
    box.id = "gbChatStatus";
    box.className = "chat-status";
    box.setAttribute("role", "status");
    box.setAttribute("aria-live", "polite");
    messages.appendChild(box);
  }
  box.innerHTML = '<span class="chat-status-dot"></span><span class="chat-status-text"></span>';
  box.querySelector(".chat-status-text").textContent = text;
  messages.scrollTop = messages.scrollHeight;
}
