(function () {
  "use strict";

  // #3548 — every figure is rendered with the place it came from, the time it
  // was observed, the unit it uses and how fresh it is. Units are a view
  // preference only: the cached record always keeps Celsius and km/h.
  var UNITS_KEY = "gb-weather-units";
  var ICONS = {
    "\u2600": "sun", "\u26C5": "cloud", "\u2601": "cloud", "\uD83C\uDF24": "sun",
    "\uD83C\uDF25": "cloud", "\uD83C\uDF26": "rain", "\uD83C\uDF27": "rain",
    "\uD83C\uDF28": "snow", "\uD83C\uDF29": "storm", "\u2744": "snow",
    "\uD83C\uDF19": "moon", "\uD83C\uDF1B": "moon", "\uD83C\uDF1C": "moon",
  };

  function units() {
    try {
      return localStorage.getItem(UNITS_KEY) === "imperial" ? "imperial" : "metric";
    } catch (error) {
      return "metric";
    }
  }

  function unitLabel() {
    return units() === "imperial"
      ? text("weather-units-imperial", "\u00b0F, mph")
      : text("weather-units-metric", "\u00b0C, km/h");
  }

  function temp(value) {
    if (value === null || value === undefined) return "\u2013";
    var n = Number(value);
    if (!isFinite(n)) return "\u2013";
    return units() === "imperial"
      ? Math.round(n * 9 / 5 + 32) + "\u00b0F"
      : Math.round(n) + "\u00b0C";
  }

  function speed(value) {
    if (value === null || value === undefined) return "\u2013";
    var n = Number(value);
    if (!isFinite(n)) return "\u2013";
    return units() === "imperial"
      ? Math.round(n * 0.621371) + " mph"
      : Math.round(n) + " km/h";
  }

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

  function weekRows(daily, openDays) {
    var days = daily || [];
    if (!days.length) {
      return '<div class="weather-empty">' + escapeHtml(text("weather-week-empty", "No week forecast available.")) + "</div>";
    }
    return (
      '<div class="weather-week">' +
      days
        .map(function (d, i) {
          var label = d.day || text("weather-day-fallback", "Day {day}", { day: i + 1 });
          var accessibleDay = d.accessibleDay || label;
          var dateAttr = d.date ? ' datetime="' + escapeHtml(d.date) + '"' : "";
          var disclosure = d.date && window.GBWeatherHourly;
          var row = (
            (disclosure ? '<summary class="weather-week-row">' : '<div class="weather-week-row">') +
            '<time class="ww-day"' + dateAttr + ' aria-label="' + escapeHtml(accessibleDay) + '">' + escapeHtml(label) + "</time>" +
            '<span class="ww-icon" aria-hidden="true">' + conditionIcon(d.emoji, 16) + "</span>" +
            '<span class="ww-min">' + temp(d.min) + "</span>" +
            '<span class="ww-max">' + temp(d.max) + "</span>" +
            (disclosure ? '<span class="weather-day-chevron" aria-hidden="true"></span></summary>' : "</div>")
          );
          return disclosure
            ? '<details class="weather-day" data-day-index="' + i + '"' +
              (openDays.has(i) ? " open" : "") + ">" + row + '<div class="weather-hourly"></div></details>'
            : row;
        })
        .join("") +
      "</div>"
    );
  }

  function currentBlock(d) {
    return (
      '<div class="weather-emoji" aria-hidden="true">' + conditionIcon(d.emoji, 44) + "</div>" +
      '<div class="weather-temp">' + temp(d.temp) + "</div>" +
      '<div class="weather-desc">' + escapeHtml(d.desc || text("weather-conditions-fallback", "Current conditions")) + "</div>" +
      '<div class="weather-city">' + escapeHtml(d.city || text("weather-current-location", "Current location")) + "</div>" +
      '<div class="weather-meta">' +
      "<span><span aria-hidden=\"true\">" + (window.GBIcons ? window.GBIcons.html("droplet", 13) : "") + "</span> " + (d.humidity === null ? "\u2013" : d.humidity + "%") + "</span>" +
      "<span><span aria-hidden=\"true\">" + (window.GBIcons ? window.GBIcons.html("wind", 13) : "") + "</span> " + speed(d.wind) + "</span>" +
      "</div>"
    );
  }

  function summary(d) {
    var lines = [
      d.city || text("weather-current-location", "Current location"),
      d.desc || text("weather-conditions-fallback", "Current conditions"),
      text("weather-hourly-temperature", "Temperature {value}", { value: temp(d.temp) }),
      text("weather-hourly-wind", "Wind {value}", { value: speed(d.wind) }),
    ];
    if (Array.isArray(d.daily) && d.daily.length) {
      lines.push(d.daily.map(function (day) {
        var label = day.accessibleDay || day.day || day.date || "";
        return label + ": " + temp(day.min) + "–" + temp(day.max);
      }).join("; "));
    }
    if (d.fixture) lines.push(text("weather-fixture-notice", "Sample data — not a live forecast."));
    return lines.filter(Boolean).join(" · ");
  }

  function bindSummaryCopy(current, d) {
    var button = document.createElement("button");
    button.type = "button";
    button.className = "weather-retry weather-current-copy";
    button.textContent = text("weather-copy-summary", "Copy forecast summary");
    button.setAttribute("aria-label", text("weather-copy-summary", "Copy forecast summary"));
    var status = document.createElement("span");
    status.className = "weather-current-copy-status";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    var manual = document.createElement("div");
    manual.className = "weather-current-copy-manual";
    manual.tabIndex = 0;
    manual.setAttribute("role", "textbox");
    manual.setAttribute("aria-readonly", "true");
    manual.hidden = true;
    manual.setAttribute("aria-label", text("weather-summary-copy-manual", "Copy the forecast summary manually."));
    function selectSummary(value) {
      manual.textContent = value;
      manual.hidden = false;
      manual.focus();
      status.textContent = text("weather-summary-copy-manual", "Copy the forecast summary manually.");
      var selection = window.getSelection && window.getSelection();
      if (selection && selection.selectAllChildren) selection.selectAllChildren(manual);
    }
    button.addEventListener("click", function () {
      var value = summary(d);
      var clipboard = typeof navigator !== "undefined" ? navigator.clipboard : null;
      // WebIDL writeText requires one argument. Some embedded browsers expose
      // a zero-argument stub that resolves without copying anything.
      if (!clipboard || typeof clipboard.writeText !== "function" || clipboard.writeText.length === 0) {
        selectSummary(value);
        return;
      }
      clipboard.writeText(value).then(function () {
        status.textContent = text("weather-summary-copied", "Forecast summary copied.");
      }).catch(function () {
        selectSummary(value);
      });
    });
    current.append(button, status, manual);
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

  // ---- place / observation / units / freshness header ---------------------

  function clock(updatedAt) {
    if (!updatedAt) return text("weather-time-earlier", "an earlier visit");
    return gbFormatTime(new Date(updatedAt), { hour: "2-digit", minute: "2-digit" });
  }

  function age(updatedAt) {
    if (!updatedAt) return text("weather-age-unknown", "unknown");
    var minutes = Math.max(0, Math.round((Date.now() - Number(updatedAt)) / 60000));
    if (minutes < 1) return text("weather-age-now", "just now");
    if (minutes < 60) return text("weather-age-minutes", "{n} min", { n: minutes });
    var hours = Math.round(minutes / 60);
    if (hours < 24) return text("weather-age-hours", "{n} h", { n: hours });
    return text("weather-age-days", "{n} d", { n: Math.round(hours / 24) });
  }

  function renderMeta(d) {
    var host = document.getElementById("weatherMeta");
    if (!host) return;
    var parts = [
      '<span class="wm-place">' + escapeHtml(d.city || text("weather-current-location", "Current location")) + "</span>",
      "<span>" + escapeHtml(text("weather-observed-at", "Observed {time}", { time: clock(d.updated) })) + "</span>",
      "<span>" + escapeHtml(unitLabel()) + "</span>",
      "<span>" + escapeHtml(text("weather-updated-ago", "Updated {age} ago", { age: age(d.updated) })) + "</span>",
    ];
    if (d.fixture) {
      parts.push(
        '<span class="wm-fixture">' +
        escapeHtml(text("weather-fixture-notice", "Sample data — not a live forecast.")) +
        "</span>"
      );
    }
    host.innerHTML = parts.join('<span class="wm-sep" aria-hidden="true">\u00b7</span>');
  }

  // ---- ambiguous place matches -------------------------------------------

  function clearMatches() {
    var host = document.getElementById("weatherMatches");
    if (!host) return;
    host.hidden = true;
    host.innerHTML = "";
    while (host.children && host.children.length) host.removeChild(host.children[0]);
  }

  // A search that resolves to several places never reuses the cached figures
  // under a guessed label: the user picks the place first (#3548).
  function renderMatches(results, onPick) {
    var host = document.getElementById("weatherMatches");
    if (!host || typeof onPick !== "function") return;
    clearMatches();
    host.hidden = false;
    var title = document.createElement("p");
    title.className = "weather-matches-title";
    title.textContent = text("weather-matches-title", "Several places match — choose one.");
    host.appendChild(title);
    (results || []).forEach(function (hit) {
      var button = document.createElement("button");
      button.type = "button";
      button.className = "weather-match";
      button.textContent = matchLabel(hit);
      button.addEventListener("click", function () { onPick(hit); });
      host.appendChild(button);
    });
  }

  function matchLabel(hit) {
    if (!hit) return "";
    var region = hit.admin1 ? String(hit.admin1) : "";
    var country = hit.country ? String(hit.country) : "";
    return [hit.name, region, country].filter(Boolean).join(", ");
  }

  var renderedData = new WeakMap();

  function render(d) {
    var current = document.getElementById("weatherCurrent");
    var forecast = document.getElementById("weatherForecast");
    if (!current) return;
    current.innerHTML = currentBlock(d);
    bindSummaryCopy(current, d);
    if (forecast) {
      var openDays = new Set();
      if (renderedData.get(current) === d && window.GBWeatherHourly) {
        forecast.querySelectorAll(".weather-day[open]").forEach(function (day) {
          openDays.add(Number(day.dataset.dayIndex));
        });
      }
      forecast.innerHTML = weekRows(d.daily, openDays);
      if (window.GBWeatherHourly) {
        forecast.querySelectorAll(".weather-day").forEach(function (day) {
          window.GBWeatherHourly.bind(day, d, d.daily[Number(day.dataset.dayIndex)]);
        });
      }
    }
    renderedData.set(current, d);
    renderMeta(d);
  }

  function refreshUnits() {
    var current = document.getElementById("weatherCurrent");
    var data = current && renderedData.get(current);
    if (!data) return;
    var staleNotice = current.querySelector(".weather-stale");
    render(data);
    if (staleNotice) current.appendChild(staleNotice);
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

  function renderStale(d, retry) {
    clearStatus();
    render(d);
    var current = document.getElementById("weatherCurrent");
    if (!current) return;
    var notice = document.createElement("div");
    notice.className = "weather-stale";
    notice.setAttribute("role", "status");
    notice.setAttribute("aria-live", "polite");
    notice.textContent = text("weather-stale-notice", "As of {time} — couldn't refresh.", {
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
    renderedData.delete(current);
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
    var meta = document.getElementById("weatherMeta");
    if (meta) meta.innerHTML = "";
  }

  window.GBWeatherRender = {
    render: render,
    refreshUnits: refreshUnits,
    renderStale: renderStale,
    renderOffline: renderOffline,
    renderMatches: renderMatches,
    clearMatches: clearMatches,
    matchLabel: matchLabel,
    setStatus: setStatus,
    clearStatus: clearStatus,
    escapeHtml: escapeHtml,
    text: text,
    summary: summary,
    units: units,
    unitLabel: unitLabel,
    temp: temp,
    speed: speed,
    age: age,
  };
})();
