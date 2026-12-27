const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/weather/weather.js', 'utf8');
const start = source.indexOf('  function fetchForecast(lat, lon, cityLabel) {');
const end = source.indexOf('\n\n  function fetchForecastProxy(', start);
assert.ok(start >= 0 && end > start, 'direct forecast helper remains isolated');

let fetchResponse;
let mapCalls = 0;
const context = {
  FORECAST_DAYS: 7,
  fetch: () => Promise.resolve(fetchResponse),
  mapForecast: (payload, city, coords) => {
    mapCalls += 1;
    return { payload, city, coords };
  },
};
vm.runInNewContext(source.slice(start, end) + '\nthis.fetchForecast = fetchForecast;', context);

(async () => {
  fetchResponse = {
    ok: false,
    status: 503,
    json: async () => ({ current: { temperature_2m: 20 } }),
  };
  await assert.rejects(context.fetchForecast(1, 2, 'Test City'), /weather provider 503/);
  assert.equal(mapCalls, 0, 'an error response must not become a forecast');

  fetchResponse = { ok: true, json: async () => ({ current: { temperature_2m: 20 } }) };
  const result = await context.fetchForecast(1, 2, 'Test City');
  assert.equal(result.city, 'Test City');
  assert.deepEqual(JSON.parse(JSON.stringify(result.coords)), { lat: 1, lon: 2 });
  assert.equal(mapCalls, 1);

  console.log('issue 4789 Weather provider HTTP status offline: PASS');
})().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
