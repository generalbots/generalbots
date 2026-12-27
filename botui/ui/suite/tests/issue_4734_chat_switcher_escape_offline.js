const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/chat/chat-switchers.js', 'utf8');
let html = '';
const chips = { set innerHTML(value) { html = value; }, get innerHTML() { return html; } };
const pane = { querySelector: (selector) => selector === '.switchers-chips' ? chips : null };
const tab = {
  id: 'test',
  switchers: new Set(),
  switcherDefinitions: [{
    id: 'x" onclick="alert(1)',
    label: '<img src=x onerror=alert(1)>',
    icon: '<svg onload=alert(1)>',
    color: '#336699',
  }],
  pane,
};
const context = {
  window: { GBMultiChat: { tabs: { test: tab }, activeId: 'test' } },
  ChatState: {},
  escapeHtml(value) {
    return String(value == null ? '' : value).replace(/[&<>"']/g, (char) => ({
      '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
    })[char]);
  },
};

vm.runInNewContext(source, context);
context.renderSwitcherChips('test');
assert.ok(html.includes('data-switch-id="x&quot; onclick=&quot;alert(1)"'));
assert.ok(!html.includes('onclick="alert(1)"'));
assert.ok(!html.includes('<img'));
assert.ok(!html.includes('<svg'));
assert.ok(html.includes('&lt;img src=x onerror=alert(1)&gt;'));
assert.ok(html.includes('&lt;svg onload=alert(1)&gt;'));
console.log('issue 4734 chat switcher escaping offline: PASS');
