const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/terminal/modules/01_vm_picker.js', 'utf8');
const start = source.indexOf('    function queryParam(query, name) {');
const end = source.indexOf('\n\n    function fillVmSelect', start);
assert.ok(start >= 0 && end > start, 'terminal deep-link parser remains isolated');
const window = { __gbAppParams__: {}, location: { search: '?project=demo%20app&env=prod' } };
const context = { window };
vm.runInNewContext(source.slice(start, end) + '\nthis.currentContext = currentContext;', context);

assert.deepEqual(JSON.parse(JSON.stringify(context.currentContext())), { project: 'demo app', env: 'production' });
window.location.search = '?project=%E0%A4%A&env=%E0%A4%A';
assert.equal(context.currentContext(), null);
window.location.search = '?project_id=demo&env=dev';
assert.deepEqual(JSON.parse(JSON.stringify(context.currentContext())), { project: 'demo', env: 'development' });
window.location.search = '?project=demo&env=%';
assert.deepEqual(JSON.parse(JSON.stringify(context.currentContext())), { project: 'demo', env: 'development' });
console.log('issue 4780 terminal malformed deep link offline: PASS');
