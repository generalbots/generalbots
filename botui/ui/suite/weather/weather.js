"use strict";

(function () {
  if (window.GBWeather) return;

  const LOCATION = window.GBWeatherLocation || {};
  const suffix = fixtureRequested() ? "-fixture" : "";
  const CACHE_KEY = "gb-weather-cache" + suffix;
  const CITY_KEY = "gb-weather-city" + suffix;
  const PLACES_KEY = "gb-weather-places" + suffix;
  const UNITS_KEY = "gb-weather-units";
  const FIXTURE_FORECAST_URL = "/suite/weather/fixtures/sample-forecast.json";
  const FORECAST_DAYS = 7;

  function safeNum(v) {
    if (v === null || v === undefined || (typeof v === "string" && v.trim() === "")) return null;
    const n = Number(v);
    return Number.isFinite(n) ? Math.round(n) : null;
  }

  function safeStr(v, fallback) {
    return typeof v === "string" && v ? v : (fallback || "");
  }

  function calendarDate(value) {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(safeStr(value));
    if (!match) return null;
    const date = new Date(Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3]), 12));
    if (Number.isNaN(date.getTime()) || date.toISOString().slice(0, 10) !== value) return null;
    return date;
  }

  function calendarDayLabel(value, options) {
    const date = calendarDate(value);
    if (!date) return "";
    // Open-Meteo daily dates are calendar dates at the forecast location.
    // Format the synthetic UTC date in UTC to preserve that calendar day.
    try {
      return new Intl.DateTimeFormat(document.documentElement.lang || undefined,
        Object.assign({}, options, { timeZone: "UTC" })).format(date);
    } catch (_) {
      return value;
    }
  }

  function normalize(data) {
    if (!data || typeof data !== "object") data = {};
    const daily = Array.isArray(data.daily)
      ? data.daily.map(function (dd) {
          return {
            day: safeStr(dd && dd.day),
            date: safeStr(dd && dd.date),
            accessibleDay: safeStr(dd && dd.accessibleDay),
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
      hourlySource: data.hourlySource || null,
      daily: daily,
      fixture: data.fixture === true || data.source === "sample-fixture",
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
      return record;
    } catch (e) {
      debugLog("could not cache the forecast", e);
      return null;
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

  function fixtureRequested() {
    if (typeof LOCATION.fixtureRequested === "function") return LOCATION.fixtureRequested();
    return /[?&]fixture=1(?:[&#]|$)/.test(window.location && window.location.search ? window.location.search : "");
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

  function readPlaces() {
    try {
      const value = JSON.parse(localStorage.getItem(PLACES_KEY) || "[]");
      return Array.isArray(value) ? value.filter(function (place) { return typeof place === "string" && place.trim(); }) : [];
    } catch (e) { return []; }
  }

  function writePlaces(places) {
    try { localStorage.setItem(PLACES_KEY, JSON.stringify(places.slice(0, 20))); } catch (e) { debugLog("could not store saved places", e); }
  }

  function renderPlaces() {
    const select = document.getElementById("weatherSavedPlaces");
    if (!select) return;
    const current = select.value;
    select.innerHTML = '<option value="">' + escapeHtml(t("weather-saved-places", "Saved places")) + "</option>";
    readPlaces().forEach(function (place) {
      const option = document.createElement("option");
      option.value = place;
      option.textContent = place;
      select.appendChild(option);
    });
    if (readPlaces().indexOf(current) !== -1) select.value = current;
  }

  function writeCity(city) {
    try {
      localStorage.setItem(CITY_KEY, safeStr(city));
    } catch (e) {
      debugLog("could not store the chosen city", e);
    }
    if (!fixtureRequested()) persistCityToProfile(safeStr(city));
  }

  function cityFromProfileHtml(html) {
    try {
      const doc = new DOMParser().parseFromString(String(html || ""), "text/html");
      const input = doc.querySelector('input[name="location"]');
      return input && typeof input.value === "string" ? input.value.trim() : "";
    } catch (e) {
      return "";
    }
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
          done(cityFromProfileHtml(html));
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

  function mapForecast(wx, cityLabel, coordinates) {
    if (!wx || !wx.current) throw new Error("no data");
    const location = coordinates || wx.forecast_location || { lat: wx.latitude, lon: wx.longitude };
    return normalize({
      city: cityLabel,
      hourlySource: { lat: location.lat, lon: location.lon, timeZone: wx.timezone },
      temp: wx.current.temperature_2m,
      desc: t("weather-conditions-fallback", "Current conditions"),
      emoji: emojiFor(wx.current.weather_code),
      humidity: wx.current.relative_humidity_2m,
      wind: wx.current.wind_speed_10m,
      daily: (wx.daily && wx.daily.time || []).map(function (day, i) {
        return {
          date: day,
          day: calendarDayLabel(day, { weekday: "short", month: "short", day: "numeric" }),
          accessibleDay: calendarDayLabel(day, { weekday: "long", month: "long", day: "numeric", year: "numeric" }),
          emoji: emojiFor((wx.daily.weather_code || [])[i]),
          max: (wx.daily.temperature_2m_max || [])[i],
          min: (wx.daily.temperature_2m_min || [])[i],
        };
      }),
      fixture: wx.fixture === true || wx.source === "sample-fixture",
    });
  }

  function fetchForecast(lat, lon, cityLabel) {
    const wxUrl =
      "https://api.open-meteo.com/v1/forecast?latitude=" + lat +
      "&longitude=" + lon +
      "&current=temperature_2m,relative_humidity_2m,weather_code,wind_speed_10m" +
      "&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=" + FORECAST_DAYS;
    return fetch(wxUrl)
      .then(function (r) {
        if (!r.ok) throw new Error("weather provider " + r.status);
        return r.json();
      })
      .then(function (wx) { return mapForecast(wx, cityLabel, { lat: lat, lon: lon }); });
  }

  function proxyLabel(wx, params) {
    const byCoords = params.lat !== undefined && params.lon !== undefined;
    const label = byCoords
          ? (safeStr(params.city) || t("weather-current-location", "Current location"))
          : (wx.city || params.city || t("weather-current-location", "Current location"));
    const coordinates = byCoords
      ? { lat: Number(params.lat), lon: Number(params.lon) }
      : null;
    return mapForecast(wx, label, coordinates);
  }

  function fetchForecastProxy(params) {
    var queryParams = params;
    if (fixtureRequested() && queryParams.fixture === undefined) {
      queryParams = Object.assign({}, queryParams, { fixture: 1 });
    }
    var query = Object.keys(queryParams).map(function (key) {
      return encodeURIComponent(key) + "=" + encodeURIComponent(queryParams[key]);
    }).join("&");
    var load = function (url) {
      return fetch(url, { credentials: "same-origin" })
        .then(function (r) {
          if (!r.ok) throw new Error("weather proxy " + r.status);
          return r.json();
        })
        .then(function (wx) { return proxyLabel(wx, params); });
    };
    return load("/api/weather?" + query).catch(function (error) {
      if (!fixtureRequested()) throw error;
      return load(FIXTURE_FORECAST_URL);
    });
  }

  function geocodeCity(city) {
    const geoUrl = "https://geocoding-api.open-meteo.com/v1/search?name=" + encodeURIComponent(city) + "&count=5&language=en&format=json";
    return fetch(geoUrl).then(function (response) {
      if (!response.ok) throw new Error("weather geocoding provider " + response.status);
      return response.json();
    });
  }

  let discoverGeneration = 0;
  let lastData = null;

  function search(city, options) {
    const label = safeStr(city).trim();
    if (!label) return;
    const generation = ++discoverGeneration;
    GBWeatherRender.setStatus(t("weather-searching", "Searching…"), null, false);

    const request = { city: label };
    if (options && options.coords && Number.isFinite(Number(options.coords.lat)) && Number.isFinite(Number(options.coords.lon))) {
      request.lat = Number(options.coords.lat);
      request.lon = Number(options.coords.lon);
    }
    return fetchForecastProxy(request)
      .catch(function (error) {
        if (fixtureRequested()) throw error;
        // Several places can share a name; ask for five and let the user pick
        // instead of guessing one and leaving cached figures under it (#3548).
        return geocodeCity(label)
          .then(function (geo) {
            const hits = (geo && geo.results) || [];
            if (!hits.length) throw new Error("not found");
            if (hits.length > 1) {
              const ambiguous = new Error("ambiguous place");
              ambiguous.hits = hits;
              throw ambiguous;
            }
            return fetchForecast(hits[0].latitude, hits[0].longitude, label);
          });
      })
      .then(function (data) {
        if (generation !== discoverGeneration) return;
        GBWeatherRender.clearStatus();
        GBWeatherRender.clearMatches();
        const stamped = writeCache(data);
        const confirmed = safeStr(data.city) || label;
        if (!options || options.persist !== false) writeCity(confirmed);
        syncInput(label, confirmed, !!(options && options.syncInput));
        // Render the stamped record so the header can name the observation
        // time and freshness of the figures on screen (#3548).
        render(stamped || data);
      })
      .catch(function (error) {
        if (generation !== discoverGeneration) return;
        if (error && error.hits) {
          GBWeatherRender.clearStatus();
          GBWeatherRender.renderMatches(error.hits, function (hit) {
            search(GBWeatherRender.matchLabel(hit), Object.assign({}, options, {
              syncInput: true,
              coords: { lat: hit.latitude, lon: hit.longitude }
            }));
          });
          return;
        }
        debugLog("forecast search failed for " + label, error);
        searchFailed(label, function () { search(label, options); });
      });
  }

  function syncInput(typed, confirmed, force) {
    const input = document.getElementById("weatherCity");
    if (!input) return;
    if (force || input.value.trim() === typed) input.value = confirmed || typed;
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
      // A browser geolocation callback may arrive after our timeout. Invalidate
      // this request before rendering the fallback so it cannot replace it.
      discoverGeneration += 1;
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

  function searchByCoords(lat, lon, cityLabel) {
    if (!document.getElementById("weatherCurrent")) return;
    const generation = ++discoverGeneration;
    const label = cityLabel || t("weather-current-location", "Current location");
    const request = { lat: lat, lon: lon };
    if (cityLabel) request.city = cityLabel;
    GBWeatherRender.setStatus(t("weather-locating", "Locating…"), null, false);
    fetchForecastProxy(request)
      .catch(function (error) {
        if (fixtureRequested()) throw error;
        return fetchForecast(lat, lon, label);
      })
      .then(function (data) {
        if (generation !== discoverGeneration) return;
        GBWeatherRender.clearStatus();
        const stamped = writeCache(data);
        render(stamped || data);
      })
      .catch(function (error) {
        if (generation !== discoverGeneration) return;
        debugLog("coordinate forecast failed", error);
        renderStale(function () { searchByCoords(lat, lon, cityLabel); });
      });
  }

  function useFixtureLocation() {
    if (!document.getElementById("weatherCurrent")) return;
    if (typeof LOCATION.loadGeolocation !== "function") {
      GBWeatherRender.setStatus(t("weather-location-unavailable", "Location unavailable — {reason}.", {
        reason: t("weather-location-hint", "type a city name"),
      }), useMyLocation, true);
      return;
    }
    const generation = ++discoverGeneration;
    GBWeatherRender.setStatus(t("weather-locating", "Locating…"), null, false);
    LOCATION.loadGeolocation().then(function (coords) {
      if (generation !== discoverGeneration) return;
      searchByCoords(
        coords.latitude,
        coords.longitude,
        t("weather-fixture-location", "Sample location")
      );
    }).catch(function (error) {
      if (generation !== discoverGeneration) return;
      debugLog("fixture location failed", error);
      GBWeatherRender.setStatus(t("weather-location-unavailable", "Location unavailable — {reason}.", {
        reason: t("weather-location-hint", "type a city name"),
      }), useMyLocation, true);
    });
  }

  function useMyLocation() {
    if (!document.getElementById("weatherCurrent")) return;
    if (fixtureRequested()) return useFixtureLocation();
    if (!navigator.geolocation) {
      GBWeatherRender.setStatus(t("weather-location-unavailable", "Location unavailable — {reason}.", {
        reason: t("weather-location-denied", "the browser denied or could not find your location"),
      }), useMyLocation, true);
      return;
    }
    const generation = ++discoverGeneration;
    GBWeatherRender.setStatus(t("weather-locating", "Locating…"), null, false);
    let timer = null;
    const fail = function (reason) {
      if (timer !== null) clearTimeout(timer);
      if (generation !== discoverGeneration) return;
      GBWeatherRender.setStatus(t("weather-location-unavailable", "Location unavailable — {reason}.", {
        reason: reason || t("weather-location-hint", "type a city name"),
      }), useMyLocation, true);
    };
    timer = setTimeout(function () {
      fail(t("weather-location-timeout", "location lookup timed out"));
    }, 4000);
    try {
      navigator.geolocation.getCurrentPosition(
        function (pos) {
          if (timer !== null) clearTimeout(timer);
          if (generation !== discoverGeneration) return;
          searchByCoords(pos.coords.latitude, pos.coords.longitude);
        },
        function () {
          fail(t("weather-location-denied", "the browser denied or could not find your location"));
        },
        { timeout: 4000, maximumAge: 600000 }
      );
    } catch (error) {
      fail(t("weather-location-denied", "the browser denied or could not find your location"));
    }
  }

  function render(data) {
    lastData = normalize(data);
    GBWeatherRender.render(lastData);
  }

  // Units are a view preference: the cached record stays in Celsius and km/h.
  function setUnits(value) {
    try {
      localStorage.setItem(UNITS_KEY, value === "imperial" ? "imperial" : "metric");
    } catch (e) {
      debugLog("could not store the unit preference", e);
    }
    GBWeatherRender.refreshUnits();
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
    const locateBtn = document.getElementById("weatherLocate");
    const savedPlaces = document.getElementById("weatherSavedPlaces");
    const savePlace = document.getElementById("weatherSavePlace");
    const doSearch = function () {
      const c = input.value.trim();
      if (c) search(c);
    };
    if (btn) btn.addEventListener("click", doSearch);
    if (locateBtn) locateBtn.addEventListener("click", useMyLocation);
    renderPlaces();
    if (savedPlaces) savedPlaces.addEventListener("change", function () {
      if (savedPlaces.value) search(savedPlaces.value, { syncInput: true });
      savedPlaces.value = "";
    });
    if (savePlace) savePlace.addEventListener("click", function () {
      const place = input.value.trim();
      if (!place) return;
      const places = readPlaces().filter(function (entry) { return !sameCity(entry, place); });
      places.unshift(place);
      writePlaces(places);
      renderPlaces();
      GBWeatherRender.setStatus(t("weather-place-saved", "Saved {city} to places.", { city: place }), null, false);
    });
    input.addEventListener("keydown", function (e) { if (e.key === "Enter") doSearch(); });

    const unitSelect = document.getElementById("weatherUnit");
    if (unitSelect) {
      unitSelect.value = GBWeatherRender.units();
      unitSelect.addEventListener("change", function () { setUnits(unitSelect.value); });
    }

    const cached = readCache();
    const saved = readCity();
    if (!cached.city && saved) cached.city = saved;
    if (cached.city) input.value = cached.city;
    if (fixtureRequested() && !(cached.fixture && hasForecast(cached))) {
      const sampleCity = safeStr(saved) || safeStr(cached.city) ||
        safeStr(LOCATION.SAMPLE_CITY) || "São Paulo";
      input.value = sampleCity;
      search(sampleCity);
      return;
    }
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

  window.GBWeather = {
    search: search,
    boot: boot,
    savedCity: readCity,
    setUnits: setUnits,
    units: GBWeatherRender.units,
    unitLabel: GBWeatherRender.unitLabel,
    last: function () { return lastData; },
    fixtureRequested: fixtureRequested,
    locate: useMyLocation,
  };
})();
