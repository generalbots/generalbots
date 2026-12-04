/*
 * weather-render.js — the Weather widget's view layer (#2316).
 *
 * Kept separate from weather.js so both files stay well under the repo's
 * 450-line limit. The contract these functions implement: show current data,
 * or say honestly that there is none — never present cached data as fresh.
 */
(function () {
  "use strict";

  // #3167 — a weather condition is an icon slot: map the condition mark to a
  // name in the shared set. Neither the glyph nor its colour is drawn by hand.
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

  // Old-school cellphone week list: one row per day with weekday, small icon
  // and min/max temperatures. Compact and monochrome-friendly.
  function weekRows(daily) {
    var days = daily || [];
    if (!days.length) {
      return '<div class="weather-empty">No week forecast available.</div>';
    }
    return (
      '<div class="weather-week">' +
      days
        .map(function (d, i) {
          var min = d.min === null || d.min === undefined ? "\u2013" : d.min + "\u00b0";
          var max = d.max === null || d.max === undefined ? "\u2013" : d.max + "\u00b0";
          return (
            '<div class="weather-week-row">' +
            '<span class="ww-day">' + escapeHtml(d.day || "Day " + (i + 1)) + "</span>" +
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
      '<div class="weather-desc">' + escapeHtml(d.desc || "--") + "</div>" +
      '<div class="weather-city">' + escapeHtml(d.city || "Current location") + "</div>" +
      '<div class="weather-meta">' +
      "<span><span aria-hidden=\"true\">" + (window.GBIcons ? window.GBIcons.html("droplet", 13) : "") + "</span> " + (d.humidity === null ? "\u2013" : d.humidity + "%") + "</span>" +
      "<span><span aria-hidden=\"true\">" + (window.GBIcons ? window.GBIcons.html("wind", 13) : "") + "</span> " + (d.wind === null ? "\u2013" : d.wind + " km/h") + "</span>" +
      "</div>"
    );
  }

  function render(d) {
    var current = document.getElementById("weatherCurrent");
    var forecast = document.getElementById("weatherForecast");
    if (!current) return;
    current.innerHTML = currentBlock(d);
    if (forecast) forecast.innerHTML = weekRows(d.daily);
  }

  function clock(updatedAt) {
    if (!updatedAt) return "an earlier visit";
    return gbFormatTime(new Date(updatedAt), { hour: "2-digit", minute: "2-digit" });
  }

  // Cached data stays on screen only with its age and a retry control.
  function renderStale(d, retry) {
    render(d);
    var current = document.getElementById("weatherCurrent");
    if (!current) return;
    var notice = document.createElement("div");
    notice.className = "weather-stale";
    notice.setAttribute("role", "status");
    notice.textContent = (typeof window.gbT === "function" ? window.gbT("weather-as-of", "As of") : "As of") + " " + clock(d.updated) + " \u2014 couldn't refresh. ";
    var button = document.createElement("button");
    button.type = "button";
    button.className = "weather-retry";
    button.textContent = (typeof window.gbT === "function" ? window.gbT("action-retry", "Retry") : "Retry");
    button.addEventListener("click", retry);
    notice.appendChild(button);
    current.appendChild(notice);
  }

  // Nothing cached: say so, and never invent a reading.
  function renderOffline(city) {
    var current = document.getElementById("weatherCurrent");
    if (!current) return;
    current.innerHTML =
      '<div class="weather-empty">' + (typeof window.gbT === "function" ? window.gbT("weather-offline-empty", "Weather is offline and no saved data exists.") : "Weather is offline and no saved data exists.") + ' ' +
      "Try again later or search another city.</div>";
    var forecast = document.getElementById("weatherForecast");
    if (forecast) forecast.innerHTML = "";
    if (city) current.setAttribute("data-weather-city", city);
  }

  window.GBWeatherRender = {
    render: render,
    renderStale: renderStale,
    renderOffline: renderOffline,
    escapeHtml: escapeHtml
  };
})();
