"use strict";

/* #4789 — deterministic sample-location helper for Weather offline QA.
 * The fixture is opt-in through `?fixture=1` or an explicit launch flag; the
 * real browser geolocation path stays the default. */
(function () {
  if (window.GBWeatherLocation) return;

  const SAMPLE_CITY = "São Paulo";
  const SAMPLE_GEO_URL = "/suite/weather/fixtures/sample-geolocation.json";
  const FIXTURE_QUERY = /[?&]fixture=1(?:[&#]|$)/;

  function fixtureRequested(search) {
    if (window.GB_WEATHER_FIXTURE === true) return true;
    const raw = search === undefined
      ? (window.location && window.location.search ? window.location.search : "")
      : String(search || "");
    return FIXTURE_QUERY.test(raw);
  }

  function loadGeolocation() {
    return fetch(SAMPLE_GEO_URL, { credentials: "same-origin" })
      .then(function (response) {
        if (!response.ok) throw new Error("fixture location " + response.status);
        return response.json();
      })
      .then(function (record) {
        const latitude = Number(record && record.latitude);
        const longitude = Number(record && record.longitude);
        if (!Number.isFinite(latitude) || !Number.isFinite(longitude)) {
          throw new Error("invalid fixture location");
        }
        const city = record && typeof record.city === "string" && record.city
          ? record.city
          : SAMPLE_CITY;
        return { latitude: latitude, longitude: longitude, city: city };
      });
  }

  window.GBWeatherLocation = {
    SAMPLE_CITY: SAMPLE_CITY,
    SAMPLE_GEO_URL: SAMPLE_GEO_URL,
    fixtureRequested: fixtureRequested,
    loadGeolocation: loadGeolocation,
  };
})();
