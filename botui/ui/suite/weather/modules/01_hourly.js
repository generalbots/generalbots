"use strict";

(function () {
  function cacheKey(data) {
    return data.fixture ? "gb-weather-hourly-fixture" : "gb-weather-hourly";
  }
  const FIELDS = ["temperature_2m", "precipitation_probability", "wind_speed_10m"];
  const HOUR = 3600000;
  const requests = new WeakMap();
  const selections = new WeakMap();

  function readSeries(payload) {
    const hourly = payload && payload.hourly;
    if (!hourly || !Array.isArray(hourly.time) || !hourly.time.length) return null;
    const times = hourly.time;
    if (!times.every((time, i) => Number.isSafeInteger(time) &&
        Math.abs(time * 1000) <= 8640000000000000 && (!i || time > times[i - 1]))) return null;
    if (!FIELDS.every(field => Array.isArray(hourly[field]) && hourly[field].length === times.length)) return null;
    return hourly;
  }

  async function requestSeries(url) {
    const response = await fetch(url);
    if (!response.ok) throw new Error("hourly request failed");
    const hourly = readSeries(await response.json());
    if (!hourly) throw new Error("invalid hourly series");
    return hourly;
  }

  function load(data) {
    if (requests.has(data)) return requests.get(data);
    const source = data.hourlySource;
    if (!source || !Number.isFinite(source.lat) || !Number.isFinite(source.lon) || !source.timeZone) {
      return Promise.resolve(null);
    }
    const { lat, lon, timeZone } = source;
    const key = JSON.stringify([lat, lon, timeZone, data.updated]);
    try {
      const cached = JSON.parse(localStorage.getItem(cacheKey(data)));
      if (cached && cached.key === key && Number.isFinite(cached.updated) && readSeries(cached)) {
        const result = Promise.resolve(cached);
        requests.set(data, result);
        return result;
      }
    } catch (error) {
      // The current forecast still works when storage is unavailable.
    }
    const result = requestSeries("/api/weather?hourly=true&lat=" + lat + "&lon=" + lon + (data.fixture ? "&fixture=1" : ""))
      .catch(() => requestSeries(
        data.fixture
          ? "/suite/weather/fixtures/sample-hourly.json"
          : "https://api.open-meteo.com/v1/forecast?latitude=" + lat + "&longitude=" + lon +
            "&hourly=" + FIELDS.join(",") + "&timezone=GMT&timeformat=unixtime&past_days=1&forecast_days=8"
      ))
      .then(hourly => ({ key, hourly, updated: Date.now() }))
      .catch(error => {
        requests.delete(data);
        throw error;
      });
    requests.set(data, result);
    return result;
  }

  function readings(hourly, day, timeZone) {
    let dateFormat;
    try {
      dateFormat = new Intl.DateTimeFormat("en-CA", {
        timeZone, calendar: "gregory", numberingSystem: "latn",
        year: "numeric", month: "2-digit", day: "2-digit",
      });
    } catch (error) {
      return [];
    }
    return hourly.time.flatMap((seconds, i) => {
      const start = seconds * 1000;
      const parts = Object.fromEntries(dateFormat.formatToParts(start).map(part => [part.type, part.value]));
      if ([parts.year, parts.month, parts.day].join("-") !== day) return [];
      return [{
        start,
        temp: Number.isFinite(hourly.temperature_2m[i]) ? hourly.temperature_2m[i] : null,
        rain: Number.isFinite(hourly.precipitation_probability[i]) ? hourly.precipitation_probability[i] : null,
        wind: Number.isFinite(hourly.wind_speed_10m[i]) ? hourly.wind_speed_10m[i] : null,
      }];
    });
  }

  function element(tag, className, content) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (content) node.textContent = content;
    return node;
  }

  function showHours(panel, data, day, series, hours) {
    const ui = window.GBWeatherRender;
    const t = ui.text;
    const timeZone = data.hourlySource.timeZone;
    const clock = { timeZone, hour: "2-digit", minute: "2-digit" };
    const offset = Object.assign({}, clock, { timeZoneName: "shortOffset" });
    const fetched = gbFormatDateTime(new Date(series.updated), {
      ...clock, year: "numeric", month: "short", day: "numeric", timeZoneName: "short",
    });
    const freshness = t("weather-hourly-updated", "Forecast fetched {time}", { time: fetched });
    const range = hour => gbFormatTime(new Date(hour.start), offset) + " – " +
      gbFormatTime(new Date(hour.start + HOUR), offset);
    const unknown = t("weather-hourly-unknown", "Unknown");
    const metrics = hour => [
      t("weather-hourly-temperature", "Temperature {value}", {
        value: hour.temp === null ? unknown : ui.temp(hour.temp),
      }),
      t("weather-hourly-rain", "Precipitation chance {value}", {
        value: hour.rain === null ? unknown : gbFormatNumber(hour.rain / 100, { style: "percent" }),
      }),
      t("weather-hourly-wind", "Wind {value}", {
        value: hour.wind === null ? unknown : ui.speed(hour.wind),
      }),
    ];

    const fieldset = element("fieldset", "weather-hourly-options");
    fieldset.append(element("legend", "", t("weather-hourly-choose", "Choose an hourly interval")));
    const list = element("div", "weather-hourly-list");
    fieldset.append(list);
    const copy = element("button", "weather-retry weather-hourly-copy", t("action-copy", "Copy"));
    copy.type = "button";
    const status = element("div", "weather-hourly-status");
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    const summary = element("textarea", "weather-hourly-summary");
    summary.readOnly = true;
    summary.hidden = true;
    summary.setAttribute("aria-label", t("weather-hourly-summary", "Forecast summary"));
    panel.replaceChildren(element("p", "weather-hourly-meta", ui.unitLabel() + " · " + freshness),
      fieldset, copy, status, summary);

    if (!selections.has(data)) selections.set(data, new Map());
    const selected = selections.get(data);
    copy.disabled = !hours.some(hour => hour.start === selected.get(day.date));
    const labels = hours.map(hour => gbFormatTime(new Date(hour.start), clock));
    hours.forEach((hour, i) => {
      const row = element("label", "weather-hour");
      const radio = element("input");
      radio.type = "radio";
      radio.name = "weather-hour-" + day.date;
      radio.checked = hour.start === selected.get(day.date);
      radio.addEventListener("change", () => {
        selected.set(day.date, hour.start);
        copy.disabled = false;
        summary.hidden = true;
        status.textContent = "";
      });
      const label = labels.indexOf(labels[i]) === labels.lastIndexOf(labels[i])
        ? labels[i] : gbFormatTime(new Date(hour.start), offset);
      const values = element("span", "weather-hour-values");
      metrics(hour).forEach(value => values.append(element("span", "", value)));
      row.append(radio, element("span", "weather-hour-time", label), values);
      list.append(row);
    });

    copy.addEventListener("click", async () => {
      const hour = hours.find(entry => entry.start === selected.get(day.date));
      if (!hour) return;
      const value = [
        data.city || t("weather-current-location", "Current location"),
        day.accessibleDay || day.day || day.date,
        range(hour),
        timeZone,
        ui.unitLabel(),
        ...metrics(hour),
        freshness,
        ...(data.fixture ? [t("weather-fixture-notice", "Sample data — not a live forecast.")] : []),
      ].join(" · ");
      try {
        if (navigator.clipboard.writeText.length === 0) throw new Error("Clipboard stub");
        await navigator.clipboard.writeText(value);
        status.textContent = t("weather-hourly-copied", "Forecast summary copied.");
      } catch (error) {
        if (!panel.isConnected || hour.start !== selected.get(day.date)) return;
        summary.value = value;
        summary.hidden = false;
        summary.focus();
        summary.select();
        status.textContent = t("weather-hourly-copy-manual", "Copy the selected forecast summary manually.");
      }
    });
  }

  function bind(disclosure, data, day) {
    const panel = disclosure.querySelector(".weather-hourly");
    const t = window.GBWeatherRender.text;
    async function show(restoreFocus) {
      const status = element("div", "weather-hourly-status", t("status-loading", "Loading"));
      status.setAttribute("role", "status");
      status.setAttribute("aria-live", "polite");
      panel.replaceChildren(status);
      try {
        const result = await load(data);
        if (!panel.isConnected) return;
        if (result) {
          const hours = readings(result.hourly, day.date, data.hourlySource.timeZone);
          if (hours.length) {
            try { localStorage.setItem(cacheKey(data), JSON.stringify(result)); } catch (error) { /* Optional cache. */ }
            showHours(panel, data, day, result, hours);
            if (restoreFocus && disclosure.open) panel.querySelector("input").focus();
            return;
          }
        }
        status.textContent = t("weather-hourly-unavailable", "Hourly forecast unavailable for this day.");
      } catch (error) {
        if (!panel.isConnected) return;
        status.textContent = t("weather-hourly-unavailable", "Hourly forecast unavailable for this day.");
        const retry = element("button", "weather-retry weather-hourly-copy", t("action-retry", "Retry"));
        retry.type = "button";
        retry.addEventListener("click", () => {
          disclosure.querySelector("summary").focus();
          show(true);
        });
        panel.append(retry);
      }
    }
    disclosure.addEventListener("toggle", () => {
      if (disclosure.open && !panel.firstChild) show(false);
    });
    if (disclosure.open) show(false);
  }

  window.GBWeatherHourly = { bind };
})();
