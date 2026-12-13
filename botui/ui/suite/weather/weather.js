"use strict";

(function () {
  if (window.GBWeather) return;

  const CACHE_KEY = "gb-weather-cache";
  const CITY_KEY = "gb-weather-city";
  const FALLBACK = [
    { city: "São Paulo", temp: 24, desc: "Partly cloudy", emoji: "⛅", humidity: 65, wind: 12 },
    { city: "Lisbon", temp: 22, desc: "Sunny", emoji: "☀️", humidity: 55, wind: 14 },
  ];
  const FORECAST_DAYS = 7;

  function safeNum(v) {
    const n = Number(v);
    return Number.isFinite(n) ? Math.round(n) : null;
  }

  function safeStr(v, fallback) {
    return typeof v === "string" && v ? v : (fallback || "");
  }

  function normalize(data) {
    if (!data || typeof data !== "object") data = {};
    const daily = Array.isArray(data.daily)
      ? data.daily.map(function (dd) {
          return {
            day: safeStr(dd && dd.day),
            emoji: safeStr(dd && dd.emoji, "🌡"),
            min: safeNum(dd && dd.min),
            max: safeNum(dd && dd.max),
          };
        })
      : [];
    return {
      city: safeStr(data.city),
      temp: safeNum(data.temp),
      desc: safeStr(data.desc),
      emoji: safeStr(data.emoji, "🌡"),
      humidity: safeNum(data.humidity),
      wind: safeNum(data.wind),
      updated: safeNum(data.updated),
      daily: daily,
    };
  }

  function readCache() {
    try {
      return normalize(gbStoreGet(CACHE_KEY, null));
    } catch (e) {
      return normalize(null);
    }
  }

  function writeCache(data) {
    try {
      var record = normalize(data);
      record.updated = Date.now();
      localStorage.setItem(CACHE_KEY, JSON.stringify(record));
    } catch (e) {
      debugLog("could not cache the forecast", e);
    }
  }

  function debugLog(message, error) {
    if (window.console && window.console.debug) {
      window.console.debug("[weather] " + message, error || "");
    }
  }

  function t(key, fallback, params) {
    return GBWeatherRender.text(key, fallback, params);
  }

  function hasForecast(data) {
    return data.temp !== null || data.daily.length > 0;
  }

  function sameCity(a, b) {
    return safeStr(a).trim().toLowerCase() === safeStr(b).trim().toLowerCase();
  }

  function readCity() {
    try {
      return localStorage.getItem(CITY_KEY) || "";
    } catch (e) {
      return "";
    }
  }

  function writeCity(city) {
    try {
      localStorage.setItem(CITY_KEY, safeStr(city));
    } catch (e) {
      debugLog("could not store the chosen city", e);
    }
    persistCityToProfile(safeStr(city));
  }

  function persistCityToProfile(city) {
    try {
      var token = "";
      if (window.GBSession && typeof window.GBSession.token === "function") {
        token = window.GBSession.token() || "";
      }
      if (!token && window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        token = window.GBSecurity.getToken() || "";
      }
      if (!token && !window.__GB_COOKIE_SESSION__) return;
      var headers = { "Content-Type": "application/x-www-form-urlencoded" };
      if (token) headers.Authorization = "Bearer " + token;
      fetch("/api/user/profile", {
        method: "PUT",
        credentials: "same-origin",
        headers: headers,
        body: "location=" + encodeURIComponent(safeStr(city)),
      }).catch(function (error) {
        debugLog("profile city mirror failed", error);
      });
    } catch (e) {
      debugLog("profile city mirror unavailable", e);
    }
  }

  function restoreCityFromProfile(done) {
    try {
      var token = "";
      if (window.GBSession && typeof window.GBSession.token === "function") {
        token = window.GBSession.token() || "";
      }
      if (!token && window.GBSecurity && typeof window.GBSecurity.getToken === "function") {
        token = window.GBSecurity.getToken() || "";
      }
      if (!token && !window.__GB_COOKIE_SESSION__) {
        done("");
        return;
      }
      var headers = {};
      if (token) headers.Authorization = "Bearer " + token;
      fetch("/api/user/profile", {
        credentials: "same-origin",
        headers: headers,
      })
        .then(function (r) { return r.ok ? r.text() : ""; })
        .then(function (html) {
          var m = /name="location"[^>]*value="([^"]*)"/.exec(html || "");
          done(m && m[1] ? m[1].trim() : "");
        })
        .catch(function (error) {
          debugLog("profile city restore failed", error);
          done("");
        });
    } catch (e) {
      done("");
    }
  }

  function emojiFor(code) {
    if (code === 0) return "☀️";
    if (code === 1 || code === 2) return "🌤";
    if (code === 3) return "☁️";
    if (code >= 45 && code <= 48) return "🌫";
    if (code >= 51 && code <= 67) return "🌧";
    if (code >= 71 && code <= 77) return "🌨";
    if (code >= 80 && code <= 82) return "🌦";
    if (code >= 95) return "⛈";
    return "🌡";
  }

  function mapForecast(wx, cityLabel) {
    if (!wx || !wx.current) throw new Error("no data");
    return normalize({
      city: cityLabel,
      temp: wx.current.temperature_2m,
      desc: t("weather-conditions-fallback", "Current conditions"),
      emoji: emojiFor(wx.current.weather_code),
      humidity: wx.current.relative_humidity_2m,
      wind: wx.current.wind_speed_10m,
      daily: (wx.daily && wx.daily.time || []).map(function (day, i) {
        return {
          day: gbFormatDate(new Date(day), { weekday: "short" }),
          emoji: emojiFor((wx.daily.weather_code || [])[i]),
          max: (wx.daily.temperature_2m_max || [])[i],
          min: (wx.daily.temperature_2m_min || [])[i],
        };
      }),
    });
  }

  function fetchForecast(lat, lon, cityLabel) {
    const wxUrl =
      "https://api.open-meteo.com/v1/forecast?latitude=" + lat +
      "&longitude=" + lon +
      "&current=temperature_2m,relative_humidity_2m,weather_code,wind_speed_10m" +
      "&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=" + FORECAST_DAYS;
    return fetch(wxUrl)
      .then(function (r) { return r.json(); })
      .then(function (wx) { return mapForecast(wx, cityLabel); });
  }

  function fetchForecastProxy(params) {
    var query = Object.keys(params).map(function (key) {
      return encodeURIComponent(key) + "=" + encodeURIComponent(params[key]);
    }).join("&");
    return fetch("/api/weather?" + query)
      .then(function (r) {
        if (!r.ok) throw new Error("weather proxy " + r.status);
        return r.json();
      })
      .then(function (wx) {
        const byCoords = params.lat !== undefined && params.lon !== undefined;
        const label = byCoords
          ? t("weather-current-location", "Current location")
          : (wx.city || params.city || t("weather-current-location", "Current location"));
        return mapForecast(wx, label);
      });
  }

  let discoverGeneration = 0;

  function search(city) {
    const label = safeStr(city).trim();
    if (!label) return;
    const generation = ++discoverGeneration;
    GBWeatherRender.setStatus(t("weather-searching", "Searching…"), null, false);

    return fetchForecastProxy({ city: label })
      .catch(function () {
        const geoUrl = "https://geocoding-api.open-meteo.com/v1/search?name=" + encodeURIComponent(label) + "&count=1&language=en&format=json";
        return fetch(geoUrl)
          .then(function (r) { return r.json(); })
          .then(function (geo) {
            const hit = geo && geo.results && geo.results[0];
            if (!hit) throw new Error("not found");
            return fetchForecast(hit.latitude, hit.longitude, label);
          });
      })
      .then(function (data) {
        if (generation !== discoverGeneration) return;
        GBWeatherRender.clearStatus();
        writeCache(data);
        const confirmed = safeStr(data.city) || label;
        writeCity(confirmed);
        syncInput(label, confirmed);
        render(data);
      })
      .catch(function (error) {
        if (generation !== discoverGeneration) return;
        debugLog("forecast search failed for " + label, error);
        searchFailed(label, function () { search(label); });
      });
  }

  function syncInput(typed, confirmed) {
    const input = document.getElementById("weatherCity");
    if (input && input.value.trim() === typed) input.value = confirmed;
  }

  function searchFailed(city, retry) {
    const cached = readCache();
    if (!hasForecast(cached)) {
      GBWeatherRender.renderOffline(retry);
      return;
    }
    const confirmed = safeStr(cached.city) || safeStr(readCity());
    if (sameCity(city, confirmed)) {
      GBWeatherRender.renderStale(cached, retry);
      return;
    }
    const message =
      t("weather-search-failed", "Couldn't find \u201c{city}\u201d.", { city: city }) + " " +
      (confirmed
        ? t("weather-keeping-last", "Still showing the last confirmed forecast for {city}.", { city: confirmed })
        : t("weather-keeping-last-plain", "Still showing the last confirmed forecast."));
    GBWeatherRender.setStatus(message, retry, true);
  }

  function requestDefaultCity() {
    if (discoverGeneration > 0) return;
    if (!document.getElementById("weatherCurrent")) return;
    if (!navigator.geolocation) {
      showCityPrompt();
      return;
    }
    GBWeatherRender.setStatus(t("weather-locating", "Locating…"), null, false);
    const generation = ++discoverGeneration;
    const onFail = function (reason) {
      if (generation !== discoverGeneration) return;
      const cached = readCache();
      if (hasForecast(cached)) {
        renderStale(function () { search(cached.city || readCity()); });
        return;
      }
      GBWeatherRender.clearStatus();
      showCityPrompt(
        t("weather-location-unavailable", "Location unavailable — {reason}.", {
          reason: reason || t("weather-location-hint", "type a city name"),
        })
      );
    };
    const timer = setTimeout(function () {
      onFail(t("weather-location-timeout", "location lookup timed out"));
    }, 4000);
    navigator.geolocation.getCurrentPosition(
      function (pos) {
        clearTimeout(timer);
        if (generation !== discoverGeneration) return;
        searchByCoords(pos.coords.latitude, pos.coords.longitude);
      },
      function () {
        clearTimeout(timer);
        onFail(t("weather-location-denied", "the browser denied or could not find your location"));
      },
      { timeout: 4000, maximumAge: 600000 }
    );
  }

  function showCityPrompt(reason) {
    const current = document.getElementById("weatherCurrent");
    if (!current) return;
    current.innerHTML =
      (reason ? '<div class="weather-empty weather-reason">' + escapeHtml(reason) + "</div>" : "") +
      '<div class="weather-empty">' +
      escapeHtml(t("weather-search-prompt", "Search for a city to see current conditions.")) +
      "</div>";
    const input = document.getElementById("weatherCity");
    if (input) {
      input.placeholder = t("weather-placeholder-search-city", "Search city… (e.g. São Paulo)");
      try {
        input.focus();
      } catch (e) {
        debugLog("could not focus the city input", e);
      }
    }
  }

  function searchByCoords(lat, lon) {
    if (!document.getElementById("weatherCurrent")) return;
    const generation = ++discoverGeneration;
    GBWeatherRender.setStatus(t("weather-locating", "Locating…"), null, false);
    fetchForecastProxy({ lat: lat, lon: lon })
      .catch(function () { return fetchForecast(lat, lon, t("weather-current-location", "Current location")); })
      .then(function (data) {
        if (generation !== discoverGeneration) return;
        GBWeatherRender.clearStatus();
        writeCache(data);
        render(data);
      })
      .catch(function (error) {
        if (generation !== discoverGeneration) return;
        debugLog("coordinate forecast failed", error);
        renderStale(function () { searchByCoords(lat, lon); });
      });
  }

  function render(data) {
    GBWeatherRender.render(normalize(data));
  }

  function escapeHtml(s) {
    return GBWeatherRender.escapeHtml(s);
  }

  function renderStale(retry) {
    const cached = readCache();
    if (!hasForecast(cached)) {
      GBWeatherRender.renderOffline(retry);
      return;
    }
    GBWeatherRender.renderStale(cached, retry);
  }

  function boot() {
    const input = document.getElementById("weatherCity");
    if (!input || input.dataset.gbWeatherBound === "1") return;
    input.dataset.gbWeatherBound = "1";

    const btn = document.getElementById("weatherGo");
    const doSearch = function () {
      const c = input.value.trim();
      if (c) search(c);
    };
    if (btn) btn.addEventListener("click", doSearch);
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") doSearch(); });

    const cached = readCache();
    const saved = readCity();
    if (!cached.city && saved) cached.city = saved;
    if (cached.city) input.value = cached.city;
    if (hasForecast(cached)) {
      render(cached);
      return;
    }
    if (saved) {
      search(saved);
      return;
    }
    restoreCityFromProfile(function (profileCity) {
      if (discoverGeneration > 0) return;
      if (profileCity) {
        input.value = profileCity;
        search(profileCity);
      } else {
        requestDefaultCity();
      }
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot);
  } else {
    boot();
  }

  window.GBWeather = { search: search, boot: boot, savedCity: readCity };
})();