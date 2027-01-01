const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const window = { GB_SAMPLE_MODE: true };
const context = vm.createContext({ window });
for (const file of ['00_namespace', '04_preview']) {
  vm.runInContext(fs.readFileSync('botui/ui/suite/lists/modules/' + file + '.js', 'utf8'), context);
}
const ns = window.GBSegments;
ns.normalize = model => model;
ns.offlinePreview = () => ({ source: 'sample' });

async function preview(status, payload) {
  window.fetch = async () => ({ ok: status === 200, status, json: async () => payload });
  return new Promise(resolve => ns.requestPreview({}, resolve));
}

async function test() {
  assert.equal((ns.t || ns['t'])('counts', '{ $matched } / {$suppressed}', { matched: 4, suppressed: 0 }), '4 / 0');
  assert.equal((await preview(404)).source, 'sample');
  for (const status of [401, 403]) {
    const denied = await preview(status);
    assert.equal(denied.source, 'denied');
    assert.equal(denied.matched, null);
    assert.deepEqual(Array.from(denied.items), []);
  }
  window.GB_SAMPLE_MODE = false;
  assert.equal((await preview(503)).source, 'unavailable');
  assert.equal((await preview(200, {})).source, 'unavailable');
  const empty = await preview(200, { matched: 0, suppressed: 1, matches: [] });
  assert.equal(empty.source, 'server');
  assert.equal(empty.matched, 0);
  assert.equal(empty.suppressed, 1);
  console.log('issue 4751 lists preview offline: PASS');
}
test().catch(error => { console.error(error); process.exitCode = 1; });
