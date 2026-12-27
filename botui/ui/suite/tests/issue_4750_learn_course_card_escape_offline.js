const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/learn/learn-app.js', 'utf8');
const start = source.indexOf('  function escapeHtml(value) {');
const end = source.indexOf('\n\n  function renderCourses()', start);
assert.ok(start >= 0 && end > start, 'course-card escaping helpers remain isolated');
const context = { window: {} };
vm.runInNewContext(source.slice(start, end) + '\nthis.escapeHtml = escapeHtml; this.jsArg = jsArg;', context);

assert.equal(context.escapeHtml('<img src=x onerror=alert(1)>'), '&lt;img src=x onerror=alert(1)&gt;');
const hostileId = context.jsArg("course');alert(1);//");
assert.ok(hostileId.startsWith('&quot;'));
assert.ok(!hostileId.includes('"'));
assert.ok(!hostileId.includes('<'));
assert.match(source, /escapeHtml\(course\.title \|\| ""\)/);
assert.match(source, /escapeHtml\(course\.description \|\| ""\)/);
assert.match(source, /previewCourse\(' \+ idArg \+ '\)/);
console.log('issue 4750 Learn course card escaping offline: PASS');
