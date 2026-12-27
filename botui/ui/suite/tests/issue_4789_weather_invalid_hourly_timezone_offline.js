const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/weather/modules/01_hourly.js', 'utf8');
const start = source.indexOf('  function readings(hourly, day, timeZone) {');
const end = source.indexOf('\n\n  function element(', start);
assert.ok(start >= 0 && end > start, 'hourly reading helper remains isolated');

const context = { Intl, Number, Object };
vm.runInNewContext(source.slice(start, end) + '\nthis.readings = readings;', context);

const series = {
  time: [Date.UTC(2026, 4, 10, 12) / 1000],
  temperature_2m: [20],
  precipitation_probability: [10],
  wind_speed_10m: [5],
};
assert.deepEqual(JSON.parse(JSON.stringify(context.readings(series, '2026-05-10', 'Not/A_Timezone'))), []);
assert.equal(context.readings(series, '2026-05-10', 'UTC').length, 1);

console.log('issue 4789 Weather invalid hourly timezone offline: PASS');
