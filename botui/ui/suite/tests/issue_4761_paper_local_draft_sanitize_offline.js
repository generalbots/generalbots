const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync('botui/ui/suite/paper/modules/01_paper_core.js', 'utf8');
const start = source.indexOf('        function safeLocalDraftHtml(html) {');
const end = source.indexOf('\n\n        function restoreLocalDraftById', start);
assert.ok(start >= 0 && end > start, 'local draft sanitizer remains isolated');
const helper = source.slice(start, end) + '\nthis.safeLocalDraftHtml = safeLocalDraftHtml;';

const sanitizedContext = {
  window: { GBSanitize: { html: (value) => '<p>safe</p>' } },
  document: {},
};
vm.runInNewContext(helper, sanitizedContext);
assert.equal(sanitizedContext.safeLocalDraftHtml('<img onerror=alert(1)>'), '<p>safe</p>');

const fallbackContext = {
  window: {},
  document: {
    createElement() {
      return {
        innerHTML: '',
        set textContent(value) {
          this.innerHTML = String(value).replace(/[&<>"']/g, (char) => ({
            '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
          })[char]);
        },
      };
    },
  },
};
vm.runInNewContext(helper, fallbackContext);
const escaped = fallbackContext.safeLocalDraftHtml('<img src=x onerror=alert(1)>');
assert.ok(escaped.startsWith('&lt;img'));
assert.ok(!escaped.includes('<img'));
console.log('issue 4761 Paper local draft sanitization offline: PASS');
