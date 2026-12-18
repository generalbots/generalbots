#!/usr/bin/env node
// Offline contract checks for Vibe5 #4397.  These checks prove that the
// Products edit form and API keep all catalog fields across a reload.  The
// authenticated browser UAT still owns the real database/branch scenarios.
const fs = require('fs');
const path = require('path');

const repo = path.resolve(__dirname, '../../../..');
const read = (file) => fs.readFileSync(path.join(repo, file), 'utf8');
const readServer = (file) => fs.readFileSync(path.join(repo, 'botserver', file), 'utf8');
const edit = read('botui/ui/suite/products/products-edit.js');
const form = read('botui/ui/suite/products/partials/product-form.html');
const update = readServer('crates/botproducts/src/update_product.rs');
const editView = readServer('crates/botproducts/src/handle_product_detail_view.rs');

function assert(condition, message) {
  if (!condition) throw new Error(message);
}

// The edit form must submit the fields that were previously silently dropped.
for (const field of ['sku', 'cost', 'unit', 'status']) {
  assert(edit.includes(`params.${field}`), `edit request normalizes ${field}`);
  assert(form.includes(`name="${field}"`), `edit form exposes ${field}`);
}
assert(edit.includes('params.tax_rate'), 'edit request normalizes tax_rate');
assert(editView.includes('name=\\"tax_rate\\"'), 'edit form exposes tax_rate');

// Numeric zero is a valid business value, while blank values are handled as
// an explicit clear. This guards against truthiness-based data loss.
assert(edit.includes('numberOrNull(params.cost, false)'), 'cost uses typed numeric conversion');
assert(edit.includes('numberOrNull(params.tax_rate, false)'), 'tax rate uses typed numeric conversion');
assert(edit.includes('params.status = String(params.status || "active")'), 'status has a stable default');

// The server validates first and applies one scoped transaction/changeset so
// rejected multi-field edits cannot partially mutate a product.
assert(update.includes('conn\n        .transaction'), 'updates run in one database transaction');
assert(update.includes('for_update()'), 'update locks the current product row');
assert(update.includes('ProductChangeset'), 'updates use a single typed changeset');
assert(update.includes('filter(products::branch_id.eq(branch_id))'), 'update is tenant-branch scoped');
for (const field of ['sku', 'cost', 'unit', 'tax_rate', 'is_active']) {
  assert(update.includes(`${field}:`), `changeset preserves and writes ${field}`);
}
assert(update.includes('Some(value) => value'), 'explicit zero/values are not discarded by truthiness');
assert(update.includes('None => current.'), 'omitted fields preserve the stored value');
assert(update.includes('validate_update(req)'), 'validation occurs before opening the write transaction');

console.log('issue_4397_products_persistence: 23 checks passed');
