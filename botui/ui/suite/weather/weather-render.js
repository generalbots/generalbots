(function () {
  "use strict";

  var ICONS = {
    "\u2600": "sun", "\u26C5": "cloud", "\u2601": "cloud", "\uD83C\uDF24": "sun",
    "\uD83C\uDF25": "cloud", "\uD83C\uDF26": "rain", "\uD83C\uDF27": "rain",
    "\uD83C\uDF28": "snow", "\uD83C\uDF29": "storm", "\u2744": "snow",
    "\uD83C\uDF19": "moon", "\uD83C\uDF1B": "moon", "\uD83C\uDF1C": "moon",
  };

  function conditionIcon(mark, size) {
    var key = String(mark || "").replace(/\uFE0F/g, "").trim();
    var name = ICONS[key] || "sun";
    return window.GBIcons ? window.GBIcons.html(name, size || 16) : "";
  }

  function escapeHtml(s) {
    return String(s == null ? "" : s)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function text(key, fallback, params) {
    if (typeof window.gbT === "function") return window.gbT(key, fallback, params);
    var out = fallback;
    Object.keys(params || {}).forEach(function (name) {
      out = out.split("{" + name + "}").join(String(params[name]));
    });
    return out;
  }

  function weekRows(daily) {
    var days = daily || [];
    if (!days.length) {
      return '<div class="weather-empty">' + escapeHtml(text("weather-week-empty", "No week forecast available.")) + "</div>";
    }
    return (
      '<div class="weather-week">' +
      days
        .map(function (d, i) {
          var min = d.min === null || d.min === undefined ? "\u2013" : d.min + "\u00b0";
          var max = d.max === null || d.max === undefined ? "\u2013" : d.max + "\u00b0";
          return (
            '<div class="weather-week-row">' +
            '<span class="ww-day">' + escapeHtml(d.day || text("weather-day-fallback", "Day {day}", { day: i + 1 })) + "</span>" +
            '<span class="ww-icon" aria-hidden="true">' + conditionIcon(d.emoji, 16) + "</span>" +
            '<span class="ww-min">' + min + "</span>" +
            '<span class="ww-max">' + max + "</span>" +
            "</div>"
          );
        })
        .join("") +
      "</div>"
    );
  }

  function currentBlock(d) {
    return (
      '<div class="weather-emoji" aria-hidden="true">' + conditionIcon(d.emoji, 44) + "</div>" +
      '<div class="weather-temp">' + (d.temp === null ? "\u2013" : d.temp + "\u00b0C") + "</div>" +
      '<div class="weather-desc">' + escapeHtml(d.desc || text("weather-conditions-fallback", "Current conditions")) + "</div>" +
      '<div class="weather-city">' + escapeHtml(d.city || text("weather-current-location", "Current location")) + "</div>" +
      '<div class="weather-meta">' +
      "<span><span aria-hidden=\"true\">" + (window.GBIcons ? window.GBIcons.html("droplet", 13) : "") + "</span> " + (d.humidity === null ? "\u2013" : d.humidity + "%") + "</span>" +
      "<span><span aria-hidden=\"true\">" + (window.GBIcons ? window.GBIcons.html("wind", 13) : "") + "</span> " + (d.wind === null ? "\u2013" : d.wind + " km/h") + "</span>" +
      "</div>"
    );
  }

  function retryButton(retry) {
    if (typeof retry !== "function") return null;
    var button = document.createElement("button");
    button.type = "button";
    button.className = "weather-retry";
    button.textContent = text("action-retry", "Retry");
    button.addEventListener("click", retry);
    return button;
  }

  function render(d) {
    var current = document.getElementById("weatherCurrent");
    var forecast = document.getElementById("weatherForecast");
    if (!current) return;
    current.innerHTML = currentBlock(d);
    if (forecast) forecast.innerHTML = weekRows(d.daily);
  }

  function clearStatus() {
    setStatus("", null, false);
  }

  function setStatus(message, retry, isError) {
    var status = document.getElementById("weatherStatus");
    if (!status) return;
    status.className = "weather-status" + (isError ? " weather-status-error" : "");
    while (status.children && status.children.length) status.removeChild(status.children[0]);
    status.textContent = "";
    if (!message) return;
    var label = document.createElement("span");
    label.textContent = message;
    status.appendChild(label);
    var button = retryButton(retry);
    if (button) status.appendChild(button);
  }

  function clock(updatedAt) {
    if (!updatedAt) return text("weather-time-earlier", "an earlier visit");
    return gbFormatTime(new Date(updatedAt), { hour: "2-digit", minute: "2-digit" });
  }

  function renderStale(d, retry) {
    clearStatus();
    render(d);
    var current = document.getElementById("weatherCurrent");
    if (!current) return;
    var notice = document.createElement("div");
    notice.className = "weather-stale";
    notice.setAttribute("role", "status");
    notice.setAttribute("aria-live", "polite");
    notice.textContent = text("weather-stale-notice", "As of {time} \u2014 couldn't refresh.", {
      time: clock(d.updated),
    });
    var button = retryButton(retry);
    if (button) notice.appendChild(button);
    current.appendChild(notice);
  }

  function renderOffline(retry) {
    clearStatus();
    var current = document.getElementById("weatherCurrent");
    var forecast = document.getElementById("weatherForecast");
    if (!current) return;
    current.innerHTML = "";
    var box = document.createElement("div");
    box.className = "weather-empty weather-offline";
    box.setAttribute("role", "status");
    box.setAttribute("aria-live", "polite");
    box.appendChild(
      document.createTextNode(
        text("weather-offline-empty", "Weather is offline and no saved data exists.") +
          " " +
          text("weather-offline-hint", "Try again later or search another city.")
      )
    );
    var button = retryButton(retry);
    if (button) box.appendChild(button);
    current.appendChild(box);
    if (forecast) forecast.innerHTML = "";
  }

  window.GBWeatherRender = {
    render: render,
    renderStale: renderStale,
    renderOffline: renderOffline,
    setStatus: setStatus,
    clearStatus: clearStatus,
    escapeHtml: escapeHtml,
    text: text
  };
})();
