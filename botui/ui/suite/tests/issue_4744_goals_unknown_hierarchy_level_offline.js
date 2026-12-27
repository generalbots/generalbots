const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/goals/modules/14_hierarchy_model.js', 'utf8');
const window = { __gbGoals: {
  state: { objectives: [], hierarchy: null },
  t: (_key, fallback) => fallback,
  escapeHtml: (value) => String(value == null ? '' : value),
  humanizeText: (value) => String(value == null ? '' : value),
} };
vm.runInNewContext(source, { window, String, Object, Array, Set });
const model = window.__gbGoals;

assert.deepEqual(JSON.parse(JSON.stringify(model.validateLevelUnits('division', '', ''))), {
  ok: false, reason: 'unknown_level', field: 'level',
});
assert.equal(model.validateLevelUnits('', '', '').ok, true,
  'an omitted level keeps the individual-objective default');
assert.equal(model.validateLevelUnits('TEAM', 'department-1', 'team-1').ok, true);

console.log('issue 4744 Goals unknown hierarchy level offline: PASS');
