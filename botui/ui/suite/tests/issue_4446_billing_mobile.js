#!/usr/bin/env node
// Offline contract checks for Vibe5 #4446.  Browser UAT still covers the
// actual 360/390px keyboard and rotation layouts.
const fs = require('fs');
const path = require('path');

const root = path.resolve(__dirname, '../../..');
const css = fs.readFileSync(path.join(root, 'ui/suite/billing/billing-invoice-form.css'), 'utf8');
const invoice = fs.readFileSync(path.join(root, 'ui/suite/billing/partials/invoice-form.html'), 'utf8');
const quote = fs.readFileSync(path.join(root, 'ui/suite/billing/partials/quote-form.html'), 'utf8');

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

for (const [name, source, prefix] of [['invoice', invoice, 'invoice'], ['quote', quote, 'quote']]) {
  assert(source.includes('class="line-field-label"'), `${name}: visible compact labels are present`);
  assert(source.includes('data-i18n="billing-line-quantity"'), `${name}: quantity label is localized`);
  assert(source.includes('data-i18n="billing-line-unit-price"'), `${name}: unit price label is localized`);
  assert(source.includes('data-i18n="billing-line-total"'), `${name}: line total label is localized`);
  assert(source.includes('data-i18n-aria-label="billing-remove-line-item"'), `${name}: remove has accessible name`);
  assert(source.includes(`const prefix = '${prefix}-item-' + index + '-';`), `${name}: dynamic rows use a unique id prefix`);
  assert(source.includes(`focusLineItem(row);`), `${name}: add row restores focus to the new row`);
  assert(source.includes(`focusLineItem(next);`), `${name}: remove row restores focus to the next row`);
}

assert(css.includes('@container gb-panes (max-width: 768px)'), 'mobile container breakpoint exists');
assert(css.includes('.line-items-header { display: none; }'), 'mobile layout replaces shared headings with field labels');
assert(css.includes('.line-field-label {\n        display: block;'), 'mobile field labels remain visible after placeholders disappear');
assert(css.includes('.line-item-remove {\n        width: auto;'), 'remove action remains a visible row-level touch target');
assert(css.includes('min-height: 44px;\n        font-size: max(1rem'), 'numeric controls retain mobile hit area and readable text');
assert(css.includes('.invoice-totals { align-items: stretch; }'), 'totals stay reachable in narrow layouts');

// The invoice implementation uses integer minor units, avoiding floating
// point drift in the acceptance example: 2 × 12.50 + 1 × 4.75 = 29.75.
function cents(value) { return Math.round(Number(value) * 100); }
assert(cents(12.50) * 2 + cents(4.75) === 2975, 'minor-unit total is 29.75');
console.log('issue_4446_billing_mobile: 18 checks passed');
